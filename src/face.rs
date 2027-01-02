//! Records -> head: which parts an NPC wears, and the morphs that shape them.
use crate::{esp::*, nif, norm, rooted, setup::Game, text, tri, vfs::Vfs};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tint { pub index: u16, pub color: [u8; 4], pub value: f32, pub preset: i16 }
#[derive(Clone, Debug, Default)]
pub struct Npc {
    pub key: Key, pub edid: String, pub name: String, pub female: bool, pub flags: u32, pub template_flags: u16, pub template: Key, pub race: Key,
    pub parts: Vec<Key>, pub hair_color: Key, pub skin: Key, pub face_tex: Key, pub qnam: Option<[f32; 3]>, pub sliders: Vec<f32>, pub presets: Option<[u32; 4]>,
    pub tints: Vec<Tint>, pub weight: f32, pub height: f32, pub plugin: u16, /// clothes that were picked here; None: what the load order gives them
    pub wear: Option<Vec<Key>>,
}
fn f(b: &[u8], i: usize) -> f32 { f32::from_bits(u32le(b.get(i * 4..).unwrap_or(&[]))) }
pub fn npc_from(db: &Db, key: Key, l: Loc) -> Npc {
    let d = db.data(l); let p = l.plugin;
    let mut n = Npc { key, plugin: p, hair_color: NONE, skin: NONE, face_tex: NONE, race: NONE, template: NONE, weight: 50.0, height: 1.0, ..Default::default() };
    for (t, b) in subs(&d) {
        match &t {
            b"EDID" => n.edid = text(b), b"FULL" => n.name = db.name(key, l, &t, b),
            b"ACBS" => { n.flags = u32le(b); n.female = n.flags & 1 != 0; n.template_flags = b.get(18..20).map(|x| u16::from_le_bytes([x[0], x[1]])).unwrap_or(0); }
            b"TPLT" => n.template = db.resolve(p, u32le(b)), b"RNAM" => n.race = db.resolve(p, u32le(b)),
            b"PNAM" => n.parts.push(db.resolve(p, u32le(b))), b"HCLF" => n.hair_color = db.resolve(p, u32le(b)), b"DOFT" => n.wear = crate::wear::read(db, l, db.resolve(p, u32le(b))),
            b"WNAM" => n.skin = db.resolve(p, u32le(b)), b"FTST" => n.face_tex = db.resolve(p, u32le(b)),
            b"QNAM" => n.qnam = Some([f(b, 0), f(b, 1), f(b, 2)]).filter(|c| c.iter().all(|v| v.is_finite())),
            b"NAM6" => n.height = f(b, 0), b"NAM7" => n.weight = Some(f(b, 0)).filter(|w| w.is_finite()).unwrap_or(50.0),
            b"NAM9" => n.sliders = (0..b.len() / 4).map(|i| f(b, i)).collect(),
            b"NAMA" => n.presets = Some([0, 1, 2, 3].map(|i| u32le(b.get(i * 4..).unwrap_or(&[])))),
            b"TINI" => n.tints.push(Tint { index: u16le(b), preset: -1, ..Default::default() }),
            b"TINC" => if let Some(x) = n.tints.last_mut() { x.color = b.try_into().unwrap_or_default() },
            b"TINV" => if let Some(x) = n.tints.last_mut() { x.value = u32le(b) as f32 / 100.0 },
            b"TIAS" => if let Some(x) = n.tints.last_mut() { x.preset = u16le(b) as i16 },
            _ => {}
        }
    }
    n
}
pub fn npc(db: &Db, k: Key) -> Option<Npc> { let (t, l) = db.winner(k)?; (&t == b"NPC_").then(|| npc_from(db, k, l)) }

#[derive(Clone, Debug, Default)]
pub struct HeadPart { pub key: Key, pub edid: String, pub name: String, pub model: String, pub flags: u8, pub kind: u32, pub extra: Vec<Key>, pub tris: [String; 3], pub texset: Key, pub color: Key, pub races: Key }
impl HeadPart { /// the part that stands for no scar at all
    pub fn no_scar(&self) -> bool { let e = self.edid.to_lowercase(); self.kind == 5 && (e.contains("noscar") || e.contains("nogash")) }
    /// Is there anything to see? Some hair mods leave the hair itself empty and hang all of its meshes on it as extra parts.
    pub fn has_mesh(&self, db: &Db) -> bool { !self.model.is_empty() || self.extra.iter().any(|e| head_part(db, *e).is_some_and(|x| !x.model.is_empty() && x.model != "meshes\\")) } }
pub fn head_part(db: &Db, k: Key) -> Option<HeadPart> {
    let (t, l) = db.winner(k)?; if &t != b"HDPT" { return None; }
    let d = db.data(l); let p = l.plugin;
    let mut h = HeadPart { key: k, texset: NONE, color: NONE, races: NONE, ..Default::default() }; let mut slot = 9;
    for (t, b) in subs(&d) { match &t {
        b"EDID" => h.edid = text(b), b"FULL" => h.name = db.lstring(p, b), b"MODL" => h.model = rooted("meshes", &text(b)), b"DATA" => h.flags = b.first().copied().unwrap_or(0), b"PNAM" => h.kind = u32le(b),
        b"HNAM" => h.extra.push(db.resolve(p, u32le(b))), b"NAM0" => slot = u32le(b) as usize, b"NAM1" => if slot < 3 { h.tris[slot] = rooted("meshes", &text(b)) },
        b"TNAM" => h.texset = db.resolve(p, u32le(b)), b"CNAM" => h.color = db.resolve(p, u32le(b)), b"RNAM" => h.races = db.resolve(p, u32le(b)), _ => {}
    } }
    Some(h)
}
/// May this race wear the part? Parts without a race list fit everyone.
pub fn allowed(db: &Db, h: &HeadPart, race: Key) -> bool { !h.races.is_some() || db.winner(h.races).is_some_and(|(_, l)| subs(&db.data(l)).iter().any(|s| &s.0 == b"LNAM" && db.resolve(l.plugin, u32le(s.1)) == race)) }
#[derive(Clone, Debug, Default)]
pub struct TintMask { pub index: u16, pub file: String, pub kind: u16, pub default: Key, pub presets: Vec<(Key, f32, u16)>, /// what RaceMenu calls it, and the plugin that gave it to RaceMenu; empty for layers of the race
    pub name: String, pub by: u16 }
#[derive(Clone, Debug, Default)]
pub struct RaceSex { pub parts: Vec<(u32, Key)>, pub tints: Vec<TintMask>, pub face_tex: Vec<Key>, pub default_tex: Key, pub hair_colors: Vec<Key>, pub presets: Vec<Key>, /// hair colour of everyone whose record names none
    pub hair_default: Key }
#[derive(Clone, Debug, Default)]
pub struct Race { pub key: Key, pub edid: String, pub name: String, pub flags: u32, pub skin: Key, pub morph_race: Key, pub sex: [RaceSex; 2], /// tattoos that mods add through RaceMenu, the same for everyone
    pub more: Arc<Vec<TintMask>> }
impl Race { /// Every skin layer they can have: those of the race, then what RaceMenu adds.
    pub fn layers(&self, female: bool) -> impl Iterator<Item = &TintMask> { self.sex[female as usize].tints.iter().chain(self.more.iter()) } }
pub fn race(db: &Db, k: Key) -> Option<Race> { let (t, l) = db.winner(k)?; if &t != b"RACE" { return None; } race_from(db, k, l) }
pub fn race_from(db: &Db, k: Key, l: Loc) -> Option<Race> {
    let d = db.data(l); let p = l.plugin;
    let mut r = Race { key: k, skin: NONE, morph_race: NONE, more: db.tattoos.clone(), ..Default::default() };
    r.sex.iter_mut().for_each(|s| { s.default_tex = NONE; s.hair_default = NONE; });
    let (mut head, mut sx, mut idx) = (false, 0usize, 0u32);
    for (t, b) in subs(&d) { match &t {
        b"EDID" => r.edid = text(b), b"FULL" => r.name = db.lstring(p, b), b"DATA" => r.flags = u32le(b.get(32..).unwrap_or(&[])),
        b"WNAM" => r.skin = db.resolve(p, u32le(b)), b"NAM8" => r.morph_race = db.resolve(p, u32le(b)),
        b"HCLF" => for (i, c) in b.chunks_exact(4).take(2).enumerate() { r.sex[i].hair_default = db.resolve(p, u32le(c)); },
        b"NAM0" => head = true, b"MNAM" if head => sx = 0, b"FNAM" if head => sx = 1,
        _ if !head => {}
        b"INDX" => idx = u32le(b), b"HEAD" => r.sex[sx].parts.push((idx, db.resolve(p, u32le(b)))),
        b"RPRM" | b"RPRF" => r.sex[(&t == b"RPRF") as usize].presets.push(db.resolve(p, u32le(b))),
        b"AHCM" | b"AHCF" => r.sex[(&t == b"AHCF") as usize].hair_colors.push(db.resolve(p, u32le(b))),
        b"FTSM" | b"FTSF" => r.sex[(&t == b"FTSF") as usize].face_tex.push(db.resolve(p, u32le(b))),
        b"DFTM" | b"DFTF" => r.sex[(&t == b"DFTF") as usize].default_tex = db.resolve(p, u32le(b)),
        b"TINI" => r.sex[sx].tints.push(TintMask { index: u16le(b), default: NONE, ..Default::default() }),
        b"TINT" => if let Some(x) = r.sex[sx].tints.last_mut() { x.file = rooted("textures", &text(b)) },
        b"TINP" => if let Some(x) = r.sex[sx].tints.last_mut() { x.kind = u16le(b) },
        b"TIND" => { let k = db.resolve(p, u32le(b)); if let Some(x) = r.sex[sx].tints.last_mut() { x.default = k } }
        b"TINC" => { let k = db.resolve(p, u32le(b)); if let Some(x) = r.sex[sx].tints.last_mut() { x.presets.push((k, 0.0, 0)) } }
        b"TINV" => if let Some(x) = r.sex[sx].tints.last_mut().and_then(|x| x.presets.last_mut()) { x.1 = f(b, 0) },
        b"TIRS" => if let Some(x) = r.sex[sx].tints.last_mut().and_then(|x| x.presets.last_mut()) { x.2 = u16le(b) },
        _ => {}
    } }
    Some(r)
}
pub fn color(db: &Db, k: Key) -> Option<[f32; 3]> {
    let (_, l) = db.winner(k)?; let d = db.data(l);
    subs(&d).iter().find(|s| &s.0 == b"CNAM" && s.1.len() > 2).map(|s| [s.1[0], s.1[1], s.1[2]].map(|c| c as f32 / 255.0))
}
pub fn texset(db: &Db, k: Key) -> Option<[String; 8]> {
    let (_, l) = db.winner(k)?; let d = db.data(l); let mut o: [String; 8] = Default::default();
    for (t, b) in subs(&d) { if &t[..3] == b"TX0" { let i = t[3].wrapping_sub(b'0') as usize; if i < 8 { o[i] = rooted("textures", &text(b)); } } }
    Some(o)
}
/// Where the exported face of an NPC lives. The folder is the plugin that defines the NPC.
pub fn facegen_paths(db: &Db, k: Key) -> (String, String) {
    let p = &db.plugins[k.plugin as usize]; facegen_names(&p.name, if p.light { k.id & 0xfff } else { k.id })
}
pub fn facegen_names(plugin: &str, id: u32) -> (String, String) {
    (norm(&format!("meshes\\actors\\character\\facegendata\\facegeom\\{plugin}\\{id:08x}.nif")), norm(&format!("textures\\actors\\character\\facegendata\\facetint\\{plugin}\\{id:08x}.dds")))
}
/// Follow "use traits" templates to the NPC that actually supplies the face. None = random (leveled list).
pub fn face_source(db: &Db, k: Key) -> Option<Key> {
    let mut k = k;
    for _ in 0..32 { let n = npc(db, k)?; if n.template_flags & 1 == 0 || !n.template.is_some() { return Some(k); } k = n.template; }
    None
}

/// The nineteen face sliders stored on an NPC: (name when negative, name when positive).
pub const SLIDERS: [(&str, &str); 19] = [
    ("NoseShort", "NoseLong"), ("NoseDown", "NoseUp"), ("JawUp", "JawDown"), ("JawNarrow", "JawWide"), ("JawBack", "JawForward"), ("CheeksDown", "CheeksUp"),
    ("CheeksIn", "CheeksOut"), ("EyesMoveDown", "EyesMoveUp"), ("EyesMoveIn", "EyesMoveOut"), ("BrowDown", "BrowUp"), ("BrowIn", "BrowOut"), ("BrowBack", "BrowForward"),
    ("LipMoveDown", "LipMoveUp"), ("LipMoveIn", "LipMoveOut"), ("ChinThin", "ChinWide"), ("ChinMoveUp", "ChinMoveDown"), ("Overbite", "Underbite"), ("EyesBack", "EyesForward"), ("", "VampireMorph")];
pub const PRESETS: [&str; 4] = ["NoseType", "", "EyesType", "LipType"];

/// Files that were read before. What was not used for the longest time goes when there is no room left: all hair of a big mod list would fill the memory of any PC.
struct Kept<T> { m: std::sync::Mutex<(HashMap<String, (Option<Arc<T>>, usize, u64)>, usize, u64)>, room: usize }
impl<T> Kept<T> {
    fn new(room: usize) -> Kept<T> { Kept { m: Default::default(), room } }
    fn get(&self, p: &str, make: impl FnOnce() -> Option<(T, usize)>) -> Option<Arc<T>> {
        { let mut l = self.m.lock().unwrap(); l.2 += 1; let now = l.2; if let Some(x) = l.0.get_mut(p) { x.2 = now; return x.0.clone(); } }
        let (x, n) = match make() { Some((x, n)) => (Some(Arc::new(x)), n), None => (None, 0) }; let mut l = self.m.lock().unwrap(); let l = &mut *l; let now = l.2; if let Some(old) = l.0.insert(p.into(), (x.clone(), n, now)) { l.1 -= old.1; } l.1 += n;
        if l.1 > self.room { let mut v: Vec<(u64, usize, String)> = l.0.iter().filter(|e| e.1.1 > 0).map(|(k, e)| (e.2, e.1, k.clone())).collect(); v.sort(); for (_, n, k) in v { if l.1 <= self.room / 4 * 3 { break; } l.0.remove(&k); l.1 -= n; } } x
    }
}
pub struct Cache { tris: Kept<tri::Tri>, nifs: Kept<nif::Nif>, masks: Kept<Mask> }
impl Default for Cache { fn default() -> Cache { Cache { tris: Kept::new(400 << 20), nifs: Kept::new(600 << 20), masks: Kept::new(200 << 20) } } }
pub struct Mask { pub w: usize, pub h: usize, pub v: Vec<u8>, /// a picture's own colors; empty for a mask
    pub rgb: Vec<[u8; 3]> }
impl Cache {
    pub fn mask(&self, v: &Vfs, p: &str) -> Option<Arc<Mask>> { self.masks.get(p, || v.read(p).and_then(|r| { let i = crate::dds::parse(&r)?.decode()?; Some((Mask { w: i.w, h: i.h, v: i.px.chunks_exact(4).map(|p| p[0]).collect(), rgb: vec![] }, i.w * i.h)) })) }
    /// What a layer paints: a mask, or a picture whose see-through parts stay free.
    pub fn layer(&self, v: &Vfs, m: &TintMask) -> Option<Arc<Mask>> { if m.kind != crate::tattoos::PICTURE { return self.mask(v, &m.file); } self.masks.get(&format!("picture {}", m.file), || v.read(&m.file).and_then(|r| { let i = crate::dds::parse(&r)?.decode()?; Some((Mask { w: i.w, h: i.h, v: i.px.chunks_exact(4).map(|p| p[3]).collect(), rgb: i.px.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect() }, i.w * i.h * 4)) })) }
    pub fn tri(&self, v: &Vfs, p: &str) -> Option<Arc<tri::Tri>> { self.tris.get(p, || v.read(p).and_then(|d| tri::parse(&d)).map(|t| { let n = (t.verts.len() + t.morphs.values().map(|m| m.len()).sum::<usize>()) * 12; (t, n) })) }
    pub fn nif(&self, v: &Vfs, p: &str) -> Option<Arc<nif::Nif>> { self.nifs.get(p, || v.read(p).and_then(|d| nif::parse(&d)).map(|m| { let n = m.shapes.iter().map(|s| s.pos.len() * 100 + s.tris.len() * 6).sum::<usize>() + 1000; (m, n) })) }
}
#[cfg(test)]
#[test]
fn kept_files() { let k: Kept<u8> = Kept::new(100); for i in 0..10 { k.get(&i.to_string(), || Some((i, 20))); k.get("0", || panic!("0 is used all the time")); } assert!(k.m.lock().unwrap().1 <= 100); let mut again = false; k.get("1", || { again = true; Some((1, 20)) }); assert!(again); assert!(k.get("none", || None).is_none()); }
/// Every head part the NPC ends up with: its own, race defaults for the types it leaves out, and their extra parts.
pub fn parts(db: &Db, n: &Npc, r: &Race) -> Vec<HeadPart> {
    let mut own: Vec<HeadPart> = n.parts.iter().filter_map(|k| head_part(db, *k)).collect();
    let have: Vec<u32> = own.iter().map(|h| h.kind).collect();
    for (_, k) in &r.sex[n.female as usize].parts { if let Some(h) = head_part(db, *k) { if (h.kind == 0 || !have.contains(&h.kind)) && !own.iter().any(|o| o.key == h.key) { own.push(h); } } }
    let mut out: Vec<HeadPart> = vec![]; let mut q: Vec<HeadPart> = own.into_iter().rev().collect();
    while let Some(h) = q.pop() { if out.iter().any(|o| o.key == h.key) || out.len() > 64 { continue; } for e in h.extra.iter().rev() { if let Some(x) = head_part(db, *e) { q.push(x); } } out.push(h); }
    out
}
/// Morph list (name, weight) for an NPC, split by which .tri file holds it: race file, chargen file.
pub fn morphs(db: &Db, n: &Npc, r: &Race) -> (String, Vec<(String, f32)>) {
    let mut m = vec![];
    for (i, v) in n.sliders.iter().enumerate().take(19) { if v.is_finite() && *v != 0.0 && v.abs() < 1e6 { let (a, b) = SLIDERS[i]; let s = if *v < 0.0 { a } else { b }; if !s.is_empty() { m.push((s.to_ascii_lowercase(), v.abs())); } } }
    if let Some(p) = n.presets { for i in 0..4 { if !PRESETS[i].is_empty() && p[i] != u32::MAX && p[i] != 0 { m.push((format!("{}{}", PRESETS[i], p[i]).to_ascii_lowercase(), 1.0)); } } }
    if r.edid.to_ascii_lowercase().contains("vampire") { m.push(("vampiremorph".into(), 1.0)); }
    let mr = if r.morph_race.is_some() { db.edid(r.morph_race) } else { r.edid.clone() };
    (if mr.is_empty() { r.edid.clone() } else { mr }.to_ascii_lowercase(), m)
}
pub fn apply(pos: &mut [[f32; 3]], t: &tri::Tri, name: &str, w: f32) -> bool {
    let Some(d) = t.morphs.get(name) else { return false }; if d.len() != pos.len() { return false; }
    for (p, d) in pos.iter_mut().zip(d) { for k in 0..3 { p[k] += d[k] * w; } } true
}
pub fn build_part(g: &Game, c: &Cache, h: &HeadPart, race_morph: &str, ms: &[(String, f32)], weight: f32) -> Option<Vec<nif::Shape>> {
    let n = c.nif(&g.vfs, &h.model)?; let mut out = n.shapes.clone();
    for s in &mut out {
        if let Some(t) = c.tri(&g.vfs, &h.tris[0]) { apply(&mut s.pos, &t, race_morph, 1.0); }
        if let Some(t) = c.tri(&g.vfs, &h.tris[1]) { apply(&mut s.pos, &t, "skinnymorph", 1.0 - (weight / 100.0).clamp(0.0, 1.0)); }
        if let Some(t) = c.tri(&g.vfs, &h.tris[2]) { for (m, w) in ms { apply(&mut s.pos, &t, m, *w); } }
    }
    Some(out)
}

/// Mask textures are greyscale; the red channel is the strength.
pub(crate) fn blend(out: &mut [[f32; 3]], size: usize, m: &Mask, t: &Tint) {
    use rayon::prelude::*; let c = [t.color[0], t.color[1], t.color[2]].map(|c| c as f32 / 255.0);
    out.par_chunks_mut(size).enumerate().for_each(|(y, row)| for (x, o) in row.iter_mut().enumerate() {
        let a = if m.w == size && m.h == size { m.v[y * size + x] as f32 / 255.0 } else { sample(m, (x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32) } * t.value.min(1.0);
        if a > 0.0 { let c = if m.rgb.is_empty() { c } else { let p = m.rgb[(((y as f32 + 0.5) / size as f32 * m.h as f32) as usize).min(m.h - 1) * m.w + (((x as f32 + 0.5) / size as f32 * m.w as f32) as usize).min(m.w - 1)]; [0, 1, 2].map(|k| c[k] * p[k] as f32 / 255.0) }; for k in 0..3 { o[k] += (c[k] - o[k]) * a; } }
    });
}
fn layer_order(r: &Race, female: bool) -> Vec<&TintMask> { r.layers(female).filter(|m| m.kind == 6).chain(r.layers(female).filter(|m| m.kind != 6)).collect() }
/// The face's skin colour: the skin-tone layer blended over neutral grey. This is also what the body uses.
pub fn skin_color(n: &Npc, r: &Race) -> Option<[f32; 3]> {
    r.sex[n.female as usize].tints.iter().filter(|m| m.kind == 6).find_map(|m| n.tints.iter().find(|t| t.index == m.index && t.value > 0.0)).map(|t| [0, 1, 2].map(|k| 0.5 + (t.color[k] as f32 / 255.0 - 0.5) * t.value.min(1.0)))
}
/// Shader tints as Bethesda's exporter writes them: hair is twice the colour record, skin-coloured parts use the face's skin colour.
pub fn hair_tint(db: &Db, n: &Npc) -> Option<[f32; 3]> { color(db, n.hair_color).map(|c| c.map(|v| v * 2.0)) }
/// The same, with the race's usual colour for people whose record names none, as the exporter does.
pub fn hair_tint_of(db: &Db, n: &Npc, r: &Race) -> Option<[f32; 3]> { hair_tint(db, n).or_else(|| color(db, r.sex[n.female as usize].hair_default).map(|c| c.map(|v| v * 2.0))) }
pub fn skin_tint(n: &Npc, r: &Race) -> Option<[f32; 3]> { skin_color(n, r).or(n.qnam) }
pub fn compose(g: &Game, c: &Cache, n: &Npc, r: &Race, size: usize) -> Vec<[f32; 3]> {
    let toned = skin_color(n, r).is_some(); let mut out = vec![if toned { [0.5; 3] } else { n.qnam.unwrap_or([0.5; 3]) }; size * size];
    for m in layer_order(r, n.female) { let Some(t) = n.tints.iter().find(|t| t.index == m.index && t.value > 0.0) else { continue }; if let Some(k) = c.layer(&g.vfs, m) { blend(&mut out, size, &k, t); } }
    out
}
/// For faces whose exported skin was painted by hand: keep it, and lay only newly added layers on top.
pub fn overlay(g: &Game, c: &Cache, base: &crate::dds::Image, old: &Npc, n: &Npc, r: &Race, size: usize) -> Vec<[f32; 3]> {
    let mut out: Vec<[f32; 3]> = (0..size * size).map(|i| { let (x, y) = (i % size * base.w / size, i / size * base.h / size); let p = (y * base.w + x) * 4; [0, 1, 2].map(|k| base.px[p + k] as f32 / 255.0) }).collect();
    for m in layer_order(r, n.female) { let Some(t) = n.tints.iter().find(|t| t.index == m.index && t.value > 0.0) else { continue }; if old.tints.iter().any(|o| o.index == t.index && o.value > 0.0) { continue; } if let Some(k) = c.layer(&g.vfs, m) { blend(&mut out, size, &k, t); } }
    out
}
pub fn rgba(v: &[[f32; 3]]) -> Vec<u8> { v.iter().flat_map(|c| [c[0], c[1], c[2], 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect() }
/// Texture size worth baking at: the largest mask in use, between 512 and 2048.
pub fn tint_size(g: &Game, c: &Cache, n: &Npc, r: &Race) -> usize { r.layers(n.female).filter(|m| n.tints.iter().any(|t| t.index == m.index && t.value > 0.0)).filter_map(|m| c.layer(&g.vfs, m)).map(|m| m.w.max(m.h)).max().unwrap_or(512).next_power_of_two().clamp(512, 2048) }
pub fn sample(i: &Mask, u: f32, v: f32) -> f32 {
    let (x, y) = (u * i.w as f32 - 0.5, v * i.h as f32 - 0.5); let (x0, y0) = (x.floor(), y.floor()); let (fx, fy) = (x - x0, y - y0);
    let p = |x: f32, y: f32| i.v[(y.max(0.0) as usize).min(i.h - 1) * i.w + (x.max(0.0) as usize).min(i.w - 1)] as f32 / 255.0;
    (p(x0, y0) * (1.0 - fx) + p(x0 + 1.0, y0) * fx) * (1.0 - fy) + (p(x0, y0 + 1.0) * (1.0 - fx) + p(x0 + 1.0, y0 + 1.0) * fx) * fy
}

/// Every file needed to show an NPC's head, both the exported face and the rebuilt one.
pub fn files(g: &Game, c: &Cache, n: &Npc) -> Vec<String> {
    let db = &g.db; let (m, t) = facegen_paths(db, n.key); let mut v = vec![m.clone(), t];
    let add = |v: &mut Vec<String>, p: &str| { if !p.is_empty() { v.push(p.to_string()); if let Some(n) = c.nif(&g.vfs, p) { for s in &n.shapes { if let Some(m) = &s.mat { v.extend(m.tex.iter().filter(|t| !t.is_empty()).map(|t| rooted("textures", t))); } } } } };
    add(&mut v, &m);
    if let Some(r) = race(db, n.race) {
        for h in parts(db, n, &r) { add(&mut v, &h.model); v.extend(h.tris.iter().filter(|t| !t.is_empty()).cloned()); if let Some(t) = texset(db, h.texset) { v.extend(t.into_iter().filter(|t| !t.is_empty())); } }
        let s = &r.sex[n.female as usize]; v.extend(s.tints.iter().map(|t| t.file.clone()));
        for k in s.face_tex.iter().chain([&s.default_tex, &n.face_tex]) { if let Some(t) = texset(db, *k) { v.extend(t.into_iter().filter(|t| !t.is_empty())); } }
    }
    v
}
