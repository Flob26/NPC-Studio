//! NIF meshes: just what a head needs. Skyrim SE (100) and LE (83) streams.
use crate::{text, Rd};
use glam::{Mat3, Vec3};
use half::f16;

#[derive(Clone, Copy, Debug)]
pub struct Xf { pub r: Mat3, pub t: Vec3, pub s: f32 }
impl Xf {
    pub const ID: Xf = Xf { r: Mat3::IDENTITY, t: Vec3::ZERO, s: 1.0 };
    pub fn apply(&self, v: Vec3) -> Vec3 { self.r * v * self.s + self.t }
    /// Numbers that a position can have, and a size that can be undone.
    pub fn sound(&self) -> bool { self.r.is_finite() && self.t.is_finite() && self.t.length() < 1e6 && self.s.is_finite() && self.s.abs() > 1e-4 && self.s.abs() < 1e4 }
    pub fn inverse(&self) -> Xf { let r = self.r.inverse(); let s = 1.0 / self.s; Xf { r, t: r * self.t * -s, s } }
    pub fn mul(&self, o: &Xf) -> Xf { Xf { r: self.r * o.r, t: self.apply(o.t), s: self.s * o.s } }
}
#[derive(Clone, Default, Debug)]
pub struct Material {
    pub kind: u32, pub flags1: u32, pub flags2: u32, pub tex: Vec<String>, pub tint: Option<[f32; 3]>, pub emissive: [f32; 3], pub emissive_mult: f32,
    pub alpha: f32, pub gloss: f32, pub spec_color: [f32; 3], pub spec: f32, pub env: f32, pub uv_offset: [f32; 2], pub uv_scale: [f32; 2],
}
#[derive(Clone, Debug)]
pub struct Shape {
    pub name: String, pub xf: Xf, pub pos: Vec<[f32; 3]>, pub nrm: Vec<[f32; 3]>, pub tan: Vec<[f32; 4]>, pub uv: Vec<[f32; 2]>, pub col: Vec<[u8; 4]>,
    pub tris: Vec<[u16; 3]>, pub mat: Option<Material>, pub alpha: Option<(u16, u8)>, pub dynamic: bool,
    pub bones: Vec<String>, pub skin: Vec<([f32; 4], [u8; 4])>, pub bone_xf: Vec<Xf>, pub skin_xf: Xf, pub hidden: bool, pub index: usize, /// vertex space -> head space, for meshes modelled in body space
    pub view: Option<Xf>, bit: Vec<[f32; 2]>, bitx: Vec<f32>,
}
#[cfg(test)]
impl Shape { pub fn bare() -> Shape { Shape { name: String::new(), xf: Xf::ID, pos: vec![], nrm: vec![], tan: vec![], uv: vec![], col: vec![], tris: vec![], mat: None, alpha: None, dynamic: false, bones: vec![], skin: vec![], bone_xf: vec![], skin_xf: Xf::ID, hidden: false, index: 0, view: None, bit: vec![], bitx: vec![] } } }
pub struct Node { pub name: String, pub xf: Xf }
pub struct Nif { pub bsver: u32, pub shapes: Vec<Shape>, pub nodes: Vec<Node> }

struct Ctx<'a> { d: &'a [u8], types: Vec<String>, off: Vec<(usize, usize)>, strs: Vec<String> }
impl<'a> Ctx<'a> {
    fn blk(&self, i: i32) -> Option<(&str, Rd<'a>)> {
        let i = usize::try_from(i).ok()?; let (o, l) = *self.off.get(i)?;
        Some((&self.types[i], Rd::new(self.d.get(o..o + l)?)))
    }
    fn s(&self, i: i32) -> String { usize::try_from(i).ok().and_then(|i| self.strs.get(i)).cloned().unwrap_or_default() }
}
fn xf(r: &mut Rd) -> Option<Xf> {
    let t = Vec3::from(r.v3()?);
    let m = [r.v3()?, r.v3()?, r.v3()?];
    Some(Xf { t, r: Mat3::from_cols(m[0].into(), m[1].into(), m[2].into()).transpose(), s: r.f32()? })
}
struct Av { name: String, xf: Xf, flags: u32 }
fn avobj(c: &Ctx, r: &mut Rd, props: bool) -> Option<Av> {
    let name = c.s(r.i32()?);
    let n = r.u32()? as usize; r.skip(n.checked_mul(4)?)?; r.skip(4)?;
    let flags = r.u32()?;
    let x = xf(r)?;
    if props { let n = r.u32()? as usize; r.skip(n * 4)?; }
    r.skip(4)?;
    Some(Av { name, xf: if x.sound() { x } else { Xf::ID }, flags })
}
fn unit(b: &[u8]) -> [f32; 3] { [b[0] as f32 / 127.5 - 1.0, b[1] as f32 / 127.5 - 1.0, b[2] as f32 / 127.5 - 1.0] }
fn h(b: &[u8]) -> f32 { f16::from_le_bytes([b[0], b[1]]).to_f32() }

fn vertices(s: &mut Shape, desc: u64, data: &[u8]) -> Option<()> {
    let stride = (desc & 0xf) as usize * 4;
    if stride == 0 { return None; }
    let at = |sh: u32| (desc >> sh & 0xf) as usize * 4;
    let fl = desc >> 44;
    let (mut bx, mut byz) = (vec![], vec![]);
    for v in data.chunks_exact(stride) {
        if fl & 1 != 0 { if stride < 12 { return None; } let g = |i: usize| f32::from_le_bytes(v[i..i + 4].try_into().unwrap()); s.pos.push([g(0), g(4), g(8)]); if stride >= 16 { bx.push(g(12)); } }
        if fl & 2 != 0 { let o = at(8); let b = v.get(o..o + 4)?; s.uv.push([h(b), h(&b[2..])]); }
        if fl & 8 != 0 { let o = at(16); s.nrm.push(unit(v.get(o..o + 4)?)); }
        if fl & 0x10 != 0 { let o = at(20); let b = v.get(o..o + 4)?; let t = unit(b); s.tan.push([t[0], t[1], t[2], 1.0]); let n = v.get(at(16) + 3).copied().unwrap_or(128); byz.push([n as f32 / 127.5 - 1.0, b[3] as f32 / 127.5 - 1.0]); }
        if fl & 0x20 != 0 { let o = at(24); s.col.push(v.get(o..o + 4)?.try_into().ok()?); }
        if fl & 0x40 != 0 { let o = at(28); let b = v.get(o..o + 12)?; s.skin.push(([h(b), h(&b[2..]), h(&b[4..]), h(&b[6..])], [b[8], b[9], b[10], b[11]])); }
    }
    if s.dynamic { bx.clear(); }
    s.bit = byz; s.bitx = bx;
    Some(())
}
fn handed(s: &mut Shape) {
    if s.bit.len() != s.tan.len() || s.bitx.len() != s.tan.len() || s.nrm.len() != s.tan.len() { return; }
    for i in 0..s.tan.len() { let n = Vec3::from(s.nrm[i]); let t = Vec3::new(s.tan[i][0], s.tan[i][1], s.tan[i][2]); let b = Vec3::new(s.bitx[i], s.bit[i][0], s.bit[i][1]); if n.cross(t).dot(b) < 0.0 { s.tan[i][3] = -1.0; } }
}
fn material(c: &Ctx, i: i32) -> Option<Material> {
    let (t, mut r) = c.blk(i)?;
    if t != "BSLightingShaderProperty" { return None; }
    let mut m = Material { kind: r.u32()?, ..Default::default() };
    r.skip(4)?; let n = r.u32()? as usize; r.skip(n * 4)?; r.skip(4)?;
    m.flags1 = r.u32()?; m.flags2 = r.u32()?;
    m.uv_offset = [r.f32()?, r.f32()?]; m.uv_scale = [r.f32()?, r.f32()?];
    if m.uv_offset.iter().chain(&m.uv_scale).any(|v| !v.is_finite()) { m.uv_offset = [0.0; 2]; m.uv_scale = [1.0; 2]; }
    let ts = r.i32()?;
    m.emissive = r.v3()?; m.emissive_mult = r.f32()?;
    r.skip(4)?; m.alpha = r.f32()?; r.skip(4)?; m.gloss = r.f32()?; m.spec_color = r.v3()?; m.spec = r.f32()?;
    r.skip(8)?;
    match m.kind { 1 => m.env = r.f32()?, 5 | 6 => m.tint = Some(r.v3()?), 16 => m.env = r.f32()?, _ => {} }
    m.tint = m.tint.filter(|t| t.iter().all(|v| v.is_finite()));
    if let Some(("BSShaderTextureSet", mut r)) = c.blk(ts) {
        let n = r.u32()?.min(16);
        for _ in 0..n { let l = r.u32()? as usize; m.tex.push(text(r.take(l)?)); }
    }
    Some(m)
}
fn alpha(c: &Ctx, i: i32) -> Option<(u16, u8)> {
    let (t, mut r) = c.blk(i)?;
    if t != "NiAlphaProperty" { return None; }
    r.skip(4)?; let n = r.u32()? as usize; r.skip(n * 4)?; r.skip(4)?;
    Some((r.u16()?, r.u8()?))
}
fn skin(c: &Ctx, i: i32, s: &mut Shape, bsver: u32) -> Option<()> {
    let (_, mut r) = c.blk(i)?;
    let data = r.i32()?; let part = r.i32()?; r.skip(4)?;
    let n = r.u32()? as usize;
    for _ in 0..n {
        let b = r.i32()?;
        s.bones.push(c.blk(b).and_then(|(_, mut r)| r.i32()).map(|i| c.s(i)).unwrap_or_default());
    }
    if let Some((_, mut r)) = c.blk(data) {
        let sx = |r: &mut Rd| { let m = [r.v3()?, r.v3()?, r.v3()?]; let t = r.v3()?; Some(Xf { r: Mat3::from_cols(m[0].into(), m[1].into(), m[2].into()).transpose(), t: t.into(), s: r.f32()? }) };
        s.skin_xf = sx(&mut r)?;
        let n = r.u32()?; let hw = r.u8()?; let old = bsver < 100 && hw != 0 && s.skin.is_empty(); if old { s.skin = vec![([0.0; 4], [0; 4]); s.pos.len()]; }
        for b in 0..n { s.bone_xf.push(sx(&mut r)?); r.skip(16)?; let k = r.u16()? as usize; if !old { if hw != 0 { r.skip(k * 6)?; } continue; }
            // the old format keeps the weights here, bone by bone; a point goes with four bones at most
            for _ in 0..k { let (v, w) = (r.u16()? as usize, r.f32()?); let (Some(x), Ok(b)) = (s.skin.get_mut(v), u8::try_from(b)) else { continue }; let i = (0..4).min_by(|i, j| x.0[*i].total_cmp(&x.0[*j])).unwrap_or(0); if w > x.0[i] { x.0[i] = w; x.1[i] = b; } } }
    }
    if bsver == 100 {
        let (_, mut r) = c.blk(part)?;
        let np = r.u32()?;
        let ds = r.u32()? as usize; r.skip(4)?; let desc = r.u64()?;
        let vd = r.take(ds)?;
        if s.uv.is_empty() && s.nrm.is_empty() { vertices(s, desc, vd)?; }
        if s.tris.is_empty() {
            for _ in 0..np {
                let nv = r.u16()? as usize; let nt = r.u16()? as usize; let nb = r.u16()? as usize; let ns = r.u16()? as usize; let nw = r.u16()? as usize;
                r.skip(nb * 2)?;
                if r.u8()? != 0 { r.skip(nv * 2)?; }
                if r.u8()? != 0 { r.skip(nv * nw * 4)?; }
                let mut sl = 0; for _ in 0..ns { sl += r.u16()? as usize; }
                if r.u8()? != 0 { r.skip(if ns > 0 { sl * 2 } else { nt * 6 })?; }
                if r.u8()? != 0 { r.skip(nv * nw)?; }
                r.skip(2 + 8)?;
                for _ in 0..nt { s.tris.push([r.u16()?, r.u16()?, r.u16()?]); }
            }
        }
    }
    Some(())
}
/// Damaged files hold points that are nowhere and triangles of points that do not exist. Lists that do not fit the points are worth nothing.
fn mend(s: &mut Shape) {
    let n = s.pos.len(); let far = |v: &[f32]| v.iter().any(|v| !v.is_finite() || v.abs() > 1e6);
    for p in &mut s.pos { if far(p) { *p = [0.0; 3]; } } for p in &mut s.nrm { if far(p) { *p = [0.0, 1.0, 0.0]; } } for p in &mut s.tan { if far(p) { *p = [0.0, 0.0, 0.0, 1.0]; } } for p in &mut s.uv { if far(p) { *p = [0.0; 2]; } }
    if s.nrm.len() != n { s.nrm.clear(); } if s.tan.len() != n { s.tan.clear(); } if s.uv.len() != n { s.uv.clear(); } if s.col.len() != n { s.col.clear(); } if s.skin.len() != n { s.skin.clear(); }
    s.tris.retain(|t| t.iter().all(|i| (*i as usize) < n));
}
fn blank(a: Av) -> Shape {
    Shape { name: a.name, xf: a.xf, pos: vec![], nrm: vec![], tan: vec![], uv: vec![], col: vec![], tris: vec![], mat: None, alpha: None, dynamic: false, bones: vec![], skin: vec![], bone_xf: vec![], skin_xf: Xf::ID, hidden: a.flags & 1 != 0, index: 0, view: None, bit: vec![], bitx: vec![] }
}
fn shape(c: &Ctx, i: i32, bsver: u32) -> Option<Shape> {
    let (t, mut r) = c.blk(i)?;
    match t {
        "BSTriShape" | "BSDynamicTriShape" | "BSMeshLODTriShape" | "BSSubIndexTriShape" => {
            let mut s = blank(avobj(c, &mut r, false)?);
            r.skip(16)?;
            let (sk, sh, al) = (r.i32()?, r.i32()?, r.i32()?);
            let desc = r.u64()?;
            let nt = r.u16()? as usize; let nv = r.u16()? as usize;
            let ds = r.u32()? as usize;
            if ds > 0 {
                vertices(&mut s, desc, r.take(nv * (desc & 0xf) as usize * 4)?);
                for _ in 0..nt { s.tris.push([r.u16()?, r.u16()?, r.u16()?]); }
            }
            let ps = r.u32()? as usize; if ps > 0 { r.skip(nv * 12 + nt * 6)?; }
            let mut dynx = vec![];
            if t == "BSDynamicTriShape" {
                s.dynamic = true;
                let n = r.u32()? as usize / 16; if n != nv { return None; }
                s.pos.clear();
                for _ in 0..n { s.pos.push(r.v3()?); dynx.push(r.f32()?); }
            }
            let dynpos = s.dynamic.then(|| std::mem::take(&mut s.pos));
            skin(c, sk, &mut s, bsver);
            if let Some(p) = dynpos { if !p.is_empty() { s.pos = p; } s.bitx = dynx; }
            handed(&mut s); mend(&mut s);
            s.mat = material(c, sh); s.alpha = alpha(c, al);
            Some(s)
        }
        "NiTriShape" | "NiTriStrips" | "BSLODTriShape" => {
            let mut s = blank(avobj(c, &mut r, false)?);
            let (dt, sk) = (r.i32()?, r.i32()?);
            let nm = r.u32()? as usize; r.skip(nm * 8 + 4 + 1)?;
            let (sh, al) = (r.i32()?, r.i32()?);
            let (dtn, mut r) = c.blk(dt)?;
            r.skip(4)?; let nv = r.u16()? as usize; r.skip(2)?;
            if r.u8()? != 0 { for _ in 0..nv { s.pos.push(r.v3()?); } }
            let vf = r.u16()?; r.skip(4)?;
            if r.u8()? != 0 { for _ in 0..nv { s.nrm.push(r.v3()?); } if vf & 0xf000 != 0 { for _ in 0..nv { let t = r.v3()?; s.tan.push([t[0], t[1], t[2], 1.0]); } r.skip(nv * 12)?; } }
            r.skip(16)?;
            if r.u8()? != 0 { for _ in 0..nv { let mut c = [0u8; 4]; for x in &mut c { *x = (r.f32()?.clamp(0.0, 1.0) * 255.0) as u8; } s.col.push(c); } }
            if vf & 1 != 0 { for _ in 0..nv { s.uv.push([r.f32()?, r.f32()?]); } }
            r.skip(2 + 4)?;
            r.skip(2)?;
            if dtn == "NiTriShapeData" { let np = r.u32()? as usize / 3; if r.u8()? != 0 { for _ in 0..np { s.tris.push([r.u16()?, r.u16()?, r.u16()?]); } } }
            else {
                let ns = r.u16()? as usize; let mut l = vec![]; for _ in 0..ns { l.push(r.u16()? as usize); }
                if r.u8()? != 0 { for n in l { let mut p = vec![]; for _ in 0..n { p.push(r.u16()?); } for k in 2..n { let t = if k % 2 == 0 { [p[k - 2], p[k - 1], p[k]] } else { [p[k - 1], p[k - 2], p[k]] }; if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] { s.tris.push(t); } } } }
            }
            skin(c, sk, &mut s, bsver); mend(&mut s);
            s.mat = material(c, sh); s.alpha = alpha(c, al);
            Some(s)
        }
        _ => None,
    }
}
pub fn parse(d: &[u8]) -> Option<Nif> {
    let nl = d.iter().take(80).position(|c| *c == b'\n')?;
    let mut r = Rd { d, p: nl + 1 };
    if r.u32()? != 0x1402_0007 { return None; }
    r.skip(1)?; r.skip(4)?;
    let nb = r.u32()? as usize;
    let bsver = r.u32()?;
    if !(83..130).contains(&bsver) || nb > 1 << 20 { return None; }
    for _ in 0..3 { let l = r.u8()? as usize; r.skip(l)?; }
    let nt = r.u16()? as usize; let mut tn = Vec::with_capacity(nt);
    for _ in 0..nt { let l = r.u32()? as usize; tn.push(text(r.take(l)?)); }
    let mut types = Vec::with_capacity(nb);
    for _ in 0..nb { types.push(tn.get((r.u16()? & 0x7fff) as usize)?.clone()); }
    let mut sz = Vec::with_capacity(nb); for _ in 0..nb { sz.push(r.u32()? as usize); }
    let ns = r.u32()? as usize; r.skip(4)?;
    let mut strs = Vec::with_capacity(ns.min(1 << 20)); for _ in 0..ns { let l = r.u32()? as usize; strs.push(text(r.take(l)?)); }
    let ng = r.u32()? as usize; r.skip(ng * 4)?;
    let mut off = Vec::with_capacity(nb); let mut p = r.p; for s in sz { off.push((p, s)); p = p.checked_add(s)?; }
    let c = Ctx { d, types, off, strs };
    let mut out = Nif { bsver, shapes: vec![], nodes: vec![] };
    // walk the scene graph from block 0
    let mut stack = vec![(0i32, Xf::ID, 0)];
    let mut seen = std::collections::HashSet::new();
    while let Some((i, w, depth)) = stack.pop() {
        if depth > 64 || !seen.insert(i) { continue; }
        let Some((t, mut r)) = c.blk(i) else { continue };
        if t.contains("Node") || t == "BSFaceGenNiNode" || t == "BSFaceGenNiNodeSkinned" {
            let Some(a) = avobj(&c, &mut r, false) else { continue };
            let wx = w.mul(&a.xf);
            out.nodes.push(Node { name: a.name, xf: wx });
            let n = r.u32().unwrap_or(0);
            let mut ch = vec![]; for _ in 0..n.min(100_000) { if let Some(c) = r.i32() { ch.push(c); } else { break; } }
            for c in ch.into_iter().rev() { stack.push((c, wx, depth + 1)); }
        } else if let Some(mut s) = shape(&c, i, bsver) { s.xf = w.mul(&s.xf); s.index = out.shapes.len(); out.shapes.push(s); }
    }
    for s in &mut out.shapes {
        let Some(i) = s.bones.iter().position(|b| b == "NPC Head [Head]").or((!s.bones.is_empty()).then_some(0)) else { continue }; let Some(b) = s.bone_xf.get(i) else { continue };
        let node = |n: &str| out.nodes.iter().find(|x| x.name == n).map(|x| x.xf); let m = if s.bones[i] == "NPC Head [Head]" { *b } else { let (Some(w), Some(h)) = (node(&s.bones[i]), node("NPC Head [Head]")) else { continue }; let r = h.r.transpose(); Xf { r, t: r * -h.t, s: 1.0 }.mul(&w).mul(b) };
        if !m.sound() { continue; } if m.t.length() > 0.5 || (m.s - 1.0).abs() > 0.01 || m.r.x_axis.x < 0.99 || m.r.y_axis.y < 0.99 { s.view = Some(m); }
    }
    Some(out)
}
#[cfg(test)]
/// The old format has its weights bone by bone. The four strongest of a point are kept, and points that do not exist are left out.
#[test]
fn old_weights() {
    let ints = |v: &[i32]| v.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>(); let place = |t: bool| { let r = [1.0f32, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]; let e = if t { [0.0f32, 0.0, 5.0, 1.0] } else { [0.0, 0.0, 0.0, 1.0] }; r.iter().chain(&e).flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>() };
    let mut data = place(false); data.extend(5u32.to_le_bytes()); data.push(1); for b in 0..5 { data.extend(place(true)); data.extend([0; 16]); let l: &[(u16, f32)] = &[(0, [0.1, 0.4, 0.05, 0.2, 0.25][b]), (1, if b == 2 { 1.0 } else { 0.0 }), (9, 1.0)]; data.extend((l.len() as u16).to_le_bytes()); for (v, w) in l { data.extend(v.to_le_bytes()); data.extend(w.to_le_bytes()); } }
    let inst = ints(&[1, -1, -1, 5, 2, 2, 2, 2, 2]); let node = ints(&[0]); let d = [inst.clone(), data.clone(), node.clone()].concat(); let c = Ctx { d: &d, types: ["NiSkinInstance", "NiSkinData", "NiNode"].map(String::from).into(), off: vec![(0, inst.len()), (inst.len(), data.len()), (inst.len() + data.len(), node.len())], strs: vec!["Hip".into()] };
    let mut s = Shape::bare(); s.pos = vec![[0.0; 3]; 2]; assert!(skin(&c, 0, &mut s, 83).is_some()); assert_eq!((s.bones.len(), s.bone_xf.len(), s.bone_xf[4].t.z, s.skin.len()), (5, 5, 5.0, 2)); let mut l: Vec<_> = (0..4).map(|i| (s.skin[0].1[i], s.skin[0].0[i])).collect(); l.sort_by_key(|x| x.0); assert_eq!(l, [(0, 0.1), (1, 0.4), (3, 0.2), (4, 0.25)]); assert_eq!((s.skin[1].0.iter().sum::<f32>(), s.skin[1].1[0]), (1.0, 2));
}
