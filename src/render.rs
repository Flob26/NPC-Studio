//! OpenGL head renderer. Follows Skyrim's own face, hair and skin colour maths.
use crate::{dds, scene::{Head, Kind}, vfs::Vfs};
use glam::{Mat4, Vec3};
use glow::HasContext as _;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, PartialEq)]
pub struct Camera { pub yaw: f32, pub pitch: f32, pub dist: f32, pub pan: [f32; 2] }
impl Default for Camera { fn default() -> Self { Camera { yaw: 0.38, pitch: 0.02, dist: 60.0, pan: [0.0, 0.0] } } }
impl Camera {
    /// One that has all these points in the picture, and shows at least `least` up and down from the middle.
    pub fn on(v: &[Vec3], yaw: f32, wide: f32, least: f32) -> Camera { Camera::at(v, yaw, 0.02, wide, least) }
    pub fn at(v: &[Vec3], yaw: f32, pitch: f32, wide: f32, least: f32) -> Camera {
        let mut c = Camera { yaw, pitch, ..Default::default() }; let (at, dir, right, up) = c.axes(); let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)); for p in v { let d = *p - at; let q = Vec3::new(d.dot(right), d.dot(up), d.dot(dir)); lo = lo.min(q); hi = hi.max(q); }
        if v.is_empty() { return c; } let (mid, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0); c.pan = [mid.x, mid.y]; c.dist = (half.y.max(half.x / wide).max(least) * 1.06) / 13f32.to_radians().tan() + hi.z.max(0.0); c
    }
    /// The point in the middle of the head, and the directions toward the eye, to the right and up.
    fn axes(&self) -> (Vec3, Vec3, Vec3, Vec3) { let dir = Vec3::new(self.yaw.sin() * self.pitch.cos(), self.yaw.cos() * self.pitch.cos(), self.pitch.sin()); let right = Vec3::Z.cross(dir).normalize(); (Vec3::new(0.0, 2.0, 0.8), dir, right, dir.cross(right)) }
    /// From head space to the picture, and where the eye is. `wide`: width of the picture for a height of 1.
    pub fn matrix(&self, wide: f32) -> (Mat4, Vec3) {
        let (c, dir, right, up) = self.axes();
        let at = c + right * self.pan[0] + up * self.pan[1]; let eye = at + dir * self.dist;
        (Mat4::perspective_rh_gl(26f32.to_radians(), wide, 1.0, (self.dist + 280.0).max(400.0)) * Mat4::look_at_rh(eye, at, Vec3::Z), eye)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Light { Studio, Daylight, Hearth, Night }
type Raw = Option<Arc<Vec<u8>>>;
pub type Files = HashMap<String, Raw>;

struct Mesh { vao: glow::VertexArray, vbo: glow::Buffer, ibo: glow::Buffer, n: i32 }
struct Tex { t: glow::Texture, used: u64, /// about how much video memory it takes
    bytes: usize }
pub struct Target { fbo: glow::Framebuffer, color: glow::Renderbuffer, depth: glow::Renderbuffer, out: glow::Framebuffer, pub tex: glow::Texture, pub w: i32, pub h: i32 }
pub struct Renderer { prog: glow::Program, bg: glow::Program, empty: glow::VertexArray, texs: HashMap<(String, bool), Tex>, white: glow::Texture, flat: glow::Texture, half: glow::Texture, quarter: glow::Texture, tick: u64, samples: i32, can: Can, /// version and name of the graphics driver, for the log
    pub about: String }
/// What the graphics driver can do.
#[derive(Clone, Copy)]
struct Can { /// sharper textures at a slant; drawing without a graphics card can take minutes for a single picture with it
    sharp: bool, /// reads the usual packed textures by itself; otherwise they are unpacked here
    s3: bool, bc7: bool, /// the largest texture and picture
    side: usize }

const VS: &str = r#"
layout(location=0) in vec3 p; layout(location=1) in vec3 n; layout(location=2) in vec4 t; layout(location=3) in vec2 uv; layout(location=4) in vec4 c;
uniform mat4 mvp; out vec3 wp; out vec3 wn; out vec4 wt; out vec2 tc; out vec4 vc;
void main(){ wp=p; wn=n; wt=t; tc=uv; vc=c; gl_Position=mvp*vec4(p,1.0); }"#;
const FS: &str = r#"
in vec3 wp; in vec3 wn; in vec4 wt; in vec2 tc; in vec4 vc; out vec4 o;
uniform sampler2D t0,t1,t2,t3,t4; uniform int kind; uniform int msn; uniform vec3 tint; uniform float cut; uniform int blend; uniform vec3 eye;
uniform float spec, gloss; uniform vec3 key, keyc, fill, fillc, rim, rimc, sky, ground, c0, c1; uniform vec2 res; uniform float fade;
vec3 lin(vec3 c){ return pow(max(c,0.0),vec3(2.2)); }
void main(){
  vec3 bgc=mix(c1,c0,smoothstep(0.05,0.75,length((gl_FragCoord.xy/res-vec2(0.5,0.56))*vec2(1.0,0.9))));
  vec4 b=texture(t0,tc); float a=b.a; vec3 c=b.rgb;
  if(cut>=0.0){ a = blend==1 ? a : clamp((a-cut)/max(fwidth(a),1e-4)+0.5,0.0,1.0); if(a<0.02) discard; }
  if(kind==0){ vec3 d=3.984375*(texture(t4,tc).rgb+vec3(0.00392157,0.0,0.00392157)); vec3 s=texture(t3,tc).rgb*c*2.0; s=s-s*c; c=(c*c+s)*d; }
  else if(kind==1){ c*=mix(vec3(1.0),tint,vc.g); }
  else if(kind==2){ vec3 s=tint*c*2.0; s=s-s*c; c=vec3(1.01171875,0.99609375,1.01171875)*(c*c+s); }
  else if(kind==4) c*=vc.rgb;
  if(blend==1) a*=vc.a;
  vec3 V=normalize(eye-wp), N; float sm;
  vec4 nt=texture(t1,tc);
  if(msn==1){ N=normalize(nt.rbg*2.0-1.0); sm=texture(t2,tc).r; }
  else { vec3 n=normalize(wn); vec3 t=wt.xyz-n*dot(n,wt.xyz); float tl=length(t);
    if(tl>0.01){ t/=tl; vec3 bt=cross(n,t)*wt.w; vec3 q=nt.xyz*2.0-1.0; N=normalize(t*q.x+bt*q.y+n*max(q.z,0.15)); } else N=n; sm=nt.a;
    if(!gl_FrontFacing && kind!=1) N=-N; if(kind==1 && dot(N,V)<0.0) N=normalize(N-2.0*dot(N,V)*V); }
  vec3 al=lin(c); bool skin=kind==0||kind==2;
  vec3 L=normalize(key); float k=dot(N,L);
  vec3 kd = skin ? vec3(clamp((k+0.32)/1.32,0.0,1.0),clamp((k+0.14)/1.14,0.0,1.0),clamp((k+0.08)/1.08,0.0,1.0)) : vec3(clamp((k+0.15)/1.15,0.0,1.0));
  float under = skin && fade>0.5 ? mix(0.62,1.0,smoothstep(-11.5,-6.5,wp.z)) : 1.0;
  vec3 col=al*(keyc*kd*under + fillc*max(dot(N,normalize(fill)),0.0) + mix(ground,sky,N.z*0.5+0.5));
  vec3 H=normalize(L+V); float g = kind==1 ? 28.0 : clamp(gloss,8.0,300.0);
  float nh=max(dot(N,H),0.0); float fr=pow(1.0-max(dot(N,V),0.0),4.0);
  col+=keyc*pow(nh,g)*sm*min(spec,3.0)*(skin?0.16:(kind==1?0.10:0.55))*step(0.0,k)*sqrt(g/40.0);
  col+=rimc*pow(clamp(1.0-dot(N,V),0.0,1.0),2.5)*max(dot(N,normalize(rim)),0.0)*mix(vec3(0.6),al*3.0,0.55)*(0.35+0.65*sm);
  col+=sky*fr*0.12*sm;
  col=col*(1.0+col*0.12)/(1.0+col*0.55)*1.32; col=pow(clamp(col,0.0,1.0),vec3(1.0/2.2));
  float f = fade>0.5 ? smoothstep(-11.2,-6.2,wp.z+abs(wp.x)*0.08) : 1.0;
  if(blend==0 && cut<0.0) o=vec4(mix(bgc,col,f),1.0); else o=vec4(mix(bgc,col,max(f,0.0)),a*mix(1.0,f,0.6));
}"#;
const BV: &str = "out vec2 q; void main(){ q=vec2((gl_VertexID<<1)&2,gl_VertexID&2); gl_Position=vec4(q*2.0-1.0,0.0,1.0); }";
const BF: &str = "in vec2 q; out vec4 o; uniform vec3 c0,c1; void main(){ float d=length((q-vec2(0.5,0.56))*vec2(1.0,0.9)); vec3 c=mix(c1,c0,smoothstep(0.05,0.75,d)); float n=fract(sin(dot(gl_FragCoord.xy,vec2(12.9898,78.233)))*43758.5453); o=vec4(c+(n-0.5)/255.0,1.0); }";

unsafe fn program(gl: &glow::Context, v: &str, f: &str) -> Result<glow::Program, String> {
    let p = gl.create_program()?;
    for (k, s) in [(glow::VERTEX_SHADER, v), (glow::FRAGMENT_SHADER, f)] {
        let h = gl.create_shader(k)?; gl.shader_source(h, &format!("#version 330 core\n{s}")); gl.compile_shader(h);
        if !gl.get_shader_compile_status(h) { return Err(gl.get_shader_info_log(h)); }
        gl.attach_shader(p, h); gl.delete_shader(h);
    }
    gl.link_program(p); if !gl.get_program_link_status(p) { return Err(gl.get_program_info_log(p)); } Ok(p)
}
unsafe fn solid(gl: &glow::Context, c: [u8; 4]) -> glow::Texture {
    let t = gl.create_texture().unwrap(); gl.bind_texture(glow::TEXTURE_2D, Some(t));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 1, 1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&c)));
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32); t
}
/// A texture on the graphics card and about how large it is there. Anything larger than the preview can show, or packed in a way the driver can't read, is made smaller or unpacked first.
unsafe fn upload(gl: &glow::Context, raw: &[u8], small: bool, can: Can) -> Option<(glow::Texture, usize)> {
    let d = dds::parse(raw)?; if d.cube { return None; }
    let gf = match d.fmt { dds::Fmt::Bc1 if can.s3 => 0x83F1, dds::Fmt::Bc2 if can.s3 => 0x83F2, dds::Fmt::Bc3 if can.s3 => 0x83F3, dds::Fmt::Bc4 => 0x8DBB, dds::Fmt::Bc5 => 0x8DBD, dds::Fmt::Bc7 if can.bc7 => 0x8E8C, _ => 0u32 };
    let limit = if small { 512 } else { 4096 }.min(can.side);
    // the sizes in the file: where each starts, how large it is
    let mut v = vec![]; let (mut off, mut lw, mut lh) = (0usize, d.w, d.h); for _ in 0..d.mips.min(16) { let n = d.fmt.size(lw, lh); if d.data.len() < off + n { break; } v.push((off, n, lw, lh)); off += n; if lw == 1 && lh == 1 { break; } lw = (lw / 2).max(1); lh = (lh / 2).max(1); }
    let first = v.iter().position(|l| l.2.max(l.3) <= limit).unwrap_or(v.len().checked_sub(1)?); let fits = v[first].2.max(v[first].3) <= limit;
    let unpacked = if gf != 0 && (fits || v[first].2.max(v[first].3) <= can.side) { None } else { let l = v[first]; let i = dds::Dds { w: l.2, h: l.3, mips: 1, fmt: d.fmt, cube: false, data: d.data.get(l.0..)? }.decode()?; Some(halve(i, limit)) };
    let t = gl.create_texture().ok()?; gl.bind_texture(glow::TEXTURE_2D, Some(t)); gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1); let (mut lvl, mut bytes) = (0i32, 0usize);
    if let Some(i) = unpacked { gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, i.w as i32, i.h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&i.px))); gl.generate_mipmap(glow::TEXTURE_2D); lvl = 9; bytes = i.px.len() * 4 / 3; }
    else {
        for (o, n, w, h) in &v[first..] { gl.compressed_tex_image_2d(glow::TEXTURE_2D, lvl, gf as i32, *w as i32, *h as i32, 0, *n as i32, &d.data[*o..o + n]); lvl += 1; bytes += n; }
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, lvl - 1);
    }
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, if lvl > 1 { glow::LINEAR_MIPMAP_LINEAR } else { glow::LINEAR } as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    if !small && can.sharp { gl.tex_parameter_f32(glow::TEXTURE_2D, 0x84FE, 8.0); }
    Some((t, bytes))
}
/// Half as large until it is no larger than this.
fn halve(mut i: dds::Image, most: usize) -> dds::Image {
    while i.w.max(i.h) > most.max(1) { let (w, h) = ((i.w / 2).max(1), (i.h / 2).max(1)); let mut px = vec![0u8; w * h * 4];
        for (y, row) in px.chunks_exact_mut(w * 4).enumerate() { let (a, b) = (y * 2 * i.w, (y * 2 + 1).min(i.h - 1) * i.w); for (x, o) in row.chunks_exact_mut(4).enumerate() { let (l, r) = (x * 2, (x * 2 + 1).min(i.w - 1)); for (k, o) in o.iter_mut().enumerate() { *o = ([a + l, a + r, b + l, b + r].iter().map(|p| i.px[p * 4 + k] as u32).sum::<u32>() / 4) as u8; } } }
        i = dds::Image { w, h, px }; } i
}
#[cfg(test)]
#[test]
fn halved() { let i = halve(dds::Image { w: 5, h: 2, px: (0..10u8).flat_map(|v| [v * 10; 4]).collect() }, 2); assert_eq!((i.w, i.h, i.px.len()), (2, 1, 8)); let i = halve(dds::Image { w: 4, h: 4, px: vec![7; 64] }, 2); assert_eq!((i.w, i.h, i.px), (2, 2, vec![7; 16])); }
pub fn scene_files(h: &Head) -> Vec<String> { let mut v: Vec<String> = h.pieces.iter().flat_map(|p| p.tex.iter().filter(|t| !t.is_empty()).cloned()).collect(); v.sort(); v.dedup(); v }
pub fn read_files(v: &Vfs, h: &Head, have: impl Fn(&str) -> bool) -> Files { scene_files(h).into_iter().filter(|f| !have(f)).map(|f| { let d = v.read(&f).map(Arc::new); (f, d) }).collect() }

/// Exported skins are often 16 MB of plain pixels: for the small pictures a 512 copy is plenty, and hundreds of them have to fit in memory.
pub fn shrink(f: &mut Files) { for d in f.values_mut() { if let Some(s) = d.as_ref().and_then(|d| small(d)) { *d = Some(Arc::new(s)); } } }
fn small(raw: &[u8]) -> Option<Vec<u8>> {
    const S: usize = 512; let d = dds::parse(raw)?; if d.fmt.block() != 0 || d.cube || d.w != d.h || d.w <= S || d.w % S != 0 { return None; }
    let i = d.decode()?; let n = i.w / S; let mut o = vec![0u8; 128]; o[..4].copy_from_slice(b"DDS "); for (at, v) in [(4, 124u32), (12, S as u32), (16, S as u32), (28, 1), (76, 32), (80, 0x41), (88, 32), (92, 0xff), (96, 0xff00), (100, 0xff0000), (104, 0xff000000)] { o[at..at + 4].copy_from_slice(&v.to_le_bytes()); }
    for y in 0..S { for x in 0..S { let mut t = [0u32; 4]; for q in 0..n { let a = ((y * n + q) * i.w + x * n) * 4; for p in i.px[a..a + n * 4].chunks_exact(4) { for k in 0..4 { t[k] += p[k] as u32; } } } o.extend(t.map(|t| ((t as usize + n * n / 2) / (n * n)) as u8)); } }
    Some(o)
}

pub struct Drawn { meshes: Vec<Mesh>, skin: Option<glow::Texture>, /// there is a body under the head, so the neck does not fade away
    pub whole: bool }
impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> { unsafe {
        let v = gl.version(); let name = gl.get_parameter_string(glow::RENDERER); let about = format!("OpenGL {}.{}{}, {name}", v.major, v.minor, if v.is_embedded { " ES" } else { "" }); let low = name.to_lowercase();
        if v.is_embedded || (v.major, v.minor) < (3, 3) { return Err(format!("The graphics driver of this PC offers {about}, but OpenGL 3.3 is needed.")); }
        let has = |e: &str| gl.supported_extensions().contains(e); let soft = ["llvmpipe", "swiftshader", "gdi generic", "basic render", "softpipe"].iter().any(|s| low.contains(s)); let plain = std::env::var_os("NPCSTUDIO_PLAIN").is_some(); // for trying out what a weak driver does
        let can = Can { sharp: !soft && !plain && (has("GL_EXT_texture_filter_anisotropic") || has("GL_ARB_texture_filter_anisotropic")), s3: !plain && has("GL_EXT_texture_compression_s3tc"), bc7: !plain && ((v.major, v.minor) >= (4, 2) || has("GL_ARB_texture_compression_bptc")), side: if plain { 1024 } else { gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).min(gl.get_parameter_i32(glow::MAX_RENDERBUFFER_SIZE)).max(1024) as usize } };
        let bad = |e: String| format!("The graphics driver of this PC ({about}) could not prepare the preview: {}", e.trim()); let mut r = Renderer { prog: program(gl, VS, FS).map_err(bad)?, bg: program(gl, BV, BF).map_err(bad)?, empty: gl.create_vertex_array()?, texs: HashMap::new(), white: solid(gl, [255; 4]), flat: solid(gl, [128, 128, 255, 60]), half: solid(gl, [150, 126, 114, 255]), quarter: solid(gl, [63, 64, 63, 255]), tick: 0, samples: if plain { 0 } else { gl.get_parameter_i32(glow::MAX_SAMPLES).clamp(0, 4) }, can, about: about.clone() };
        // smooth edges are left out where the driver can't do them
        loop { let t = r.target(gl, 64, 64); gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.fbo)); let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE; gl.bind_framebuffer(glow::FRAMEBUFFER, None); r.free_target(gl, &t, true); if ok { break; } if r.samples == 0 { return Err(bad("it can't draw into a picture".into())); } r.samples = 0; }
        while gl.get_error() != glow::NO_ERROR {} Ok(r)
    } }
    pub fn has(&self, f: &str, small: bool) -> bool { self.texs.contains_key(&(f.to_string(), small)) }
    pub fn add_files(&mut self, gl: &glow::Context, files: &Files, small: bool) { unsafe {
        for (f, d) in files { let k = (f.clone(), small); if self.texs.contains_key(&k) { continue; } if let Some((t, bytes)) = d.as_ref().and_then(|d| upload(gl, d, small, self.can)) { self.texs.insert(k, Tex { t, used: self.tick, bytes }); } }
        gl.bind_texture(glow::TEXTURE_2D, None);
    } }
    /// Drop textures that have not been drawn for a while, when there are more than `keep` or they take too much video memory. Returns their names, so that they are read again when needed.
    pub fn trim(&mut self, gl: &glow::Context, small: bool, keep: usize) -> Vec<String> {
        const ROOM: usize = 700 << 20; let mut v: Vec<(u64, String, usize)> = self.texs.iter().filter(|(k, _)| k.1 == small).map(|(k, t)| (t.used, k.0.clone(), t.bytes)).collect(); let mut sum: usize = v.iter().map(|x| x.2).sum(); if v.len() <= keep && sum <= ROOM { return vec![]; } v.sort();
        let mut n = v.len(); let mut out = vec![]; for (used, name, b) in v { if (n <= keep && sum <= ROOM) || used == self.tick { break; } if let Some(t) = self.texs.remove(&(name.clone(), small)) { unsafe { gl.delete_texture(t.t) } } n -= 1; sum -= b; out.push(name); } out
    }
    fn verts(p: &crate::scene::Piece) -> Vec<f32> {
        let s = &p.shape; let mut v = Vec::with_capacity(s.pos.len() * 16);
        let pt = |p: [f32; 3]| s.view.map(|m| m.apply(p.into()).into()).unwrap_or(p); let dr = |p: [f32; 3]| s.view.map(|m| (m.r * glam::Vec3::from(p)).into()).unwrap_or(p);
        for i in 0..s.pos.len() { v.extend(pt(s.pos[i])); v.extend(dr(s.nrm.get(i).copied().unwrap_or([0.0, 1.0, 0.0]))); let t = s.tan.get(i).copied().unwrap_or([0.0; 4]); v.extend(dr([t[0], t[1], t[2]])); v.push(t[3]); v.extend(s.uv.get(i).copied().unwrap_or([0.0; 2])); v.extend(s.col.get(i).copied().unwrap_or([255; 4]).map(|c| c as f32 / 255.0)); }
        v
    }
    pub fn upload(&self, gl: &glow::Context, h: &Head) -> Drawn { self.some(gl, h, h.pieces.len()) }
    /// Only the first `n` pieces.
    fn some(&self, gl: &glow::Context, h: &Head, n: usize) -> Drawn { unsafe {
        let meshes = h.pieces.iter().take(n).map(|p| {
            let vao = gl.create_vertex_array().unwrap(); gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer().unwrap(); gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo)); gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(&Self::verts(p)), glow::DYNAMIC_DRAW);
            let ibo = gl.create_buffer().unwrap(); gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo));
            let nv = p.shape.pos.len() as u16; let idx: Vec<u16> = p.shape.tris.iter().filter(|t| t.iter().all(|i| *i < nv)).flatten().copied().collect();
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytemuck::cast_slice(&idx), glow::STATIC_DRAW);
            for (i, n, o) in [(0, 3, 0), (1, 3, 12), (2, 4, 24), (3, 2, 40), (4, 4, 48)] { gl.enable_vertex_attrib_array(i); gl.vertex_attrib_pointer_f32(i, n, glow::FLOAT, false, 64, o); }
            gl.bind_vertex_array(None); Mesh { vao, vbo, ibo, n: idx.len() as i32 }
        }).collect();
        let skin = h.skin.as_ref().map(|(w, px)| { let t = gl.create_texture().unwrap(); gl.bind_texture(glow::TEXTURE_2D, Some(t)); gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, *w as i32, *w as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(px))); gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32); t });
        gl.bind_buffer(glow::ARRAY_BUFFER, None); gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
        Drawn { meshes, skin, whole: false }
    } }
    pub fn update(&self, gl: &glow::Context, h: &Head, d: &Drawn) { self.update_some(gl, h, d, h.pieces.len()); }
    /// Only the first `n` pieces.
    pub fn update_some(&self, gl: &glow::Context, h: &Head, d: &Drawn, n: usize) { unsafe { for (p, m) in h.pieces.iter().zip(&d.meshes).take(n) { gl.bind_buffer(glow::ARRAY_BUFFER, Some(m.vbo)); gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, 0, bytemuck::cast_slice(&Self::verts(p))); } gl.bind_buffer(glow::ARRAY_BUFFER, None); } }
    /// The first `old` pieces, the head, are the first `new` of `h` now. What comes after them stays on the graphics card.
    pub fn swap(&self, gl: &glow::Context, h: &Head, d: &mut Drawn, old: usize, new: usize) { let mut n = self.some(gl, h, new); n.whole = d.whole; let rest = d.meshes.split_off(old); n.meshes.extend(rest); self.free(gl, std::mem::replace(d, n)); }
    pub fn free(&self, gl: &glow::Context, d: Drawn) { unsafe { for m in d.meshes { gl.delete_vertex_array(m.vao); gl.delete_buffer(m.vbo); gl.delete_buffer(m.ibo); } if let Some(t) = d.skin { gl.delete_texture(t); } } }
    pub fn target(&self, gl: &glow::Context, w: i32, h: i32) -> Target { unsafe {
        let fbo = gl.create_framebuffer().unwrap(); gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        let color = gl.create_renderbuffer().unwrap(); gl.bind_renderbuffer(glow::RENDERBUFFER, Some(color)); gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, self.samples, glow::RGBA8, w, h);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(color));
        let depth = gl.create_renderbuffer().unwrap(); gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth)); gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, self.samples, glow::DEPTH_COMPONENT24, w, h);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(depth));
        let out = gl.create_framebuffer().unwrap(); gl.bind_framebuffer(glow::FRAMEBUFFER, Some(out));
        let tex = gl.create_texture().unwrap(); gl.bind_texture(glow::TEXTURE_2D, Some(tex)); gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
        for (p, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] { gl.tex_parameter_i32(glow::TEXTURE_2D, p, v as i32); }
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None); gl.bind_texture(glow::TEXTURE_2D, None); Target { fbo, color, depth, out, tex, w, h }
    } }
    /// Free everything but the finished texture (thumbnails keep only that).
    pub fn free_target(&self, gl: &glow::Context, t: &Target, texture: bool) { unsafe { gl.delete_framebuffer(t.fbo); gl.delete_framebuffer(t.out); gl.delete_renderbuffer(t.color); gl.delete_renderbuffer(t.depth); if texture { gl.delete_texture(t.tex); } } }

    pub fn draw(&mut self, gl: &glow::Context, h: &Head, d: &Drawn, t: &Target, cam: Camera, light: Light, small: bool) { unsafe {
        self.tick += 1; let tick = self.tick;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.fbo)); gl.viewport(0, 0, t.w, t.h);
        gl.disable(glow::SCISSOR_TEST); gl.disable(glow::BLEND); gl.disable(glow::CULL_FACE); gl.disable(glow::FRAMEBUFFER_SRGB); gl.depth_mask(true); gl.color_mask(true, true, true, true);
        gl.clear_depth_f32(1.0); gl.clear(glow::DEPTH_BUFFER_BIT);
        // key dir, key, fill dir, fill, rim dir, rim, sky, ground, background edge, background glow
        let l: [[f32; 3]; 10] = match light {
            Light::Studio => [[0.55, 0.9, 0.55], [1.55, 1.47, 1.38], [-0.9, 0.5, 0.1], [0.24, 0.28, 0.34], [-0.7, -0.9, 0.5], [1.0, 1.1, 1.25], [0.30, 0.32, 0.36], [0.13, 0.12, 0.11], [0.075, 0.082, 0.092], [0.185, 0.198, 0.215]],
            Light::Daylight => [[0.35, 0.6, 0.9], [2.0, 1.92, 1.75], [-0.8, 0.6, 0.0], [0.25, 0.3, 0.38], [-0.4, -0.9, 0.6], [0.8, 0.85, 0.9], [0.50, 0.58, 0.72], [0.22, 0.20, 0.17], [0.30, 0.35, 0.39], [0.47, 0.53, 0.57]],
            Light::Hearth => [[0.8, 0.7, -0.05], [1.95, 1.15, 0.55], [-0.8, 0.5, 0.3], [0.10, 0.11, 0.17], [-0.8, -0.6, 0.4], [0.7, 0.42, 0.22], [0.15, 0.13, 0.13], [0.16, 0.09, 0.05], [0.055, 0.042, 0.035], [0.17, 0.115, 0.075]],
            Light::Night => [[-0.4, 0.6, 0.85], [0.50, 0.66, 0.95], [0.8, 0.5, 0.1], [0.07, 0.09, 0.14], [0.7, -0.8, 0.5], [0.45, 0.6, 0.85], [0.13, 0.17, 0.25], [0.04, 0.05, 0.07], [0.028, 0.038, 0.055], [0.075, 0.098, 0.135]],
        };
        gl.disable(glow::DEPTH_TEST); gl.bind_vertex_array(Some(self.empty)); gl.use_program(Some(self.bg));
        let u = |p, n: &str| gl.get_uniform_location(p, n);
        gl.uniform_3_f32_slice(u(self.bg, "c0").as_ref(), &l[8]); gl.uniform_3_f32_slice(u(self.bg, "c1").as_ref(), &l[9]); gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.enable(glow::DEPTH_TEST); gl.depth_func(glow::LEQUAL);
        let p = self.prog; gl.use_program(Some(p));
        let (mvp, eye) = cam.matrix(t.w as f32 / t.h as f32);
        gl.uniform_matrix_4_f32_slice(u(p, "mvp").as_ref(), false, &mvp.to_cols_array()); gl.uniform_3_f32(u(p, "eye").as_ref(), eye.x, eye.y, eye.z);
        // the key light follows the camera a little so faces stay readable while turning
        let turn = |v: [f32; 3], a: f32| { let (s, c) = (a.sin(), a.cos()); [v[0] * c + v[1] * s, v[1] * c - v[0] * s, v[2]] };
        for (n, v) in [("key", turn(l[0], cam.yaw)), ("keyc", l[1]), ("fill", turn(l[2], cam.yaw)), ("fillc", l[3]), ("rim", turn(l[4], cam.yaw)), ("rimc", l[5]), ("sky", l[6]), ("ground", l[7])] { gl.uniform_3_f32_slice(u(p, n).as_ref(), &v); }
        gl.uniform_3_f32_slice(u(p, "c0").as_ref(), &l[8]); gl.uniform_3_f32_slice(u(p, "c1").as_ref(), &l[9]); gl.uniform_2_f32(u(p, "res").as_ref(), t.w as f32, t.h as f32); gl.uniform_1_f32(u(p, "fade").as_ref(), if d.whole { 0.0 } else { 1.0 });
        for i in 0..5 { gl.uniform_1_i32(u(p, &format!("t{i}")).as_ref(), i); }
        let mut order: Vec<usize> = (0..h.pieces.len()).collect();
        let class = |i: &usize| { let s = &h.pieces[*i].shape; let f = s.alpha.map(|a| a.0).unwrap_or(0); if f & 1 != 0 { 2 } else { (f & 0x200 != 0) as i32 } };
        let hair = |i: &usize| h.pieces[*i].part.as_ref().map(|q| q.kind == 3).unwrap_or(h.pieces[*i].shape.name.to_ascii_lowercase().contains("hair")) as i32;
        order.sort_by_key(|i| (class(i), hair(i)));
        for i in order {
            if h.pieces[i].shape.mat.is_none() { continue; } // collision helpers of physics hair: never visible
            let (q, me) = (&h.pieces[i], &d.meshes[i]); let mt = q.shape.mat.clone().unwrap_or_default();
            for (s, f) in q.tex.iter().enumerate() {
                let mut x = self.texs.get_mut(&(f.clone(), small)).map(|t| { t.used = tick; t.t });
                if s == 3 && q.kind == Kind::Face { if let Some(k) = d.skin { x = Some(k); } }
                gl.active_texture(glow::TEXTURE0 + s as u32); gl.bind_texture(glow::TEXTURE_2D, Some(x.unwrap_or(match s { 0 => self.white, 1 => self.flat, 4 => self.quarter, 3 => self.half, _ => self.quarter })));
            }
            let msn = (mt.flags1 & 0x1000 != 0) as i32;
            let kind = match q.kind { Kind::Face => 0, Kind::Hair => 1, Kind::Skin => 2, Kind::Plain if q.slot == crate::outfit::CLOTH => 4, Kind::Plain => 3 };
            gl.uniform_1_i32(u(p, "kind").as_ref(), kind); gl.uniform_1_i32(u(p, "msn").as_ref(), msn); gl.uniform_3_f32_slice(u(p, "tint").as_ref(), &q.tint);
            gl.uniform_1_f32(u(p, "spec").as_ref(), mt.spec); gl.uniform_1_f32(u(p, "gloss").as_ref(), mt.gloss);
            let (fl, th) = q.shape.alpha.unwrap_or((0, 0)); let blend = fl & 1 != 0; let test = fl & 0x200 != 0;
            gl.uniform_1_i32(u(p, "blend").as_ref(), blend as i32); gl.uniform_1_f32(u(p, "cut").as_ref(), if test { th as f32 / 255.0 } else if blend { 0.0 } else { -1.0 });
            if blend { gl.enable(glow::BLEND); gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE); gl.depth_mask(false); gl.enable(glow::POLYGON_OFFSET_FILL); gl.polygon_offset(-1.0, -2.0); }
            else { gl.disable(glow::BLEND); gl.depth_mask(true); gl.disable(glow::POLYGON_OFFSET_FILL); if test { gl.enable(glow::SAMPLE_ALPHA_TO_COVERAGE); } }
            if mt.flags2 & 0x10 == 0 { gl.enable(glow::CULL_FACE); gl.cull_face(glow::BACK); } else { gl.disable(glow::CULL_FACE); }
            gl.bind_vertex_array(Some(me.vao)); gl.draw_elements(glow::TRIANGLES, me.n, glow::UNSIGNED_SHORT, 0);
            gl.disable(glow::SAMPLE_ALPHA_TO_COVERAGE);
        }
        gl.bind_vertex_array(None); gl.depth_mask(true); gl.disable(glow::POLYGON_OFFSET_FILL); gl.disable(glow::CULL_FACE); gl.disable(glow::DEPTH_TEST); gl.disable(glow::BLEND);
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.fbo)); gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(t.out));
        gl.blit_framebuffer(0, 0, t.w, t.h, 0, 0, t.w, t.h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        for s in 0..5 { gl.active_texture(glow::TEXTURE0 + s); gl.bind_texture(glow::TEXTURE_2D, None); } gl.active_texture(glow::TEXTURE0); gl.use_program(None);
    } }
}
