//! One NPC's head. `load` gives the untouched original; `dress` works out the edited head from that original every time, so edits never pile up.
use crate::{chosen::{untouched, Base, Pick}, dds, esp::*, face::*, nif::{self, Shape}, rooted, save::Store, setup::Game};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Face, Hair, Skin, Plain }
#[derive(Clone)]
pub struct Piece { pub shape: Shape, pub part: Option<HeadPart>, pub kind: Kind, pub tex: [String; 5], pub tint: [f32; 3], pub new: bool, /// textures it keeps although it is new: (slot in the mesh, file)
    pub over: Vec<(usize, String)>, /// what it is replaced with: 2 eyes, 3 hair, 4 beard, 5 scars, 6 brows, 1 the face itself, 0 stays on
    pub slot: u32 }
/// Texture slots: 0 colour, 1 normal, 2 specular, 3 skin tint, 4 detail
#[derive(Clone)]
pub struct Head {
    pub npc: Npc, pub race: Race, pub race_morph: String, pub exported: bool, pub pieces: Vec<Piece>, pub skin: Option<(usize, Arc<Vec<u8>>)>,
    pub notes: Vec<Note>, pub morphable: bool, /// the head has its own thin and heavy shape, so its neck follows the body weight
    pub weighable: bool, pub match_rms: Option<f32>, pub mesh: Option<Arc<Vec<u8>>>, pub paint: Option<Arc<dds::Image>>, pub skin_ok: bool,
    /// (mod the face is from, plugin that hides it): only right in game once saved here
    pub fix: Option<(String, String)>,
    /// slot of every part on the untouched head
    pub slots: Vec<(Key, u32)>, /// face pieces that no swap may take away, and whether they came with the eyes
    pub keep: Vec<(Key, bool)>,
}
#[derive(Clone, Debug)]
pub struct Note { pub bad: bool, pub text: String }

pub(crate) fn piece(shape: Shape, part: Option<HeadPart>, new: bool) -> Piece {
    let m = shape.mat.clone().unwrap_or_default();
    let t = |i: usize| m.tex.get(i).filter(|t| !t.is_empty()).map(|t| rooted("textures", t)).unwrap_or_default();
    let kind = match m.kind { 4 => Kind::Face, 5 => Kind::Skin, 6 => Kind::Hair, _ => Kind::Plain };
    let msn = m.flags1 & 0x1000 != 0; let f = kind == Kind::Face;
    Piece { kind, tex: [t(0), t(1), if msn { t(7) } else { String::new() }, if f { t(6) } else { String::new() }, if f { t(3) } else { String::new() }], tint: m.tint.unwrap_or([1.0; 3]), shape, part, new, over: vec![], slot: 0 }
}
/// The part's own texture set replaces the mesh's textures: (slot in the mesh, file). Records and meshes number the slots differently.
pub fn part_textures(db: &Db, n: &Npc, p: &HeadPart) -> Vec<(usize, String)> {
    texset(db, if p.kind == 1 && n.face_tex.is_some() { n.face_tex } else { p.texset }).map(|t| t.into_iter().enumerate().filter(|t| !t.1.is_empty()).map(|(i, t)| ([0, 1, 5, 2, 3, 4, 6, 7][i], t)).collect()).unwrap_or_default()
}
fn built(g: &Game, c: &Cache, n: &Npc, r: &Race, h: &HeadPart, rm: &str, ms: &[(String, f32)]) -> Vec<Piece> {
    let tex = part_textures(&g.db, n, h);
    build_part(g, c, h, rm, ms, n.weight).unwrap_or_default().into_iter().map(|mut s| { s.name = h.edid.clone(); let mut q = piece(s, Some(h.clone()), true);
        for (i, t) in &tex { let j = match i { 0 => 0, 1 => 1, 7 if q.kind == Kind::Face => 2, 3 if q.kind == Kind::Face => 4, _ => continue }; q.tex[j] = t.clone(); }
        match q.kind { Kind::Hair => if let Some(t) = hair_tint_of(&g.db, n, r) { q.tint = t; }, Kind::Skin => if let Some(t) = skin_tint(n, r) { q.tint = t; }, _ => {} } q }).collect()
}
/// A head made from a look alone, as if no mod had a face file for them.
pub(crate) fn bare(g: &Game, c: &Cache, n: &Npc, r: &Race) -> Option<Head> {
    let (race_morph, ms) = morphs(&g.db, n, r); let list = parts(&g.db, n, r); let mut pieces = vec![]; for p in &list { pieces.extend(built(g, c, n, r, p, &race_morph, &ms)); }
    pieces.iter().any(|p: &Piece| p.part.as_ref().is_some_and(|q| q.kind == 1)).then(|| Head { npc: n.clone(), race: r.clone(), race_morph, exported: false, pieces, skin: None, notes: vec![], morphable: false, weighable: false, match_rms: None, mesh: None, paint: None, skin_ok: true, slots: vec![], keep: vec![], fix: None })
}
/// Another hair (eyes, beard, brows) in the face file than the one the data asks for: the game shows neither. `file`: lower case names of its pieces.
pub(crate) fn swapped(part: &dyn Fn(&str) -> Option<HeadPart>, list: &[HeadPart], file: &std::collections::BTreeSet<String>) -> bool {
    let want: Vec<(String, u32)> = list.iter().filter(|p| !p.model.is_empty() && p.model != "meshes\\").map(|p| (p.edid.to_ascii_lowercase(), if p.flags & 8 == 0 { p.kind } else { 0 })).collect();
    want.iter().any(|w| matches!(w.1, 2 | 3 | 4 | 6) && !file.contains(&w.0) && file.iter().any(|f| !want.iter().any(|x| x.0 == *f) && part(f).is_some_and(|q| q.kind == w.1 && q.flags & 8 == 0)))
}
/// Does the face file fit the data that wins? None: yes. Otherwise the record of the mod the file belongs to, if there is one.
fn misfit(g: &Game, st: &Store, k: Key, now: Loc, n: &nif::Nif, list: &[HeadPart]) -> Option<Option<Loc>> {
    let db = &g.db; let set = |l: &[HeadPart]| -> std::collections::BTreeSet<String> { l.iter().filter(|p| !p.model.is_empty() && p.model != "meshes\\").map(|p| p.edid.to_ascii_lowercase()).collect() };
    let file: std::collections::BTreeSet<String> = n.shapes.iter().filter(|s| !s.hidden).map(|s| s.name.to_ascii_lowercase()).collect(); let want = set(list); if file == want { return None; }
    let head = |l: &[HeadPart]| l.iter().find(|p| p.kind == 1).is_some_and(|p| file.contains(&p.edid.to_ascii_lowercase())); 
    let swapped = |l: &[HeadPart]| swapped(&|f| db_part(g, f), l, &file);
    let bad = !head(list) && file.iter().any(|s| db_part(g, s).is_some_and(|q| q.kind == 1)) || swapped(list); if st.pick(k).is_none() && st.outdated(k).is_some_and(|s| !s.on_new) { return None; }
    let me = db.plugin_index(&st.plugin); let mut best: Option<(usize, Loc)> = None;
    for l in db.recs.get(&k)?.1.iter().rev().filter(|l| Some(l.plugin) != me && l.plugin != now.plugin) { let x = npc_from(db, k, *l); let Some(r) = race(db, x.race) else { continue }; let p = parts(db, &x, &r); let s = set(&p); if s == file { return Some(Some(*l)); } if head(&p) && !swapped(&p) { let fit = s.intersection(&file).count(); if best.is_none_or(|b| fit > b.0) { best = Some((fit, *l)); } } }
    bad.then_some(best.map(|b| b.1))
}
/// People whose face comes from a mod folder while a later plugin puts other data on them. `look` gets every face that is read on the way.
pub fn misfits(g: &Game, c: &Cache, st: &Store, look: &(dyn Fn(Key, &Head) + Sync)) -> Vec<Key> {
    use rayon::prelude::*; if st.below.is_empty() { return vec![]; }
    g.db.all(b"NPC_").into_par_iter().filter(|k| g.db.recs[k].1.len() > 1 && st.in_mod(&facegen_paths(&g.db, *k).0)).filter(|k| base_npc(&g.db, st, *k).is_some_and(|n| !(n.template_flags & 1 != 0 && n.template.is_some())) && load(g, c, st, *k, false).is_some_and(|h| { look(*k, &h); h.fix.is_some() })).collect()
}
/// `deep` also reads what is only needed for editing (the exported skin).
pub fn load(g: &Game, c: &Cache, st: &Store, k: Key, deep: bool) -> Option<Head> { load_as(g, c, st, k, st.pick(k).as_ref(), deep) }
/// The same with another choice of face than the one in effect; None: as if nothing was ever chosen.
pub fn load_as(g: &Game, c: &Cache, st: &Store, k: Key, pick: Option<&Pick>, deep: bool) -> Option<Head> {
    let db = &g.db; let at = if pick.is_some() { base_loc_plain(db, st, k)? } else { base_loc_unpicked(db, st, k)? }; let npc = match pick { Some(p) => untouched(db, st, k, p)?, None => npc_from(db, k, at) }; let face = pick.filter(|p| p.is_face()); let race = race(db, npc.race)?;
    let (race_morph, ms) = morphs(db, &npc, &race); let list = parts(db, &npc, &race); let (mesh, tint) = facegen_paths(db, k);
    let raw = match pick { Some(p) => st.chosen_file(g, p, &mesh), None => st.original(g, k, &mesh) }; if raw.is_none() && pick.is_some_and(|p| matches!(p.base, Base::New(_))) { return None; } let raw = raw.or_else(|| g.vfs.read(&mesh)); let mut parsed = raw.as_ref().and_then(|d| nif::parse(d));
    // The face file of one mod under the data of another: the game leaves out the pieces the data does not name, often the whole head. Go by the mod whose data belongs to the file, or build the face the data asks for.
    let (npc, race, race_morph, ms, list, fix, odd) = match parsed.as_ref().filter(|_| face.is_none()).and_then(|n| misfit(g, st, k, at, n, &list)) { None => (npc, race, race_morph, ms, list, None, false), Some(None) => { parsed = None; (npc, race, race_morph, ms, list, None, true) }
        Some(Some(l)) => { let by = db.plugins[at.plugin as usize].name.clone(); let n = npc_from(db, k, l); let r = crate::face::race(db, n.race)?; let (a, b) = morphs(db, &n, &r); let p = parts(db, &n, &r); (n, r, a, b, p, Some((db.plugins[l.plugin as usize].name.clone(), by)), false) } };
    let mut h = Head { race_morph: race_morph.clone(), exported: parsed.is_some(), pieces: vec![], skin: None, notes: vec![], morphable: false, weighable: false, match_rms: None, npc, race, mesh: if odd { None } else { raw.map(Arc::new) }, paint: None, skin_ok: true, slots: vec![], keep: vec![], fix };
    let find = |name: &str, nv: usize| list.iter().find(|p| p.edid.eq_ignore_ascii_case(name)).cloned().or_else(|| { let k = db_part(g, name); k.or_else(|| list.iter().find(|p| p.kind == 1 && nv > 700 && c.nif(&g.vfs, &p.model).is_some_and(|n| n.shapes.iter().any(|s| s.pos.len() == nv))).cloned()) });
    match &parsed {
        Some(n) => {
            for s in n.shapes.iter().filter(|s| !s.hidden) { let p = find(&s.name, s.pos.len()); let mut q = piece(s.clone(), p, false);
                // The game takes a face's skin from the standard exported file. The name inside the mesh is often one that only its author has, so it is not used.
                if q.kind == Kind::Face { q.tex[3] = tint.clone(); } h.pieces.push(q); }
            let kept = match pick { Some(p) => st.chosen_file(g, p, &tint), None => st.original(g, k, &tint) }; let ours = kept.is_some(); let t = kept.or_else(|| if deep && face.is_none() { g.vfs.read(&tint) } else { None });
            if t.is_none() && (face.is_some() || g.vfs.source(&tint).is_none()) { h.notes.push(Note { bad: true, text: "The exported skin texture is missing. This face will look dark in game.".into() }); h.skin = Some((256, Arc::new(rgba(&compose(g, c, &h.npc, &h.race, 256))))); }
            if let Some(i) = t.and_then(|t| dds::parse(&t)?.decode()) { if ours { h.skin = Some((i.w, Arc::new(i.px.clone()))).filter(|_| i.w == i.h).or_else(|| face.map(|_| square(&i))); } if deep { // does the exported skin follow from the plugin data?
                let mine = compose(g, c, &h.npc, &h.race, 64); let mut e = 0.0; for (q, m) in mine.iter().enumerate() { let (x, y) = ((q % 64 * 2 + 1) * i.w / 128, (q / 64 * 2 + 1) * i.h / 128); let p = (y * i.w + x) * 4; for k in 0..3 { e += (m[k] * 255.0 - i.px[p + k] as f32).powi(2); } }
                h.skin_ok = (e / 64.0 / 64.0 / 3.0).sqrt() < 22.0;
                h.paint = Some(Arc::new(i)); } }
        }
        None => {
            h.notes.push(if odd { Note { bad: true, text: "Two of your mods change this person and don't match, so parts of the face can be missing in game. You see the face from the plugin data. Change something and save to fix it.".into() } } else { Note { bad: false, text: "No exported face was found, so this is built from the plugin data.".into() } });
            for p in &list { h.pieces.extend(built(g, c, &h.npc, &h.race, p, &race_morph, &ms).into_iter().map(|mut p| { p.new = true; p.tex[3].clear(); p })); }
            h.skin = Some((256, Arc::new(rgba(&compose(g, c, &h.npc, &h.race, 256)))));
        }
    }
    if let Some(r) = face.and_then(|p| p.look()).map(|l| l.race).filter(|r| *r != h.npc.race).and_then(|r| crate::face::race(db, r)) { let name = |r: &Race| if r.name.is_empty() { r.edid.clone() } else { r.name.clone() }; h.notes.push(Note { bad: false, text: format!("This face was made for another race ({}). In game they stay {}{}.", name(&r), name(&h.race), if face.is_some_and(|p| crate::copy::made(&p.from).is_some()) { "" } else { ", and the skin of the body can differ a little from the face" }) }); }
    if let Some(f) = h.pieces.iter().find(|p| p.part.as_ref().is_some_and(|q| q.kind == 1)) {
        let q = f.part.as_ref().unwrap(); let n = f.shape.pos.len(); h.morphable = c.tri(&g.vfs, &q.tris[2]).is_some_and(|t| t.verts.len() == n); h.weighable = c.tri(&g.vfs, &q.tris[1]).is_some_and(|t| t.morphs.get("skinnymorph").is_some_and(|m| m.len() == n));
        if deep && h.exported { if let Some(s) = build_part(g, c, q, &race_morph, &ms, h.npc.weight).and_then(|v| v.into_iter().find(|s| s.pos.len() == n)) { let e: f32 = s.pos.iter().zip(&f.shape.pos).map(|(a, b)| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>()).sum(); h.match_rms = Some((e / n as f32).sqrt()); } }
    }
    sort_out(g, c, &mut h, &list); (!h.pieces.is_empty()).then_some(h)
}
/// The window draws skins as squares.
fn square(i: &dds::Image) -> (usize, Arc<Vec<u8>>) { let n = i.w.max(i.h).max(1); (n, Arc::new((0..n * n).flat_map(|q| { let p = ((q / n * i.h / n) * i.w + q % n * i.w / n) * 4; [i.px[p], i.px[p + 1], i.px[p + 2], 255] }).collect())) }
/// A head before and after sculpting, as seen from the head bone: parts that are put on later move along with the skin under them.
pub(crate) struct Moved { from: Vec<[f32; 3]>, to: Vec<[f32; 3]>, n0: Vec<[f32; 3]>, n1: Vec<[f32; 3]> }
impl Moved {
    pub fn new(head: &Shape, from: &[[f32; 3]], to: &[[f32; 3]]) -> Moved {
        let see = |v: &[[f32; 3]]| -> Vec<[f32; 3]> { v.iter().map(|p| head.view.map_or(*p, |m| m.apply((*p).into()).into())).collect() }; let (from, to) = (see(from), see(to));
        let normals = |pos: &[[f32; 3]]| -> Vec<[f32; 3]> { let mut n = vec![glam::Vec3::ZERO; pos.len()]; let at = |i: u16| pos.get(i as usize).map(|p| glam::Vec3::from(*p)); for t in &head.tris { let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else { continue }; let x = (b - a).cross(c - a); for i in t { n[*i as usize] += x; } } n.into_iter().map(|v| v.normalize_or_zero().into()).collect() };
        Moved { n0: normals(&from), n1: normals(&to), from, to }
    }
    /// How far the skin moved on the whole.
    fn far(&self) -> f32 { let e: f32 = self.from.iter().zip(&self.to).map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>()).sum(); (e / self.from.len().max(1) as f32).sqrt() }
    /// Move a part along. `on`: it lies on the skin, and stays above it where the new head is rounder.
    pub fn carry(&self, s: &mut Shape, on: bool) {
        use rayon::prelude::*; let view = s.view; s.pos.par_iter_mut().for_each(|v| { let was: [f32; 3] = view.map_or(*v, |m| m.apply((*v).into()).into()); let mut near = [(f32::MAX, 0usize); 4];
            for (m, b) in self.from.iter().enumerate() { let d = (0..3).map(|k| (was[k] - b[k]).powi(2)).sum::<f32>(); if d < near[3].0 { near[3] = (d, m); near.sort_by(|x, y| x.0.total_cmp(&y.0)); } }
            let mean = |f: &dyn Fn(usize) -> [f32; 3]| { let (mut s, mut w) = ([0.0; 3], 0.0); for (d, m) in near.iter().filter(|x| x.0 < f32::MAX) { let q = 1.0 / (d + 1e-4); w += q; let x = f(*m); for k in 0..3 { s[k] += x[k] * q; } } s.map(|x| if w > 0.0 { x / w } else { 0.0 }) };
            let mut by = mean(&|m| [0, 1, 2].map(|k| self.to[m][k] - self.from[m][k]));
            if on && near[3].0 < 1.0 { let above = |v: [f32; 3], at: &[[f32; 3]], n: &[[f32; 3]]| mean(&|m| [(0..3).map(|k| (v[k] - at[m][k]) * n[m][k]).sum(), 0.0, 0.0])[0]; let more = above(was, &self.from, &self.n0).max(0.05) - above([0, 1, 2].map(|k| was[k] + by[k]), &self.to, &self.n1); let dir = mean(&|m| self.n1[m]); if more > 0.0 && more < 1.0 { for k in 0..3 { by[k] += dir[k] * more; } } }
            let d = glam::Vec3::from(by); let d = view.map_or(d, |m| m.r.transpose() * d / m.s); for k in 0..3 { v[k] += d[k]; } });
    }
    /// Put eyes, or something that belongs to them, on the very points of another pair. Lashes are part of the same mesh and differ per face, so only the points themselves tell where the ball goes.
    /// The same mesh has its points in the same order. In another one they are told by their place on the texture and their side of the face, and the few that have no twin go along with their neighbour. False, and nothing moved, when most have none.
    pub fn twins(s: &mut Shape, like: &Shape) -> bool {
        let see = |s: &Shape| -> Vec<glam::Vec3> { s.pos.iter().map(|p| s.view.map_or((*p).into(), |m| m.apply((*p).into()))).collect() }; let (a, b) = (see(s), see(like)); let (n, m) = (a.len(), b.len());
        if n == 0 || m == 0 || m > n * 4 || s.uv.len() != n || like.uv.len() != m { return false; }
        let off = |u: &[f32; 2], w: &[f32; 2]| (u[0] - w[0]).abs().max((u[1] - w[1]).abs()); let enough = |x: usize| x * 5 >= n * 4;
        let same = n == m && { let d: Vec<f32> = s.uv.iter().zip(&like.uv).map(|(u, w)| off(u, w)).collect(); d.iter().all(|d| *d < 0.1) && enough(d.iter().filter(|d| **d < 0.02).count()) };
        let mut by: Vec<Option<glam::Vec3>> = if same { a.iter().zip(&b).map(|(p, q)| Some(*q - *p)).collect() } else { a.iter().zip(&s.uv).map(|(p, u)| { let near = || b.iter().zip(&like.uv).filter(|(q, _)| (q.x < 0.0) == (p.x < 0.0)).map(|(q, w)| (*q - *p, off(u, w))); let best = near().map(|x| x.1).fold(0.004, f32::min); near().filter(|x| x.1 <= best + 1e-3).map(|x| x.0).min_by(|x, y| x.length().total_cmp(&y.length())) }).collect() };
        let far: Vec<f32> = by.iter().flatten().map(|d| d.length()).collect(); if !enough(far.len()) || far.iter().any(|d| !(*d < 3.0)) || far.iter().sum::<f32>() / far.len() as f32 > 1.5 { return false; }
        let known: Vec<(glam::Vec3, glam::Vec3)> = a.iter().zip(&by).filter_map(|(p, d)| Some((*p, (*d)?))).collect(); for (p, d) in a.iter().zip(&mut by) { if d.is_none() { *d = known.iter().min_by(|x, y| (x.0 - *p).length_squared().total_cmp(&(y.0 - *p).length_squared())).map(|x| x.1); } }
        for (v, d) in s.pos.iter_mut().zip(by) { let d = d.unwrap_or_default(); let d = s.view.map_or(d, |m| m.r.transpose() * d / m.s); for k in 0..3 { v[k] += d[k]; } } true
    }
    /// Put eyes where another pair sits, each in its own socket. False when the other thing is not a pair of eyes in about the same place.
    pub fn eyes(s: &mut Shape, like: &Shape) -> bool {
        if Moved::twins(s, like) { return true; }
        let see = |s: &Shape| -> Vec<[f32; 3]> { s.pos.iter().map(|p| s.view.map_or(*p, |m| m.apply((*p).into()).into())).collect() }; let (a, b) = (see(s), see(like));
        let room = |v: &[[f32; 3]], left: bool| v.iter().filter(|p| (p[0] < 0.0) == left).fold(([f32::MAX; 3], [f32::MIN; 3]), |(l, h), p| ([0, 1, 2].map(|k| l[k].min(p[k])), [0, 1, 2].map(|k| h[k].max(p[k]))));
        let mut how = [([0.0; 3], [0.0; 3], [1.0; 3]); 2]; for (i, h) in how.iter_mut().enumerate() { let ((l0, h0), (l1, h1)) = (room(&a, i == 0), room(&b, i == 0)); for k in 0..3 { let (c0, c1, w0, w1) = ((l0[k] + h0[k]) / 2.0, (l1[k] + h1[k]) / 2.0, h0[k] - l0[k], h1[k] - l1[k]); if !((c0 - c1).abs() < 1.5 && w0 > 0.1 && w1 > w0 * 0.6 && w1 < w0 * 1.6) { return false; } h.0[k] = c0; h.1[k] = c1; h.2[k] = w1 / w0; } }
        for (v, p) in s.pos.iter_mut().zip(&a) { let h = &how[(p[0] >= 0.0) as usize]; let d = glam::Vec3::from([0, 1, 2].map(|k| h.1[k] + (p[k] - h.0[k]) * h.2[k] - p[k])); let d = s.view.map_or(d, |m| m.r.transpose() * d / m.s); for k in 0..3 { v[k] += d[k]; } } true
    }
}
/// Lowest and highest corner as seen from the head bone.
fn bounds(s: &Shape) -> ([f32; 3], [f32; 3]) { s.pos.iter().map(|p| s.view.map(|m| m.apply((*p).into()).into()).unwrap_or(*p)).fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, z), p: [f32; 3]| ([0, 1, 2].map(|k| a[k].min(p[k])), [0, 1, 2].map(|k| z[k].max(p[k])))) }
/// Decide what every piece of the untouched head belongs to. Records alone do not say: replacers list hairlines and scalps as loose "misc" parts, and draw lashes with the hair shader.
/// First the records (type, and whose extra part it is), then what the piece looks like and where it sits. In doubt a piece stays on.
fn sort_out(g: &Game, c: &Cache, h: &mut Head, list: &[HeadPart]) {
    let mut all = list.to_vec(); for p in h.pieces.iter().filter_map(|p| p.part.as_ref()) { if !all.iter().any(|q| q.key == p.key) { all.push(p.clone()); } }
    // what each part looks like: the exported piece, or its own mesh when it is not on the face
    let seen: Vec<Option<Piece>> = all.iter().map(|q| h.pieces.iter().find(|p| p.part.as_ref().is_some_and(|x| x.key == q.key)).cloned().or_else(|| { let s = c.nif(&g.vfs, &q.model)?.shapes.first()?.clone(); let mut p = piece(s, Some(q.clone()), true); for (i, t) in part_textures(&g.db, &h.npc, q) { if i == 0 { p.tex[0] = t; } } Some(p) })).collect();
    let main = |q: &HeadPart| (2..=6).contains(&q.kind) && q.flags & 8 == 0;
    let (lo, hi) = all.iter().zip(&seen).filter(|(q, _)| q.kind == 2 && main(q)).find_map(|(_, p)| p.as_ref().map(|p| bounds(&p.shape))).unwrap_or(([-4.3, 7.3, 2.1], [4.3, 9.1, 3.7]));
    let named = |p: &Piece| { let n = p.part.as_ref().map(|q| q.edid.as_str()).unwrap_or(&p.shape.name).to_ascii_lowercase(); n.contains("lash") };
    let by_eyes = |p: &Piece| named(p) || matches!(p.kind, Kind::Hair | Kind::Skin) && { let (a, z) = bounds(&p.shape); a[2] > lo[2] - 2.0 && z[2] < hi[2] + 1.0 && a[1] > lo[1] - 3.0 };
    let colour: Vec<(u32, &str)> = all.iter().zip(&seen).filter(|(q, _)| main(q)).filter_map(|(q, p)| p.as_ref().map(|p| (q.kind, p.tex[0].as_str()))).filter(|t| !t.1.is_empty()).collect();
    let loose = |p: &Piece| -> u32 {
        if by_eyes(p) { return 0; } if let Some(t) = colour.iter().find(|t| [3, 4, 6].contains(&t.0) && t.1.eq_ignore_ascii_case(&p.tex[0])) { return t.0; }
        if p.part.is_none() && p.shape.bones.iter().any(|b| crate::nifw::custom(b)) { return 3; } if p.kind != Kind::Hair { return 0; } let (a, z) = bounds(&p.shape);
        if z[2] < lo[2] && z[1] > lo[1] - 2.0 { return 4; } if z[2] > hi[2] + 4.0 || a[1] < lo[1] - 7.0 { 3 } else { 0 }
    };
    // parents by name too: several mods use the same name for a part, and a mesh only knows names
    let under = |q: &HeadPart, p: &HeadPart| q.extra.iter().any(|e| *e == p.key || g.db.edid(*e).eq_ignore_ascii_case(&p.edid)) && q.key != p.key;
    let slot = |i: usize| -> (u32, bool) {
        let (q, p) = (&all[i], &seen[i]); if q.kind == 1 || main(q) { return (q.kind, false); } let plain = p.as_ref().is_none_or(|p| p.kind == Kind::Plain && !named(p));
        if [3, 4, 5, 6].contains(&q.kind) { return (q.kind, false); } if q.kind == 2 { return if plain { (2, false) } else { (0, true) }; }
        let mut up: Vec<&HeadPart> = all.iter().filter(|x| under(x, q)).collect(); let mut n = 0; while n < up.len() && n < 64 { let m: Vec<&HeadPart> = all.iter().filter(|x| under(x, up[n]) && !up.iter().any(|y| y.key == x.key)).collect(); up.extend(m); n += 1; }
        let of = |k: u32| up.iter().any(|x| x.kind == k); let p = p.as_ref();
        if of(3) { return (if p.is_some_and(|p| by_eyes(p) && !colour.iter().any(|t| t.0 == 3 && t.1.eq_ignore_ascii_case(&p.tex[0]))) { 0 } else { 3 }, false); }
        if let Some(k) = [4, 6, 5].into_iter().find(|k| of(*k)) { return (k, false); } if of(2) { return if plain { (2, false) } else { (0, true) }; } (p.map(&loose).unwrap_or(0), false)
    };
    let done: Vec<(Key, u32, bool)> = (0..all.len()).map(|i| { let s = slot(i); (all[i].key, s.0, s.1) }).collect();
    let set: Vec<u32> = h.pieces.iter().map(|p| match &p.part { Some(q) => done.iter().find(|d| d.0 == q.key).map(|d| d.1).unwrap_or(0), None => loose(p) }).collect(); drop(seen);
    for (p, s) in h.pieces.iter_mut().zip(set) { p.slot = s; } h.keep = done.iter().take(list.len()).filter(|d| d.1 == 0).map(|d| (d.0, d.2)).collect(); h.slots = done.into_iter().map(|d| (d.0, d.1)).collect();
}

fn db_part(g: &Game, name: &str) -> Option<HeadPart> { g.parts_by_name.get(&name.to_ascii_lowercase()).and_then(|k| head_part(&g.db, *k)) }
/// The NPC as it is without our own plugin.
pub fn base_npc(db: &Db, st: &Store, k: Key) -> Option<Npc> { if let Some(p) = st.pick(k) { return untouched(db, st, k, &p); } base_loc(db, st, k).map(|l| npc_from(db, k, l)) }
/// The record that Save carries over. With a chosen face it is the load order's, and only the look comes from elsewhere.
pub fn base_loc(db: &Db, st: &Store, k: Key) -> Option<Loc> { if st.pick(k).is_some() { return base_loc_plain(db, st, k); } base_loc_unpicked(db, st, k) }
/// The same for a face that another mod replaced after the edit: only the look belongs to the older face, everything else comes from the record that wins now.
pub fn carried(db: &Db, st: &Store, k: Key) -> Option<Loc> { let l = base_loc(db, st, k)?; let Some(w) = base_loc_plain(db, st, k) else { return Some(l) }; let (a, b) = (npc_from(db, k, l), npc_from(db, k, w)); Some(if a.race == b.race && a.female == b.female { w } else { l }) }
fn base_loc_unpicked(db: &Db, st: &Store, k: Key) -> Option<Loc> { if let Some(s) = st.outdated(k).filter(|s| !s.on_new) { return db.recs.contains_key(&k).then_some(s.loc); } base_loc_plain(db, st, k) }
pub fn base_loc_plain(db: &Db, st: &Store, k: Key) -> Option<Loc> { let r = db.recs.get(&k)?; if &r.0 != b"NPC_" { return None; } let me = db.plugin_index(&st.plugin); r.1.iter().rev().find(|l| Some(l.plugin) != me).copied() }

/// Part types a person can swap: 2 eyes, 3 hair, 4 beard, 5 scars, 6 brows. What is on the untouched head is sorted by `sort_out`, anything else by its own type.
pub fn slot_of(db: &Db, o: &Head, k: Key) -> u32 { o.slots.iter().find(|s| s.0 == k).map(|s| s.1).or_else(|| head_part(db, k).map(|p| p.kind)).unwrap_or(0) }
/// Everything of one slot that the person's record lists.
pub fn worn_in(db: &Db, o: &Head, n: &Npc, kind: u32) -> Vec<Key> { n.parts.iter().copied().filter(|k| slot_of(db, o, *k) == kind).collect() }
/// The part that gives a slot its name: the real hair rather than a loose hairline.
pub fn own(db: &Db, o: &Head, n: &Npc, kind: u32) -> Option<Key> { let v = worn_in(db, o, n, kind); let f = |x: bool| v.iter().copied().find(|k| head_part(db, *k).is_some_and(|p| p.kind == kind && (x || p.flags & 8 == 0))); f(false).or_else(|| f(true)).or(v.first().copied()) }
pub fn set_own(g: &Game, c: &Cache, o: &Head, n: &mut Npc, kind: u32, k: Option<Key>) { if k.is_some() && k == own(&g.db, o, &o.npc, kind) { return reset(g, c, o, n, kind); } put(g, c, o, n, kind, k.into_iter().collect()) }
/// Back to what the untouched head wears there, loose pieces included.
pub fn reset(g: &Game, c: &Cache, o: &Head, n: &mut Npc, kind: u32) { put(g, c, o, n, kind, worn_in(&g.db, o, &o.npc, kind)) }
fn put(g: &Game, c: &Cache, o: &Head, n: &mut Npc, kind: u32, with: Vec<Key>) {
    let db = &g.db; let at = n.parts.iter().position(|k| slot_of(db, o, *k) == kind).unwrap_or(n.parts.len()); n.parts.retain(|k| slot_of(db, o, *k) != kind && !(*k == NONE && kind == 3)); let at = at.min(n.parts.len()); n.parts.splice(at..at, with);
    // Lashes and the like can hang on the hair or eyes that just left: list them on their own then. Those that came with the eyes go when the new eyes bring the same.
    let eyes = own(db, o, n, 2); let brought: Vec<Kind> = if eyes == own(db, o, &o.npc, 2) { vec![] } else { eyes.and_then(|k| head_part(db, k)).map(|e| e.extra.iter().filter(|e| !o.slots.iter().any(|s| s.0 == **e)).filter_map(|e| head_part(db, *e)).filter_map(|p| Some(piece(c.nif(&g.vfs, &p.model)?.shapes.first()?.clone(), None, true).kind)).collect()).unwrap_or_default() };
    for (k, eye) in &o.keep { let same = *eye && !brought.is_empty() && head_kind(o, *k).is_some_and(|x| brought.contains(&x)); if same { n.parts.retain(|x| x != k); continue; } if !parts(db, n, &o.race).iter().any(|p| p.key == *k) { n.parts.push(*k); } }
    // a piece listed only to keep it is not needed once its old owner is back
    let keep: Vec<Key> = o.keep.iter().map(|k| k.0).filter(|k| !o.npc.parts.contains(k)).collect(); for k in keep { if let Some(i) = n.parts.iter().position(|x| *x == k) { n.parts.remove(i); if !parts(db, n, &o.race).iter().any(|p| p.key == k) { n.parts.insert(i, k); } } }
    let sorted = |v: &[Key]| { let mut v = v.to_vec(); v.sort(); v }; if sorted(&n.parts) == sorted(&o.npc.parts) { n.parts = o.npc.parts.clone(); }
}
fn head_kind(o: &Head, k: Key) -> Option<Kind> { o.pieces.iter().find(|p| p.part.as_ref().is_some_and(|q| q.key == k)).map(|p| p.kind) }
/// The colour of the hair they wear now, for new hair, brows and beards. The exported face counts before the record: that is what the game shows, and replacers often leave the record empty or different.
pub fn hair_now(db: &Db, o: &Head, slot: u32) -> Option<[f32; 3]> { let rec = hair_tint_of(db, &o.npc, &o.race); [slot, 3, 4, 6].iter().find_map(|s| o.pieces.iter().find(|p| p.kind == Kind::Hair && p.slot == *s && (rec.is_none() || p.tint.iter().any(|v| *v < 0.97))).map(|p| p.tint)).or(rec) }

/// Parts the look asks for that have a mesh but could not be shown.
pub fn missing(g: &Game, o: &Head, h: &Head) -> Vec<String> { let was = parts(&g.db, &o.npc, &o.race); parts(&g.db, &h.npc, &o.race).into_iter().filter(|p| !was.iter().any(|q| q.key == p.key) && !p.model.is_empty() && p.model != "meshes\\" && !h.pieces.iter().any(|x| x.part.as_ref().is_some_and(|q| q.key == p.key))).map(|p| p.edid).collect() }
/// `prev` = the head on screen, whose skin is reused while only the shape changes.
pub fn dress(g: &Game, c: &Cache, o: &Head, now: &Npc, prev: Option<&Head>) -> Head {
    let db = &g.db; let mut h = o.clone(); let (_, ms) = morphs(db, now, &o.race);
    if now.parts != o.npc.parts || now.hair_color != o.npc.hair_color {
        let (mut was, is) = (parts(db, &o.npc, &o.race), parts(db, now, &o.race));
        // asked for by the record but not on the face: picking it now has to bring it
        if o.exported { let touched: Vec<u32> = (2..=6).filter(|k| worn_in(db, o, &o.npc, *k) != worn_in(db, o, now, *k)).collect(); was.retain(|p| !touched.contains(&slot_of(db, o, p.key)) || o.pieces.iter().any(|x| x.part.as_ref().is_some_and(|q| q.key == p.key))); }
        // Whole slots change. Some faces wear other hair than their record says: what is really on in a changed slot goes too, with everything that belongs to it.
        let has = |v: &[HeadPart], k: Key| v.iter().any(|p| p.key == k); let kinds: Vec<u32> = was.iter().filter(|p| !has(&is, p.key)).chain(is.iter().filter(|p| !has(&was, p.key))).map(|p| slot_of(db, o, p.key)).filter(|k| *k > 1).collect();
        h.pieces.retain(|p| match &p.part { Some(q) if has(&was, q.key) => has(&is, q.key), Some(q) if has(&is, q.key) => false, _ => !kinds.contains(&p.slot) });
        for p in is.iter().filter(|p| !has(&was, p.key)) { let s = if p.kind > 1 { p.kind } else { is.iter().find(|q| q.extra.contains(&p.key) && q.kind > 1).map(|q| q.kind).unwrap_or(3) }; let t = hair_now(db, o, s);
            h.pieces.extend(built(g, c, now, &o.race, p, &o.race_morph, &ms).into_iter().map(|mut q| { q.slot = s; if let (Kind::Hair, Some(t)) = (q.kind, t) { q.tint = t; } q })); }
        if now.hair_color != o.npc.hair_color { if let Some(t) = hair_tint(db, now) { for p in &mut h.pieces { if p.kind == Kind::Hair { p.tint = t; } } } }
    }
    if skin_tint(now, &o.race) != skin_tint(&o.npc, &o.race) { if let Some(t) = skin_tint(now, &o.race) { for p in &mut h.pieces { if p.kind == Kind::Skin { p.tint = t; } } } }
    // shape: only the difference from the original, so sculpting that exists only in the exported mesh survives
    let (_, old) = morphs(db, &o.npc, &o.race); let mut d = ms.clone(); for (n, w) in old { match d.iter_mut().find(|x| x.0 == n) { Some(x) => x.1 -= w, None => d.push((n, -w)) } } d.retain(|x| x.1.abs() > 1e-5);
    let dw = (o.npc.weight - now.weight) / 100.0;
    if dw != 0.0 || !d.is_empty() { for p in h.pieces.iter_mut().filter(|p| !p.new || !o.exported) { let Some(q) = &p.part else { continue }; if p.new && !o.pieces.iter().any(|x| x.part.as_ref().is_some_and(|x| x.key == q.key)) { continue; }
        if dw != 0.0 { if let Some(t) = c.tri(&g.vfs, &q.tris[1]) { apply(&mut p.shape.pos, &t, "skinnymorph", dw); } }
        if let Some(t) = c.tri(&g.vfs, &q.tris[2]) { for (m, w) in &d { apply(&mut p.shape.pos, &t, m, *w); } } } }
    // a new part is made for the plain head: let it follow the sculpting, or a head finer than the game's own
    let fresh = |p: &Piece| p.new && [2, 4, 5, 6].contains(&p.slot) && !o.pieces.iter().any(|x| x.part.as_ref().zip(p.part.as_ref()).is_some_and(|(a, b)| a.key == b.key));
    if o.exported && h.pieces.iter().any(fresh) { if let Some(q) = h.pieces.iter().find(|p| p.part.as_ref().is_some_and(|q| q.kind == 1)) {
        if let Some(b) = build_part(g, c, q.part.as_ref().unwrap(), &o.race_morph, &ms, now.weight).and_then(|v| v.into_iter().find(|s| s.pos.len() == q.shape.pos.len())) { let skin = Moved::new(&q.shape, &b.pos, &q.shape.pos); let far = skin.far(); if far > 0.02 || b.pos.len() > 1500 {
            let eyes = o.pieces.iter().find(|p| p.slot == 2 && p.part.as_ref().is_some_and(|q| q.kind == 2)).map(|p| { let mut s = p.shape.clone(); let t = |i: usize| c.tri(&g.vfs, &p.part.as_ref().unwrap().tris[i]); if let Some(t) = t(1) { apply(&mut s.pos, &t, "skinnymorph", dw); } if let Some(t) = t(2) { for (m, w) in &d { apply(&mut s.pos, &t, m, *w); } } s });
            for p in h.pieces.iter_mut().filter(|p| fresh(p)) { if p.slot == 2 { if far <= 0.02 || eyes.as_ref().is_some_and(|e| if p.part.as_ref().is_some_and(|q| q.kind == 2) { Moved::eyes(&mut p.shape, e) } else { Moved::twins(&mut p.shape, e) }) { continue; } } skin.carry(&mut p.shape, p.slot != 2); } } } } }
    if let Some(p) = prev.filter(|p| p.npc.tints == now.tints) { h.skin = p.skin.clone(); } else if now.tints != o.npc.tints { h.skin = Some((512, Arc::new(rgba(&paint(g, c, o, now, 512))))); }
    h.npc = now.clone(); h
}
/// A race always wears its own small pieces, such as the mouth of an orc, whatever the record says. `h`, made for its own race, gets those of the race of `now` in place of its race's, and its look becomes one for that race. False: they wear the same.
pub fn settle(g: &Game, c: &Cache, now: &Npc, h: &mut Head) -> bool {
    let db = &g.db; if now.race == h.npc.race { return false; } let Some(r) = race(db, now.race) else { return false }; let own = |r: &Race| -> Vec<HeadPart> { r.sex[now.female as usize].parts.iter().filter_map(|x| head_part(db, x.1)).filter(|p| p.kind == 0 && !p.model.is_empty() && p.model != "meshes\\").collect() };
    let (theirs, mine) = (own(&h.race), own(&r)); let on = |h: &Head, k: Key| h.pieces.iter().any(|p| p.part.as_ref().is_some_and(|q| q.key == k)); let mut add: Vec<HeadPart> = mine.iter().filter(|p| !on(h, p.key)).cloned().collect();
    // brows and the like that only the race of `now` has by itself: a part that shows nothing keeps them off, and without one they are really there
    let have: Vec<u32> = parts(db, &h.npc, &h.race).iter().map(|p| p.kind).collect(); let mut none = vec![]; for p in r.sex[now.female as usize].parts.iter().filter_map(|x| head_part(db, x.1)).filter(|p| p.kind > 1 && !have.contains(&p.kind) && !p.model.is_empty() && p.model != "meshes\\") { match empty(db, p.kind, now.race, now.female) { Some(k) => none.push(k), None => add.push(p) } } let off: Vec<Key> = theirs.iter().map(|p| p.key).filter(|k| !mine.iter().any(|p| p.key == *k) && !h.npc.parts.contains(k)).collect(); if add.is_empty() && off.is_empty() && none.is_empty() { return false; }
    let (_, ms) = morphs(db, &h.npc, &h.race); let gone: Vec<Shape> = h.pieces.iter().filter(|p| p.part.as_ref().is_some_and(|q| off.contains(&q.key))).map(|p| p.shape.clone()).collect(); h.pieces.retain(|p| p.part.as_ref().is_none_or(|q| !off.contains(&q.key)));
    let skin = h.pieces.iter().find(|p| p.part.as_ref().is_some_and(|q| q.kind == 1)).and_then(|q| { let b = build_part(g, c, q.part.as_ref().unwrap(), &h.race_morph, &ms, h.npc.weight)?.into_iter().find(|s| s.pos.len() == q.shape.pos.len())?; Some(Moved::new(&q.shape, &b.pos, &q.shape.pos)) });
    for p in &add { for mut q in built(g, c, &h.npc, &h.race, p, &h.race_morph, &ms) { /* the mouth of another race is as large as their jaw: it gets the size and place of the one that was there */ if let Some(o) = gone.first().filter(|_| p.kind == 0) { fit(&mut q.shape, o); } else if let Some(m) = &skin { m.carry(&mut q.shape, true); } q.slot = p.kind; h.pieces.push(q); } }
    let mut n = crate::chosen::graft(db, now, &h.npc); n.parts.retain(|k| !off.contains(k)); n.parts.extend(none); h.npc = n; true
}
/// Move and scale a piece into the box around another. A much wider one has tusks at its sides: it goes further in, so that they stay behind the lips.
fn fit(s: &mut Shape, to: &Shape) {
    let see = |s: &Shape, p: [f32; 3]| s.view.map(|m| m.apply(p.into()).to_array()).unwrap_or(p); let span = |s: &Shape| { let mut b = [[f32::MAX; 3], [f32::MIN; 3]]; for p in &s.pos { let q = see(s, *p); for k in 0..3 { b[0][k] = b[0][k].min(q[k]); b[1][k] = b[1][k].max(q[k]); } } b }; if s.pos.is_empty() || to.pos.is_empty() { return; }
    let (a, mut b) = (span(s), span(to)); if a[1][0] - a[0][0] > (b[1][0] - b[0][0]) * 1.15 { let (m, w) = ((b[0][0] + b[1][0]) / 2.0, (b[1][0] - b[0][0]) * 0.35); b[0][0] = m - w; b[1][0] = m + w; let d = (b[1][1] - b[0][1]) * 0.2; b[0][1] -= d; b[1][1] -= d; } let back = s.view.map(|m| m.inverse()); for i in 0..s.pos.len() { let q = see(s, s.pos[i]); let r = [0, 1, 2].map(|k| b[0][k] + (q[k] - a[0][k]) * (b[1][k] - b[0][k]) / (a[1][k] - a[0][k]).max(1e-4)); s.pos[i] = back.as_ref().map(|m| m.apply(r.into()).to_array()).unwrap_or(r); }
}
/// The game's own part of this kind that shows nothing, if this race has one.
fn empty(db: &Db, kind: u32, r: Key, female: bool) -> Option<Key> { db.all(b"HDPT").into_iter().take_while(|k| k.plugin == 0).filter_map(|k| head_part(db, k)).find(|p| p.kind == kind && p.flags & 8 == 0 && p.flags & if female { 4 } else { 2 } != 0 && p.extra.is_empty() && (p.model.is_empty() || p.model == "meshes\\") && allowed(db, p, r)).map(|p| p.key) }
/// Saved only so that a later plugin does not hide the face: the look is exactly what one of their mods gives them, nothing was edited.
/// With `waiting` the look is not saved yet; one that the last plugin gives anyway is then a reset, not a fix.
pub fn only_fixed(db: &Db, st: &Store, k: Key, n: &Npc, waiting: bool) -> bool {
    if st.is_chosen(k) || st.pick_saved(k).is_some() { return false; } let me = db.plugin_index(&st.plugin); let Some(r) = db.recs.get(&k) else { return false };
    let mut v = r.1.iter().rev().filter(|l| Some(l.plugin) != me).map(|l| { let mut x = npc_from(db, k, *l); crate::save::tidy(&mut x); crate::save::same_look(&x, n) });
    if v.next().unwrap_or(false) { return !waiting; } v.any(|x| x)
}
/// After an edit the head carries a quick 512 skin. For the big preview: that change on top of the exported skin at its own size, so freckles stay as sharp as they will be saved.
pub fn sharpen(g: &Game, c: &Cache, o: &Head, h: &mut Head) {
    use rayon::prelude::*; let Some(i) = o.paint.as_ref().filter(|i| i.w == i.h && i.w > 512 && i.w <= 2048 && i.w % 512 == 0) else { return }; if h.npc.tints == o.npc.tints || h.skin.as_ref().is_none_or(|s| s.0 != 512) { return; }
    if !o.skin_ok { h.skin = Some((i.w, Arc::new(rgba(&paint(g, c, o, &h.npc, i.w))))); return; }
    const S: usize = 512; let (a, b) = (compose(g, c, &h.npc, &o.race, S), compose(g, c, &o.npc, &o.race, S)); let d: Vec<[f32; 3]> = a.iter().zip(&b).map(|(a, b)| [0, 1, 2].map(|k| (a[k] - b[k]) * 255.0)).collect();
    let (n, r) = (i.w, S as f32 / i.w as f32); let mut px = i.px.clone();
    px.par_chunks_mut(n * 4).enumerate().for_each(|(y, row)| { let v = ((y as f32 + 0.5) * r - 0.5).max(0.0); let y0 = v as usize; let (y1, fy) = ((y0 + 1).min(S - 1), v - y0 as f32);
        for (x, p) in row.chunks_exact_mut(4).enumerate() { let u = ((x as f32 + 0.5) * r - 0.5).max(0.0); let x0 = u as usize; let (x1, fx) = ((x0 + 1).min(S - 1), u - x0 as f32); let (q00, q10, q01, q11) = (&d[y0 * S + x0], &d[y0 * S + x1], &d[y1 * S + x0], &d[y1 * S + x1]);
            for k in 0..3 { let e = (q00[k] * (1.0 - fx) + q10[k] * fx) * (1.0 - fy) + (q01[k] * (1.0 - fx) + q11[k] * fx) * fy; p[k] = (p[k] as f32 + e + 0.5).clamp(0.0, 255.0) as u8; } p[3] = 255; } });
    h.skin = Some((n, Arc::new(px)));
}
/// The skin after an edit. The exported skin is kept and only the difference between the old and new layers is applied,
/// so faces look exactly as before apart from what was changed. Hand-painted skins only take new layers on top.
pub fn paint(g: &Game, c: &Cache, o: &Head, now: &Npc, size: usize) -> Vec<[f32; 3]> {
    let Some(i) = &o.paint else { return compose(g, c, now, &o.race, size) }; if !o.skin_ok { return overlay(g, c, i, &o.npc, now, &o.race, size); }
    let (mut new, old) = (compose(g, c, now, &o.race, size), compose(g, c, &o.npc, &o.race, size)); let at = |x: usize, y: usize, k: usize| i.px[(y.min(i.h - 1) * i.w + x.min(i.w - 1)) * 4 + k] as f32 / 255.0;
    for (q, (n, b)) in new.iter_mut().zip(&old).enumerate() { let (u, v) = (((q % size) as f32 + 0.5) * i.w as f32 / size as f32 - 0.5, ((q / size) as f32 + 0.5) * i.h as f32 / size as f32 - 0.5); let (x, y) = (u.max(0.0) as usize, v.max(0.0) as usize); let (fx, fy) = ((u - x as f32).clamp(0.0, 1.0), (v - y as f32).clamp(0.0, 1.0));
        for k in 0..3 { let e = (at(x, y, k) * (1.0 - fx) + at(x + 1, y, k) * fx) * (1.0 - fy) + (at(x, y + 1, k) * (1.0 - fx) + at(x + 1, y + 1, k) * fx) * fy; n[k] = (n[k] + e - b[k]).clamp(0.0, 1.0); } }
    new
}

#[cfg(test)]
mod tests {
    use super::*; use crate::nif::Xf;
    fn shape(pos: Vec<[f32; 3]>, tris: Vec<[u16; 3]>) -> Shape { let mut n = crate::nif::Shape::bare(); n.pos = pos; n.tris = tris; n }
    /// A flat skin facing the viewer, 9 by 9 points.
    fn skin(z: impl Fn(f32, f32) -> f32) -> Shape { let p = |i: usize| (i % 9) as f32 * 0.5 - 2.0; let pos = (0..81).map(|i| [p(i), p(i / 9), z(p(i), p(i / 9))]).collect(); let tris = (0..64).flat_map(|i| { let a = (i / 8 * 9 + i % 8) as u16; [[a, a + 1, a + 9], [a + 1, a + 10, a + 9]] }).collect(); shape(pos, tris) }
    #[test] fn parts_follow_the_skin() {
        let (a, b) = (skin(|_, _| 0.0), skin(|_, _| 2.0)); let m = Moved::new(&a, &a.pos, &b.pos); let mut brow = shape(vec![[0.5, 0.5, 0.2], [1.0, 0.0, -0.3]], vec![]); m.carry(&mut brow, true); assert!((brow.pos[0][2] - 2.2).abs() < 1e-3 && (brow.pos[1][2] - 2.05).abs() < 1e-3, "{:?}", brow.pos);
        let same = Moved::new(&a, &a.pos, &a.pos); let mut p = shape(vec![[0.5, 0.5, -0.3]], vec![]); same.carry(&mut p, false); assert_eq!((p.pos[0], same.far()), ([0.5, 0.5, -0.3], 0.0)); assert!((m.far() - 2.0).abs() < 1e-4);
    }
    #[test] fn there_and_back() { use glam::{Mat3, Vec3}; let x = Xf { r: Mat3::from_rotation_z(0.7) * Mat3::from_rotation_x(-0.3), t: Vec3::new(3.0, -2.0, 120.0), s: 1.5 }; let p = Vec3::new(1.0, 2.0, 3.0); assert!((x.inverse().apply(x.apply(p)) - p).length() < 1e-3);
        let to = shape(vec![[0.0, 0.0, 100.0], [2.0, 4.0, 101.0]], vec![]); let mut s = shape(vec![[-1.0, 0.0, 0.0], [1.0, 1.0, 9.0], [0.0, 0.5, 4.5]], vec![]); s.view = Some(x); fit(&mut s, &to); let v: Vec<Vec3> = s.pos.iter().map(|p| x.apply((*p).into())).collect(); for k in 0..3 { let (a, b) = (v.iter().map(|p| p[k]).fold(f32::MAX, f32::min), v.iter().map(|p| p[k]).fold(f32::MIN, f32::max)); assert!((a - to.pos[0][k]).abs() < 1e-3 && (b - to.pos[1][k]).abs() < 1e-3); } }
    /// Long lashes in the same mesh do not push the ball out, whatever the order of the points; one eye alone finds its socket too.
    #[test] fn eyes_keep_the_authors_points() {
        let eye = |lash: f32, y: f32| { let mut s = shape([-3.0f32, 3.0].iter().flat_map(|x| [[*x, y, 0.0], [x + 0.5, y - 0.3, 0.3], [x - 0.5, y - 0.3, -0.3], [x + 0.2, y + lash, 0.6]]).collect(), vec![]); s.uv = (0..8).map(|i| [(i % 4) as f32 * 0.2, 0.5]).collect(); s };
        let (plain, theirs) = (eye(0.9, 8.0), eye(0.3, 7.6)); let mut a = plain.clone(); a.pos.reverse(); a.uv.reverse(); assert!(Moved::eyes(&mut a, &theirs)); a.pos.reverse(); assert!(a.pos.iter().zip(&theirs.pos).all(|(a, b)| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-4)), "{:?}", a.pos);
        let mut one = plain.clone(); one.pos.truncate(4); one.uv.truncate(4); assert!(Moved::eyes(&mut one, &theirs)); assert!((one.pos[0][1] - 7.6).abs() < 1e-4);
        let mut other = plain.clone(); for i in [1, 2, 6] { other.uv[i] = [0.9, 0.9]; } let was = other.pos.clone(); assert!(!Moved::twins(&mut other, &theirs)); assert_eq!(other.pos, was);
        let mut few = plain.clone(); few.uv[7][0] += 0.05; assert!(Moved::twins(&mut few, &theirs)); assert!((few.pos[4][1] - 7.6).abs() < 1e-4 && (few.pos[7][1] - 7.9).abs() < 1e-4);
    }
    #[test] fn eyes_go_into_their_sockets() {
        let pair = |x: f32, r: f32| shape([-1.0, 1.0].iter().flat_map(|s| [-1.0f32, 1.0].map(|e| [s * x + e * r, e * r, e * r])).collect(), vec![]); let mut a = pair(3.0, 0.8); assert!(Moved::eyes(&mut a, &pair(3.5, 1.0))); for (a, b) in a.pos.iter().zip(&pair(3.5, 1.0).pos) { assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-4)); }
        let was = a.pos.clone(); assert!(!Moved::eyes(&mut a, &pair(9.0, 1.0)) && !Moved::eyes(&mut a, &pair(3.5, 3.0)) && !Moved::eyes(&mut a, &shape(vec![[1.0, 0.0, 0.0]], vec![]))); assert_eq!(a.pos, was);
    }
}
