//! The whole of a person for the big preview: outfit -> armour -> meshes, put on the skeleton, and the skin of the body where nothing covers it.
//! Only to look at: nothing here changes a record or a file. The skeleton is in its rest pose, because the game's animations are not read.
use crate::{esp::*, face::{skin_tint, texset, Cache, Npc, Race}, nif::{Node, Shape, Xf}, render::Files, rooted, save::Store, scene::{self, Head, Kind, Piece}, setup::Game, text, wear::Worn, Rd};
use glam::Vec3;
use std::{collections::HashMap, sync::Arc};

// what a piece covers, one bit for each of the game's body slots from 30 on
const HAIR: u32 = 1 << 1 | 1 << 11;
pub const TORSO: u32 = 1 << 2;
const HANDS: u32 = 1 << 3;
const FEET: u32 = 1 << 7;
pub(crate) const SHIELD: u32 = 1 << 9;
/// Head, hair, long hair, circlet, ears and mouth.
const ON_HEAD: u32 = 1 | HAIR | 1 << 12 | 1 << 13 | 1 << 14;
const HEAD_BONE: &str = "NPC Head [Head]";
/// So many entries of an outfit are looked at, far more than any real one has.
pub(crate) const ENTRIES: u32 = 4096;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Layer { Skin, Clothes, Headgear }
/// One mesh of an armour (ARMA), for men and for women.
#[derive(Default)]
pub(crate) struct Addon { slots: u32, races: Vec<Key>, pub(crate) model: [String; 2], /// there is a thin and a heavy mesh
    slider: [bool; 2], skin: [Key; 2], /// other textures for single shapes: name, texture set, number of the shape
    swaps: [Vec<(String, Key, u32)>; 2], /// the thing it belongs to, by its place in `Body::things`
    of: usize }
/// What the records say someone wears, before any mesh is read.
#[derive(Default)]
struct Outfit { worn: Vec<Addon>, names: Vec<String>, keys: Vec<Worn>, shields: Vec<Key>, by: Option<By>, example: bool, random: bool }
struct Part { layer: Layer, slots: u32, of: usize, mesh: String, piece: Piece }
/// Something that is worn, or the body itself: its name in the game, and the files of its biggest piece.
#[derive(Clone, PartialEq, Debug)]
pub struct Thing { pub name: String, pub mesh: String, pub texture: String }
/// Where an outfit comes from: a plugin, or a file of SkyPatcher.
#[derive(Clone, PartialEq, Debug)]
pub enum Source { Plugin(u16), SkyPatcher(String) }
/// Who gives someone their outfit, and the plugin that changed what is in it.
#[derive(Clone, PartialEq, Debug)]
pub struct By { pub from: Source, pub changed: Option<u16> }
/// What a piece that is worn has as its slot, which no part of a head has.
pub const CLOTH: u32 = 99;
#[derive(Default)]
pub struct Body { parts: Vec<Part>, /// the body first, then what they wear
    pub things: Vec<Thing>, /// what they wear, in the order of `things` after the body, and shields, which are not shown
    pub worn: Vec<Worn>, pub shields: Vec<Key>, pub by: Option<By>, /// clothes were found for the torso
    pub covered: bool, /// what they wear hangs on somebody the game picks
    pub random: bool, /// the game picks from several things, this is the first
    pub example: bool, /// what could not be shown, for the log
    pub notes: Vec<String> }

fn first(s: &[(Tag, &[u8])], t: &[&Tag]) -> u32 { s.iter().find(|x| t.contains(&&x.0)).map(|x| u32le(x.1)).unwrap_or(0) }
fn swaps(db: &Db, p: u16, b: &[u8]) -> Vec<(String, Key, u32)> { let mut r = Rd::new(b); let mut v = vec![]; let n = r.u32().unwrap_or(0); for _ in 0..n.min(256) { let Some(x) = (|| { let l = r.u32()? as usize; Some((text(r.take(l)?), db.resolve(p, r.u32()?), r.u32()?)) })() else { break }; v.push(x); } v }
fn addon(db: &Db, k: Key) -> Option<Addon> {
    let (t, l) = db.winner(k)?; if &t != b"ARMA" { return None; } let d = db.data(l); let p = l.plugin; let mut a = Addon { skin: [NONE; 2], ..Default::default() };
    for (t, b) in subs(&d) { match &t {
        b"BODT" | b"BOD2" => a.slots = u32le(b), b"RNAM" | b"MODL" => a.races.push(db.resolve(p, u32le(b))), b"DNAM" if b.len() > 3 => a.slider = [b[2] & 2 != 0, b[3] & 2 != 0],
        b"MOD2" => a.model[0] = rooted("meshes", &text(b)), b"MOD3" => a.model[1] = rooted("meshes", &text(b)), b"MO2S" => a.swaps[0] = swaps(db, p, b), b"MO3S" => a.swaps[1] = swaps(db, p, b),
        b"NAM0" => a.skin[0] = db.resolve(p, u32le(b)), b"NAM1" => a.skin[1] = db.resolve(p, u32le(b)), _ => {}
    } }
    // women wear the men's mesh where there is none for them
    if a.model[1].len() <= "meshes\\".len() { a.model[1] = a.model[0].clone(); a.slider[1] = a.slider[0]; a.swaps[1] = a.swaps[0].clone(); } Some(a)
}
/// The slots of an armour and its meshes for one of these races. Enchanted ones take the meshes of the plain one.
pub(crate) fn armour(db: &Db, k: Key, races: &[Key]) -> (u32, Vec<Addon>) {
    let mut k = k; for _ in 0..8 { let Some((t, l)) = db.winner(k) else { break }; if &t != b"ARMO" { break; } let d = db.data(l); let s = subs(&d);
        let plain = db.resolve(l.plugin, first(&s, &[b"TNAM"])); if plain != k && db.winner(plain).is_some_and(|w| &w.0 == b"ARMO") { k = plain; continue; }
        return (first(&s, &[b"BODT", b"BOD2"]), s.iter().filter(|x| &x.0 == b"MODL" && x.1.len() == 4).filter_map(|x| addon(db, db.resolve(l.plugin, u32le(x.1)))).filter(|a| a.races.iter().any(|r| races.contains(r))).collect()); }
    (0, vec![])
}
/// The armours in an outfit entry. Of a list that the game picks from, the first is taken, and `example` says so.
/// `within`: the lists it is in; one that is inside itself ends there. `left`: how many entries are still looked at, because lists in lists can name the same ones again and again.
pub(crate) fn items(db: &Db, k: Key, within: &mut Vec<Key>, left: &mut u32, out: &mut Vec<Key>, example: &mut bool) {
    if *left == 0 || within.len() >= 16 || within.contains(&k) { return; } *left -= 1;
    let Some((t, l)) = db.winner(k) else { return }; if &t == b"ARMO" { out.push(k); } if &t != b"LVLI" { return; } let d = db.data(l); let s = subs(&d); within.push(k);
    let v: Vec<Key> = s.iter().filter(|x| &x.0 == b"LVLO" && x.1.len() >= 8).map(|x| db.resolve(l.plugin, u32le(&x.1[4..]))).filter(|k| k.is_some()).collect();
    if s.iter().any(|x| &x.0 == b"LVLF" && x.1.first().is_some_and(|f| f & 4 != 0)) { for i in v { items(db, i, within, left, out, example); } } else if let Some(i) = v.first() { *example |= v.len() > 1; items(db, *i, within, left, out, example); } within.pop();
}
/// The plugin that brought in what a record says now. Later ones that only say the same again don't count.
fn since<T: PartialEq>(db: &Db, k: Key, l: Loc, says: impl Fn(Loc) -> T) -> u16 { let now = says(l); db.recs.get(&k).and_then(|r| r.1.iter().rev().skip_while(|x| **x != l).take_while(|x| says(**x) == now).last()).unwrap_or(&l).plugin }
/// The name of a thing in the game, or in the editor when it has none.
pub fn title(db: &Db, k: Key) -> String { let Some((_, l)) = db.winner(k) else { return String::new() }; let d = db.data(l); let n = subs(&d).iter().find(|x| &x.0 == b"FULL").map(|x| db.name(k, l, b"FULL", x.1)).unwrap_or_default(); if n.trim().is_empty() { db.edid_at(l) } else { n } }
/// `set`: the outfit SkyPatcher gives them, and its file. Otherwise the one in their record, or in that of the person they take their things from.
/// `own`: clothes picked here, which count before all of that.
fn outfit(db: &Db, who: Key, at: Option<Loc>, set: Option<&(Key, String)>, races: &[Key], own: Option<&[Key]>) -> Outfit {
    let mut o = Outfit::default(); let (mut who, mut at) = (who, at); let mut which = set.map(|s| (s.0, Source::SkyPatcher(s.1.clone()))); let mut giver = 0;
    // an outfit of their own, or the person they take it from
    let given = |l: Loc| -> (bool, Key) { let d = db.data(l); let s = subs(&d); let from = db.resolve(l.plugin, first(&s, &[b"TPLT"])); let takes = from.is_some() && s.iter().find(|x| &x.0 == b"ACBS").and_then(|x| x.1.get(18..20)).is_some_and(|f| u16le(f) & 0x100 != 0); (takes, if takes { from } else { db.resolve(l.plugin, first(&s, &[b"DOFT"])) }) };
    let holds = |l: Loc| -> Vec<Key> { subs(&db.data(l)).iter().filter(|x| &x.0 == b"INAM").flat_map(|x| x.1.chunks_exact(4)).map(|c| db.resolve(l.plugin, u32le(c))).collect() };
    // the last one that changed anything on the way to the outfit gives it
    for _ in 0..32 { let Some(l) = at.filter(|_| which.is_none() && own.is_none()) else { break }; let (takes, from) = given(l); giver = giver.max(since(db, who, l, given));
        if !takes { which = Some((from, Source::Plugin(giver))); break; } let Some((t, n)) = db.winner(from) else { break }; if &t != b"NPC_" { o.random = true; return o; } (who, at) = (from, Some(n)); }
    let (mut list, mut left) = (vec![], ENTRIES); if let Some(own) = own { list.extend(own); } else if let Some((k, from)) = which { if let Some((_, l)) = db.winner(k).filter(|w| &w.0 == b"OTFT") { for i in holds(l) { items(db, i, &mut vec![], &mut left, &mut list, &mut o.example); } o.by = Some(By { from, changed: Some(since(db, k, l, holds)).filter(|p| *p != k.plugin) }); } }
    // nobody wears two things in the same place
    let mut used = 0; for k in list { let (slots, mut v) = armour(db, k, races); if slots & SHIELD != 0 { o.shields.push(k); } if slots & (used | SHIELD) != 0 { continue; } used |= slots; o.names.push(title(db, k)); o.keys.push((k, slots)); for a in &mut v { a.of = o.names.len(); } o.worn.extend(v); } o
}
/// The race itself and the one whose armour it wears, and the skeletons of men and women.
pub(crate) fn frame(db: &Db, k: Key) -> (Vec<Key>, [String; 2]) {
    let mut races = vec![k]; let mut v = vec![]; if let Some((_, l)) = db.winner(k) { let d = db.data(l); for (t, b) in subs(&d) { match &t { b"ANAM" => v.push(rooted("meshes", &text(b))), b"RNAM" if b.len() == 4 => { let k = db.resolve(l.plugin, u32le(b)); if k.is_some() { races.push(k); } } _ => {} } } }
    let men = v.first().cloned().unwrap_or_default(); let women = v.get(1).cloned().unwrap_or(men.clone()); (races, [men, women])
}
fn back(x: &Xf) -> Xf { let r = x.r.transpose(); Xf { r, t: r * -x.t / x.s, s: 1.0 / x.s } }
/// Put a mesh on the skeleton, as seen from the head bone like everything else that is drawn. `own`: the bones in the file of the mesh. False: it does not say how it hangs on them.
fn pose(s: &mut Shape, bones: &HashMap<String, Xf>, own: &[Node], head: &Xf) -> bool {
    use rayon::prelude::*; if s.bones.is_empty() || s.pos.is_empty() || s.skin.len() != s.pos.len() { return false; } let to = back(head);
    let hang = |f: &dyn Fn(&str) -> Option<Xf>| -> Vec<Option<Xf>> { s.bones.iter().enumerate().map(|(i, b)| Some(to.mul(&f(b)?).mul(s.bone_xf.get(i)?)).filter(|m| m.sound())).collect() };
    // Bones that the skeleton does not have, such as those of a skirt with physics, go along with the bone that holds most of the mesh. A cape often has no others: then they are where its file has them.
    let mut on = hang(&|b| bones.get(b).copied()); if on.iter().all(|m| m.is_none()) { on = hang(&|b| own.iter().find(|n| n.name == b).map(|n| n.xf)); }
    let mut held = vec![0.0f32; on.len()]; for (w, j) in &s.skin { for k in 0..4 { if let Some(h) = held.get_mut(j[k] as usize) { *h += w[k]; } } }
    let Some(main) = (0..on.len()).filter(|i| on[*i].is_some()).max_by(|a, b| held[*a].total_cmp(&held[*b])).and_then(|i| on[i]) else { return false }; for m in &mut on { m.get_or_insert(main); } let on: Vec<Xf> = on.into_iter().flatten().collect();
    let mix = |(w, j): &([f32; 4], [u8; 4]), f: &dyn Fn(&Xf) -> Vec3| { let (mut v, mut sum) = (Vec3::ZERO, 0.0); for k in 0..4 { if let Some(m) = on.get(j[k] as usize).filter(|_| w[k] > 0.0) { v += f(m) * w[k]; sum += w[k]; } } if sum > 0.0 { v / sum } else { f(&main) } };
    let skin = &s.skin; s.pos.par_iter_mut().zip(skin).for_each(|(p, w)| *p = mix(w, &|m| m.apply((*p).into())).into()); s.nrm.par_iter_mut().zip(skin).for_each(|(n, w)| *n = mix(w, &|m| m.r * Vec3::from(*n)).normalize_or_zero().into());
    s.tan.par_iter_mut().zip(skin).for_each(|(t, w)| { let v = mix(w, &|m| m.r * Vec3::new(t[0], t[1], t[2])).normalize_or_zero(); *t = [v.x, v.y, v.z, t[3]]; }); s.view = None; s.pos.iter().flatten().all(|v| v.is_finite())
}
/// `s` is the heavy version and `t` the thin one: what is between them, with the light falling on it as it should.
fn between(s: &mut Shape, t: &Shape, w: f32) {
    if s.pos.len() != t.pos.len() { return; } let mix = |p: &mut [f32], q: &[f32]| for k in 0..3 { p[k] = q[k] + (p[k] - q[k]) * w; }; for (p, q) in s.pos.iter_mut().zip(&t.pos) { mix(p, q); }
    let turn = |p: &mut [f32], q: &[f32]| { let mut v = [p[0], p[1], p[2]]; mix(&mut v, q); let v = Vec3::from(v).normalize_or_zero(); if v != Vec3::ZERO { p[..3].copy_from_slice(&v.to_array()); } };
    if s.nrm.len() == t.nrm.len() { for (p, q) in s.nrm.iter_mut().zip(&t.nrm) { turn(p, q); } } if s.tan.len() == t.tan.len() { for (p, q) in s.tan.iter_mut().zip(&t.tan) { turn(p, q); } }
}
/// The shapes of a mesh, between its thin and its heavy version.
fn shapes(g: &Game, c: &Cache, a: &Addon, f: usize, weight: f32) -> Option<Vec<Shape>> {
    let n = c.nif(&g.vfs, &a.model[f])?; let mut v = n.shapes.clone(); let w = (weight / 100.0).clamp(0.0, 1.0);
    if let Some(thin) = a.model[f].strip_suffix("_1.nif").filter(|_| a.slider[f]).and_then(|s| c.nif(&g.vfs, &format!("{s}_0.nif"))) { for (s, t) in v.iter_mut().zip(&thin.shapes) { between(s, t, w); } } Some(v)
}
fn put_on(q: &mut Piece, t: &[String; 8]) { let own = q.shape.mat.as_ref().is_some_and(|m| m.flags1 & 0x1000 != 0); for (i, j) in [(0, 0), (1, 1), (7, 2)] { if !t[i].is_empty() && (j != 2 || own) { q.tex[j] = t[i].clone(); } } }
/// Some meshes, also of Dawnguard, name a texture by where it was on the PC of their maker. Only what comes after the last `textures` folder is about the game.
fn at_home(t: &mut String, there: impl Fn(&str) -> bool) { if t.is_empty() || there(t) { return; } if let Some((_, x)) = t.rsplit_once("\\textures\\") { let x = format!("textures\\{x}"); if there(&x) { *t = x; } } }
/// The place that decides whether skin is covered: an armour that takes the torso takes the arms and legs with it.
fn place(slots: u32) -> u32 { [TORSO, HANDS, FEET].into_iter().find(|s| slots & s != 0).unwrap_or(slots) }

/// Turns a ring so that one looks through it from the front, with what sticks out the most, its stone, on top.
fn stand(v: &mut [Piece]) {
    let mut t: Vec<(Vec3, f32)> = vec![]; for s in v.iter().map(|p| &p.shape) { for f in &s.tris { let Some([a, b, c]) = (|| Some([at(s, f[0])?, at(s, f[1])?, at(s, f[2])?]))() else { continue }; t.push(((a + b + c) / 3.0, (b - a).cross(c - a).length())); } }
    fn at(s: &Shape, i: u16) -> Option<Vec3> { s.pos.get(i as usize).map(|p| (*p).into()) }
    let sum: f32 = t.iter().map(|x| x.1).sum(); if sum <= 0.0 { return; } let mid = t.iter().map(|x| x.0 * x.1).sum::<Vec3>() / sum; let spread = |d: Vec3| t.iter().map(|x| (x.0 - mid) * ((x.0 - mid).dot(d) * x.1)).sum::<Vec3>() / sum; let all = t.iter().map(|x| (x.0 - mid).length_squared() * x.1).sum::<f32>() / sum;
    // the way through a ring is the one it is thinnest in
    let Some(axis) = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().map(|mut d| { for _ in 0..60 { d = (d * all - spread(d)).normalize_or_zero(); } d }).min_by(|a, b| spread(*a).dot(*a).total_cmp(&spread(*b).dot(*b))).filter(|d| *d != Vec3::ZERO) else { return };
    let pts: Vec<Vec3> = v.iter().flat_map(|p| &p.shape.pos).map(|p| { let d = Vec3::from(*p) - mid; d - axis * d.dot(axis) }).collect(); let far = |c: Vec3| pts.iter().map(|p| p.distance(c)).fold(0.0, f32::max); let free = |c: Vec3| pts.iter().map(|p| p.distance(c)).fold(f32::MAX, f32::min);
    // the middle of the hole: from there the stone is the farthest, from the middle of the metal it is not
    let (x, y) = axis.any_orthonormal_pair(); let (mut hole, mut step) = (Vec3::ZERO, free(Vec3::ZERO) / 3.0); for _ in 0..60 { match [x, -x, y, -y].into_iter().map(|d| hole + d * step).find(|c| free(*c) > free(hole)) { Some(c) if far(c) < far(Vec3::ZERO) * 2.0 => hole = c, _ => step /= 2.0 } }
    let top = pts.iter().map(|p| *p - hole).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or_default().normalize_or_zero(); if top == Vec3::ZERO { return; } let side = axis.cross(top);
    let to = |p: Vec3| Vec3::new(p.dot(side), p.dot(axis), p.dot(top)); for s in v.iter_mut().map(|p| &mut p.shape) { for p in &mut s.pos { *p = to(Vec3::from(*p) - mid).into(); } for n in &mut s.nrm { *n = to((*n).into()).into(); } for t in &mut s.tan { let v = to(Vec3::new(t[0], t[1], t[2])); *t = [v.x, v.y, v.z, t[3]]; } }
}
/// Brings a left and a right one, as they are on a person, close to each other.
fn together(v: &mut [Piece]) {
    let x = || v.iter().flat_map(|p| &p.shape.pos).map(|p| p[0]); let (l, r) = (x().filter(|x| *x < 0.0).fold(f32::MIN, f32::max), x().filter(|x| *x >= 0.0).fold(f32::MAX, f32::min)); let side = x().fold(f32::MIN, f32::max) - r; let gap = (r - l) - side * 0.12;
    if l == f32::MIN || r == f32::MAX || gap <= 0.0 { return; } for p in v.iter_mut().flat_map(|p| &mut p.shape.pos) { p[0] += if p[0] < 0.0 { gap / 2.0 } else { -gap / 2.0 }; }
}
/// Whose skin shows in clothes: that of the hands, the feet or the rest. Gloves often show an arm too, so only the name of the texture tells hands.
fn region(slots: u32, tex: &str) -> u32 { let t = tex.rsplit('\\').next().unwrap_or_default(); if t.contains("hand") { HANDS } else if t.contains("feet") || t.contains("foot") || slots & (TORSO | HANDS | FEET) == FEET { FEET } else { TORSO } }
/// Everything on someone but the head. `n`: their look now, whose weight counts.
pub fn body(g: &Game, c: &Cache, st: &Store, n: &Npc, r: &Race) -> Body {
    use rayon::prelude::*; let db = &g.db; let f = n.female as usize; let (races, bones) = frame(db, r.key); let o = outfit(db, n.key, scene::base_loc_plain(db, st, n.key), g.outfits_from.get(&n.key), &races, n.wear.as_deref());
    let mut b = Body { random: o.random, example: o.example, by: o.by, worn: o.keys, shields: o.shields, ..Default::default() }; if b.random { return b; }
    let bones: HashMap<String, Xf> = match c.nif(&g.vfs, &bones[f]) { Some(n) => n.nodes.iter().map(|x| (x.name.clone(), x.xf)).collect(), None => { b.notes.push(format!("no skeleton {}", bones[f])); return b; } }; let Some(head) = bones.get(HEAD_BONE) else { b.notes.push("a skeleton without a head".into()); return b };
    let skin = armour(db, if n.skin.is_some() { n.skin } else { r.skin }, &races).1; let sets: Vec<(u32, [String; 8])> = skin.iter().filter_map(|a| Some((a.slots, texset(db, a.skin[f])?))).collect();
    let all: Vec<(Layer, &Addon)> = skin.iter().map(|a| (Layer::Skin, a)).chain(o.worn.iter().map(|a| (if a.slots & ON_HEAD != 0 && a.slots & (TORSO | HANDS | FEET) == 0 { Layer::Headgear } else { Layer::Clothes }, a))).filter(|x| x.1.model[f].len() > "meshes\\".len()).collect();
    let made: Vec<(Vec<Part>, Vec<String>)> = all.par_iter().map(|(layer, a)| { let (mut v, mut notes) = (vec![], vec![]); let (Some(l), Some(file)) = (shapes(g, c, a, f, n.weight), c.nif(&g.vfs, &a.model[f])) else { return (v, vec![format!("could not read {}", a.model[f])]) };
        for mut s in l.into_iter().filter(|s| !s.hidden && s.mat.is_some()) { if !pose(&mut s, &bones, &file.nodes, head) { notes.push(format!("{} in {} is not on the skeleton", s.name, a.model[f])); continue; }
            if let Some(m) = s.mat.as_mut().filter(|m| m.flags1 & 1 == 0) { m.spec = 0.0; } // cloth that does not shine, whatever its texture says
            let (name, at) = (s.name.clone(), s.index); let mut q = scene::piece(s, None, true); q.tex.iter_mut().for_each(|t| at_home(t, |t| g.vfs.source(t).is_some())); if q.kind == Kind::Face { q.kind = Kind::Skin; }
            // clothes can have colors of their own on top of the texture: most gold rings share one gray texture
            q.slot = CLOTH; if q.shape.mat.as_ref().is_some_and(|m| m.flags2 & 0x20 == 0) { for x in &mut q.shape.col { *x = [255, 255, 255, x[3]]; } }
            // the skin that shows in clothes is that of the person
            if q.kind == Kind::Skin { let of = |s: u32| sets.iter().find(|x| place(x.0) == s); let s = region(a.slots, &q.tex[0]); if let Some(t) = of(s).or_else(|| of(TORSO).filter(|_| s == FEET)).filter(|_| *layer != Layer::Skin) { put_on(&mut q, &t.1); } }
            if *layer == Layer::Skin { if let Some(t) = texset(db, a.skin[f]) { put_on(&mut q, &t); } } let w = &a.swaps[f]; if let Some(t) = w.iter().find(|x| x.0.eq_ignore_ascii_case(&name)).or_else(|| w.iter().find(|x| x.0.is_empty() && x.2 as usize == at)).and_then(|x| texset(db, x.1)) { put_on(&mut q, &t); }
            v.push(Part { layer: *layer, slots: a.slots, of: if q.kind == Kind::Skin { 0 } else { a.of }, mesh: a.model[f].clone(), piece: q }); } (v, notes) }).collect();
    for (v, n) in made { b.parts.extend(v); b.notes.extend(n); } b.covered = b.parts.iter().any(|p| p.layer == Layer::Clothes && p.slots & TORSO != 0 && p.piece.kind != Kind::Skin); b.things = things(&b.parts, o.names); b
}
fn things(parts: &[Part], worn: Vec<String>) -> Vec<Thing> {
    std::iter::once("Body".to_string()).chain(worn).enumerate().map(|(i, name)| { let p = parts.iter().filter(|p| p.of == i && (p.layer == Layer::Skin) == (i == 0)).max_by_key(|p| p.piece.shape.pos.len()); Thing { name, mesh: p.map(|p| p.mesh.clone()).unwrap_or_default(), texture: p.map(|p| p.piece.tex[0].clone()).unwrap_or_default() } }).collect()
}
impl Body {
    /// A piece with points that can't be right, for tests.
    pub fn far(&self) -> Option<&str> { self.parts.iter().find(|p| p.piece.shape.pos.iter().any(|v| v[0].abs() > 150.0 || v[1].abs() > 150.0 || v[2] > 80.0 || v[2] < -200.0)).map(|p| p.piece.shape.name.as_str()) }
    pub fn is_empty(&self) -> bool { self.parts.is_empty() }
    /// Something on the head that can be taken off without undressing them.
    pub fn headgear(&self) -> bool { self.parts.iter().any(|p| p.layer == Layer::Headgear) }
    /// Nobody is shown without clothes: when none cover the body, there is only the head.
    pub fn allowed(&self) -> bool { !self.is_empty() && !self.random && self.covered }
    /// What is drawn of it.
    fn seen(&self, hat: bool) -> Vec<&Part> { let on = self.on(hat); let used = self.used(hat); self.parts.iter().filter(|p| on(p)).filter(|p| p.layer != Layer::Skin || used & place(p.slots) == 0).collect() }
    /// The head with the body under it. None: this can't or must not be shown.
    pub fn under(&self, h: &Head, hat: bool) -> Option<Head> {
        let mut o = self.head(h, hat)?; let n = o.pieces.len(); o.pieces.extend(self.seen(hat).into_iter().map(|p| p.piece.clone())); tone(&mut o, n); Some(o)
    }
    /// A camera for a picture of one thing that is worn, or of the whole person. It looks at a thing for the back from behind.
    pub fn view(&self, h: &Head, of: Option<Key>, wide: f32) -> crate::render::Camera {
        let at = of.and_then(|k| self.worn.iter().position(|w| w.0 == k)); let mut v: Vec<Vec3> = self.parts.iter().filter(|p| at.is_some_and(|i| p.of == i + 1)).flat_map(|p| &p.piece.shape.pos).map(|p| (*p).into()).collect(); let one = !v.is_empty(); if !one { v = h.pieces.iter().filter(|p| p.shape.view.is_none()).flat_map(|p| &p.shape.pos).map(|p| (*p).into()).collect(); }
        let yaw = if one && at.is_some_and(|i| crate::wear::place(self.worn[i].1) == 6) { std::f32::consts::PI - 0.4 } else { 0.38 }; crate::render::Camera::on(&v, yaw, wide, if one { 7.0 } else { 20.0 })
    }
    /// Only one thing that is worn, without the person, and a camera for it. Without `of` nothing at all. A ring is stood up with its stone on top, gloves and boots stand close together. None: there is nothing to show of it.
    pub fn alone(&self, h: &Head, of: Option<Key>, wide: f32) -> Option<(Head, crate::render::Camera)> {
        let mut h = Head { pieces: vec![], skin: None, paint: None, ..h.clone() }; let Some(k) = of else { return Some((h, Default::default())) }; let at = self.worn.iter().position(|w| w.0 == k)?;
        h.pieces = self.parts.iter().filter(|p| p.of == at + 1).map(|p| p.piece.clone()).collect(); if h.pieces.is_empty() { return None; } let all = |h: &Head| -> Vec<Vec3> { h.pieces.iter().flat_map(|p| &p.shape.pos).map(|p| (*p).into()).collect() };
        let v = all(&h); let high = v.iter().map(|p| p.z).fold(f32::MIN, f32::max) - v.iter().map(|p| p.z).fold(f32::MAX, f32::min); let back = v.iter().map(|p| p.y).sum::<f32>() / (v.len().max(1) as f32) < -9.0;
        let (yaw, pitch) = match crate::wear::place(self.worn[at].1) { p if p == 5 && high < 8.0 || p == 7 && high < 2.0 => { stand(&mut h.pieces); (0.55, 0.45) } /* some rings are worn as an amulet */ 4 | 5 => (0.0, 0.02), 2 => { together(&mut h.pieces); (0.0, 0.05) } 3 => { together(&mut h.pieces); (0.6, 0.2) } _ if back => (std::f32::consts::PI - 0.4, 0.05), _ => (0.38, 0.05) };
        let v = all(&h); Some((h, crate::render::Camera::at(&v, yaw, pitch, wide, 0.4)))
    }
    /// Just the head with this body, without the hair that is under a hood. None as in `under`.
    pub fn head(&self, h: &Head, hat: bool) -> Option<Head> { if !self.allowed() { return None; } let mut h = h.clone(); if self.used(hat) & HAIR != 0 { h.pieces.retain(|p| p.slot != 3); } Some(h) }
    /// Another face on `made`, whose first `n` pieces are the head; the body stays as it is. Gives how many pieces the head has now. None: it has to be made again.
    pub fn face(&self, made: &mut Head, n: usize, h: &Head, hat: bool) -> Option<usize> {
        if skin_tint(&h.npc, &h.race).is_none() && skin_tint(&made.npc, &made.race).is_some() { return None; }
        let mut new = self.head(h, hat)?; let len = new.pieces.len(); new.pieces.extend(made.pieces.drain(n..)); tone(&mut new, len); *made = new; Some(len)
    }
    fn on(&self, hat: bool) -> impl Fn(&Part) -> bool { move |p| match p.layer { Layer::Skin => true, Layer::Clothes => true, Layer::Headgear => hat } }
    fn used(&self, hat: bool) -> u32 { let on = self.on(hat); self.parts.iter().filter(|p| on(p) && p.layer != Layer::Skin).fold(0, |u, p| u | p.slots) }
    /// Every texture, with or without headgear.
    pub fn textures(&self) -> Vec<&String> { let mut v: Vec<&String> = self.parts.iter().flat_map(|p| &p.piece.tex).filter(|t| !t.is_empty()).collect(); v.sort(); v.dedup(); v }
    pub fn files(&self, g: &Game) -> Files { use rayon::prelude::*; self.textures().into_par_iter().map(|t| (t.clone(), g.vfs.read(t).map(Arc::new))).collect() }
}
/// The skin from the `n`th piece on gets the tone of the face.
pub fn tone(h: &mut Head, n: usize) { let Some(t) = skin_tint(&h.npc, &h.race) else { return }; for p in h.pieces.iter_mut().skip(n).filter(|p| p.kind == Kind::Skin) { p.tint = t; } }
/// The lowest point of what is drawn, where the feet are.
pub fn low(h: &Head) -> f32 { h.pieces.iter().filter(|p| p.shape.view.is_none()).flat_map(|p| &p.shape.pos).fold(0.0, |a, p| p[2].min(a)) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vfs::Vfs;
    fn sub(t: &[u8; 4], b: &[u8]) -> Vec<u8> { let mut v = t.to_vec(); v.extend((b.len() as u16).to_le_bytes()); v.extend(b); v }
    fn ids(l: &[u32]) -> Vec<u8> { l.iter().flat_map(|i| i.to_le_bytes()).collect() }
    type Rec = (&'static [u8; 4], u32, Vec<Vec<u8>>);
    /// `on`: it is made for A.esp, whose records it changes.
    fn plugin(l: &[Rec], on: bool) -> Vec<u8> {
        let m = if on { sub(b"MAST", b"A.esp\0") } else { vec![] }; let mut v = b"TES4".to_vec(); v.extend((m.len() as u32).to_le_bytes()); v.extend([0; 16]); v.extend(m); for (t, id, b) in l { let b = b.concat(); v.extend(b"GRUP"); v.extend((b.len() as u32 + 48).to_le_bytes()); v.extend(*t); v.extend([0; 12]); v.extend(*t); v.extend((b.len() as u32).to_le_bytes()); v.extend([0; 4]); v.extend(id.to_le_bytes()); v.extend([0; 8]); v.extend(b); } v
    }
    fn db(l: &[Rec]) -> Db { let mut d = Db::empty(); d.add(&Vfs::default(), "A.esp", Some(plugin(l, false))); assert!(d.problems.is_empty()); d }
    fn k(id: u32) -> Key { Key { plugin: 0, id } }
    fn entry(id: u32) -> Vec<u8> { sub(b"LVLO", &ids(&[1, id, 1])) }
    fn acbs(flags: u16) -> Vec<u8> { let mut b = vec![0; 24]; b[18..20].copy_from_slice(&flags.to_le_bytes()); sub(b"ACBS", &b) }
    /// Robe 10 and an enchanted copy 11, boots 12, a shield 13, a second robe 14.
    fn stock() -> Vec<Rec> {
        let armo = |s: u32, a: u32| vec![sub(b"BOD2", &ids(&[s, 0])), sub(b"MODL", &ids(&[a]))]; let arma = |s: u32, m: &[u8]| vec![sub(b"BOD2", &ids(&[s, 0])), sub(b"RNAM", &ids(&[1])), sub(b"DNAM", &[0, 0, 2, 2]), sub(b"MOD2", m)];
        vec![(b"ARMO", 10, armo(TORSO, 20)), (b"ARMO", 11, vec![sub(b"BOD2", &ids(&[TORSO, 0])), sub(b"FULL", b"Fine Robe\0"), sub(b"TNAM", &ids(&[10]))]), (b"ARMO", 12, [armo(FEET, 21), vec![sub(b"FULL", b"Boots of Haste\0")]].concat()), (b"ARMO", 13, armo(SHIELD, 22)), (b"ARMO", 14, armo(TORSO | HANDS, 23)),
            (b"ARMA", 20, arma(TORSO, b"robe_1.nif\0")), (b"ARMA", 21, arma(FEET, b"boots_1.nif\0")), (b"ARMA", 22, arma(SHIELD, b"shield.nif\0")), (b"ARMA", 23, arma(TORSO, b"other_1.nif\0")),
            (b"LVLI", 30, vec![sub(b"LVLF", &[0]), entry(11), entry(14)]), (b"LVLI", 31, vec![sub(b"LVLF", &[4]), entry(12), entry(13), entry(30), entry(14)]), (b"LVLI", 32, vec![sub(b"LVLF", &[4]), entry(32)]),
            (b"OTFT", 40, vec![sub(b"INAM", &ids(&[31, 32]))]), (b"OTFT", 41, vec![sub(b"INAM", &ids(&[12]))]), (b"LVLN", 50, vec![])]
    }
    fn models(o: &Outfit) -> Vec<&str> { o.worn.iter().map(|a| a.model[1].as_str()).collect() }
    #[test] fn outfits() {
        let mut l = stock(); l.extend([(b"NPC_", 60, vec![acbs(0), sub(b"DOFT", &ids(&[40]))]), (b"NPC_", 61, vec![acbs(0x100), sub(b"TPLT", &ids(&[60])), sub(b"DOFT", &ids(&[41]))]), (b"NPC_", 62, vec![acbs(0x100), sub(b"TPLT", &ids(&[50])), sub(b"DOFT", &ids(&[41]))]), (b"NPC_", 63, vec![acbs(0)])] as [Rec; 4]);
        let d = db(&l); let of = |id: u32, set: Option<u32>, race: u32| outfit(&d, k(id), d.winner(k(id)).map(|w| w.1), set.map(|i| (k(i), "a.ini".to_string())).as_ref(), &[k(race)], None);
        // the enchanted robe looks like the plain one, there is no shield and no second robe, and a list inside itself ends
        let o = of(60, None, 1); assert_eq!((models(&o), o.example, o.random), (vec!["meshes\\boots_1.nif", "meshes\\robe_1.nif"], true, false)); assert!(o.worn[0].slider[1]); let by = |from| Some(By { from, changed: None }); assert_eq!(o.by, by(Source::Plugin(0)));
        // things keep the name of the one that is worn, not of the plain one it looks like
        assert_eq!((&o.names[..], o.worn.iter().map(|a| a.of).collect::<Vec<_>>()), (&["Boots of Haste".to_string(), "Fine Robe".into()][..], vec![1, 2]));
        assert_eq!(models(&of(61, None, 1)), models(&o)); let o = of(62, None, 1); assert!(o.random && o.worn.is_empty()); assert!(of(63, None, 1).worn.is_empty()); assert!(of(60, None, 2).worn.is_empty());
        // SkyPatcher's outfit goes before the record and before a random one
        for id in [60, 62, 63] { let o = of(id, Some(41), 1); assert_eq!((models(&o), o.example, o.random), (vec!["meshes\\boots_1.nif"], false, false)); assert_eq!(o.by, by(Source::SkyPatcher("a.ini".into()))); }
    }
    /// B gives another outfit, C only says it again, and D changes what is in it.
    #[test] fn who_gives_it() {
        let mut d = Db::empty(); let otft = |id: u32, i: u32| -> Rec { (b"OTFT", id, vec![sub(b"INAM", &ids(&[i]))]) }; let npc = |o: u32| -> Rec { (b"NPC_", 60, vec![acbs(0), sub(b"DOFT", &ids(&[o]))]) };
        for (n, l) in [("A.esp", vec![npc(40), otft(40, 10), otft(41, 10)]), ("B.esp", vec![npc(41)]), ("C.esp", vec![npc(41), otft(41, 10)]), ("D.esp", vec![otft(41, 12)])] { d.add(&Vfs::default(), n, Some(plugin(&l, n != "A.esp"))); } assert!(d.problems.is_empty(), "{:?}", d.problems);
        let at = |i: usize| d.recs[&k(60)].1[i]; let of = |l: Loc| outfit(&d, k(60), Some(l), None, &[k(1)], None).by; let by = |p, changed| Some(By { from: Source::Plugin(p), changed }); assert_eq!((of(at(0)), of(at(1)), of(at(2))), (by(0, None), by(1, Some(3)), by(1, Some(3))));
    }
    /// Lists that name themselves or the same lists many times over end soon, and still give what is in them.
    #[test] fn lists_in_lists() {
        let mut l = stock(); let all = |v: &[u32]| [vec![sub(b"LVLF", &[4])], v.iter().map(|i| entry(*i)).collect()].concat();
        l.extend([(b"LVLI", 70, all(&[70, 71, 70, 12, 70])), (b"LVLI", 71, all(&[70, 71, 10, 71]))] as [Rec; 2]); for i in 0..14 { l.push((b"LVLI", 80 + i, if i == 13 { all(&[12]) } else { all(&[81 + i; 12]) })); }
        l.extend([(b"OTFT", 42, vec![sub(b"INAM", &ids(&[70]))]), (b"OTFT", 43, vec![sub(b"INAM", &ids(&[80]))])] as [Rec; 2]); let d = db(&l); let of = |i| outfit(&d, k(60), None, Some(&(k(i), String::new())), &[k(1)], None);
        let mut v = of(42); v.worn.sort_by(|a, b| a.model[1].cmp(&b.model[1])); assert_eq!(models(&v), ["meshes\\boots_1.nif", "meshes\\robe_1.nif"]); assert_eq!(models(&of(43)), ["meshes\\boots_1.nif"]);
        let (mut out, mut left) = (vec![], ENTRIES); items(&d, k(80), &mut vec![], &mut left, &mut out, &mut false); assert!(left == 0 && !out.is_empty() && out.len() < ENTRIES as usize);
    }
    /// A ring lying any way on a finger is stood up: thin from the front, its stone on top and the hole in the middle.
    #[test] fn ring_stands() {
        let turn = glam::Quat::from_euler(glam::EulerRot::XYZ, 0.9, -1.3, 2.2); let mut s = Shape::bare(); let mut add = |p: [Vec3; 4]| { let n = s.pos.len() as u16; s.pos.extend(p.map(|p| <[f32; 3]>::from(turn * p + Vec3::new(7.0, -3.0, -40.0)))); s.tris.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]); };
        for i in 0..24 { let at = |i: i32, y: f32| { let a = i as f32 / 24.0 * std::f32::consts::TAU; Vec3::new(a.sin(), y, a.cos()) }; add([at(i, -0.2), at(i, 0.2), at(i + 1, 0.2), at(i + 1, -0.2)]); } add([Vec3::new(-0.3, -0.3, 1.5), Vec3::new(-0.3, 0.3, 1.5), Vec3::new(0.3, 0.3, 1.5), Vec3::new(0.3, -0.3, 1.5)]);
        let mut v = vec![scene::piece(s, None, true)]; stand(&mut v); let p = &v[0].shape.pos; let size = |k: usize| p.iter().map(|p| p[k]).fold(f32::MIN, f32::max) - p.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
        assert!(size(1) < 0.75, "{}", size(1)); assert!(size(0) > 1.9 && size(2) > 2.3); let high = (0..p.len()).max_by(|a, b| p[*a][2].total_cmp(&p[*b][2])).unwrap(); assert!(high >= 96);
        let mut none = vec![scene::piece(Shape::bare(), None, true)]; stand(&mut none);
    }
    /// A and later D let someone take the outfit of another person, C gives them their own again. It is the one that A had there all along, but nobody saw it.
    #[test] fn who_gives_it_through_others() {
        let mut d = Db::empty(); let otft = |id: u32| -> Rec { (b"OTFT", id, vec![sub(b"INAM", &ids(&[10]))]) }; let own = |id: u32, o: u32| -> Rec { (b"NPC_", id, vec![acbs(0), sub(b"DOFT", &ids(&[o]))]) }; let takes = || -> Rec { (b"NPC_", 60, vec![acbs(0x100), sub(b"TPLT", &ids(&[61])), sub(b"DOFT", &ids(&[40]))]) };
        for (n, l) in [("A.esp", vec![takes(), own(61, 41), otft(40), otft(41), otft(42)]), ("B.esp", vec![own(61, 42)]), ("C.esp", vec![own(60, 40)]), ("D.esp", vec![takes()])] { d.add(&Vfs::default(), n, Some(plugin(&l, n != "A.esp"))); } assert!(d.problems.is_empty(), "{:?}", d.problems);
        let of = |i: usize| outfit(&d, k(60), Some(d.recs[&k(60)].1[i]), None, &[k(1)], None).by; let by = |p| Some(By { from: Source::Plugin(p), changed: None }); assert_eq!((of(0), of(1), of(2)), (by(1), by(2), by(3)));
    }
    #[test] fn textures_of_another_pc() { let there = |t: &str| t == "textures\\clothes\\robes.dds" || t == "textures\\a\\textures\\b.dds"; for (a, b) in [("textures\\c:\\games\\skyrim\\data\\textures\\clothes\\robes.dds", "textures\\clothes\\robes.dds"), ("textures\\dlc01\\build\\pc\\data\\textures\\clothes\\robes.dds", "textures\\clothes\\robes.dds"), ("textures\\clothes\\robes.dds", "textures\\clothes\\robes.dds"), ("textures\\a\\textures\\b.dds", "textures\\a\\textures\\b.dds"), ("textures\\c:\\x\\textures\\gone.dds", "textures\\c:\\x\\textures\\gone.dds"), ("", "")] { let mut t = a.to_string(); at_home(&mut t, there); assert_eq!(t, b); } }
    /// Two gloves far apart come close to each other, and one that goes across the middle stays as it is.
    #[test] fn pair_together() {
        let one = |x: &[f32]| { let mut s = Shape::bare(); s.pos = x.iter().map(|x| [*x, 1.0, 2.0]).collect(); vec![scene::piece(s, None, true)] }; let at = |v: &[Piece]| v.iter().flat_map(|p| &p.shape.pos).map(|p| p[0]).collect::<Vec<_>>();
        let mut v = one(&[-30.0, -20.0, 20.0, 30.0]); together(&mut v); let x = at(&v); assert!((x[2] - x[1] - 1.2).abs() < 1e-3 && (x[3] - x[2] - 10.0).abs() < 1e-3, "{x:?}"); let mut v = one(&[-5.0, -0.1, 0.1, 5.0]); together(&mut v); assert_eq!(at(&v), [-5.0, -0.1, 0.1, 5.0]); let mut v = one(&[3.0, 5.0]); together(&mut v); assert_eq!(at(&v), [3.0, 5.0]);
    }
    #[test] fn other_textures() { let mut b = ids(&[2, 5]); b.extend(b"Cloth"); b.extend(ids(&[7, 3, 9])); let v = swaps(&db(&[]), 0, &b[..b.len() - 4]); assert_eq!(v, [("Cloth".to_string(), k(7), 3)]); assert!(swaps(&db(&[]), 0, &[1]).is_empty()); }
    /// Halfway between two that face different ways it faces the middle, and without a thin version of the same shape nothing changes.
    #[test] fn thin_and_heavy() {
        let shape = |x: f32, n: [f32; 3]| { let mut s = Shape::bare(); s.pos = vec![[x, 0.0, 0.0]]; s.nrm = vec![n]; s.tan = vec![[n[1], n[0], 0.0, -1.0]]; s }; let (heavy, thin) = (shape(4.0, [1.0, 0.0, 0.0]), shape(2.0, [0.0, 1.0, 0.0])); let d = 0.5f32.sqrt();
        for (w, x, n) in [(0.0, 2.0, [0.0, 1.0]), (0.5, 3.0, [d, d]), (1.0, 4.0, [1.0, 0.0])] { let mut s = heavy.clone(); between(&mut s, &thin, w); assert_eq!(s.pos[0][0], x); for k in 0..2 { assert!((s.nrm[0][k] - n[k]).abs() < 1e-6 && (s.tan[0][k] - n[1 - k]).abs() < 1e-6); } assert_eq!(s.tan[0][3], -1.0); }
        let mut s = heavy.clone(); between(&mut s, &Shape::bare(), 0.0); assert_eq!((&s.pos, &s.nrm), (&heavy.pos, &heavy.nrm));
    }
    #[test] fn skin_in_clothes() { for (slots, t, of) in [(TORSO, "a\\femalebody_1.dds", TORSO), (TORSO | HANDS, "a\\femalehands_1.dds", HANDS), (HANDS, "a\\femalebody_1.dds", TORSO), (FEET, "a\\femalebody_1.dds", FEET), (FEET | 1 << 8, "", FEET), (TORSO | FEET, "hands\\femalebody_1.dds", TORSO), (TORSO | FEET, "a\\femalefeet_1.dds", FEET)] { assert_eq!(region(slots, t), of, "{slots} {t}"); } }
    fn at(z: f32) -> Xf { Xf { t: Vec3::new(0.0, 0.0, z), ..Xf::ID } }
    fn mesh() -> Shape { let mut s = Shape::bare(); s.pos = vec![[1.0, 0.0, 10.0]; 3]; s.nrm = vec![[0.0, 0.0, 1.0]; 3]; s.bones = vec!["Hip".into(), "Cape".into()]; s.bone_xf = vec![at(-10.0), at(-99.0)]; s.skin = vec![([1.0, 0.0, 0.0, 0.0], [0; 4]), ([0.5, 0.5, 0.0, 0.0], [0, 1, 0, 0]), ([0.0; 4], [0; 4])]; s }
    /// The hip is 60 up and the head 100: what was at the hip is 40 under the head. A bone the skeleton does not have goes along.
    #[test] fn on_the_skeleton() {
        let bones: HashMap<String, Xf> = [("Hip".to_string(), at(60.0))].into(); let mut s = mesh(); assert!(pose(&mut s, &bones, &[], &at(100.0))); assert_eq!(s.pos, vec![[1.0, 0.0, -40.0]; 3]); assert_eq!(s.nrm, vec![[0.0, 0.0, 1.0]; 3]);
        assert!(!pose(&mut mesh(), &HashMap::new(), &[], &at(100.0))); let mut s = mesh(); s.skin.pop(); assert!(!pose(&mut s, &bones, &[], &at(100.0)));
        // a cape that only hangs on bones of its own
        let own = [Node { name: "Hip".into(), xf: at(70.0) }, Node { name: "Cape".into(), xf: at(159.0) }]; let mut s = mesh(); assert!(pose(&mut s, &HashMap::new(), &own, &at(100.0))); assert_eq!(s.pos, vec![[1.0, 0.0, -30.0]; 3]);
    }
    fn wearing(l: &[(Layer, u32, Kind)]) -> Body {
        let parts: Vec<Part> = l.iter().map(|(layer, slots, kind)| { let mut q = scene::piece(Shape::bare(), None, true); q.kind = *kind; q.shape.name = format!("{layer:?} {slots}"); q.shape.pos = vec![[0.0; 3]; slots.count_ones() as usize]; q.tex[0] = format!("{slots}.dds"); Part { layer: *layer, slots: *slots, of: if *kind == Kind::Skin { 0 } else { slots.trailing_zeros() as usize }, mesh: format!("{slots}.nif"), piece: q } }).collect();
        Body { things: things(&parts, vec![]), covered: parts.iter().any(|p| p.layer == Layer::Clothes && p.slots & TORSO != 0 && p.piece.kind != Kind::Skin), parts, ..Default::default() }
    }
    fn someone() -> Head {
        let mut hair = scene::piece(Shape::bare(), None, true); hair.slot = 3; hair.shape.name = "hair".into(); let h = Head { npc: Npc::default(), race: Race::default(), race_morph: String::new(), exported: true, pieces: vec![hair], skin: None, notes: vec![], morphable: false, weighable: false, match_rms: None, mesh: None, paint: None, skin_ok: true, slots: vec![], keep: vec![], fix: None }; h
    }
    fn shown(b: &Body, hat: bool) -> Option<Vec<String>> {
        b.under(&someone(), hat).map(|h| h.pieces.into_iter().map(|p| p.shape.name).collect())
    }
    const FORE: u32 = 1 << 4;
    #[test] fn what_is_seen() {
        let skin = [(Layer::Skin, TORSO | FORE, Kind::Skin), (Layer::Skin, HANDS, Kind::Skin), (Layer::Skin, FEET, Kind::Skin)]; let hands = format!("Skin {HANDS}");
        let robe = (Layer::Clothes, TORSO, Kind::Plain); let boots = (Layer::Clothes, FEET, Kind::Plain); let hood = (Layer::Headgear, HAIR, Kind::Plain); let (r, b, h) = (format!("Clothes {TORSO}"), format!("Clothes {FEET}"), format!("Headgear {HAIR}"));
        let all = wearing(&[&skin[..], &[robe, boots, hood]].concat()); let s = |v: &[&str]| Some(v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(shown(&all, true), s(&[&hands, &r, &b, &h])); assert_eq!(shown(&all, false), s(&["hair", &hands, &r, &b])); assert!(all.headgear());
        // the files of the body are those of its biggest piece, seen or not
        assert_eq!(all.things, [Thing { name: "Body".into(), mesh: format!("{}.nif", TORSO | FORE), texture: format!("{}.dds", TORSO | FORE) }]);
    }
    /// Without clothes on the torso there is only the head. Boots alone, a hood alone or a shirt that is only skin are not clothes.
    #[test] fn nobody_without_clothes() {
        let skin = (Layer::Skin, TORSO, Kind::Skin); for more in [vec![], vec![(Layer::Clothes, FEET, Kind::Plain)], vec![(Layer::Headgear, HAIR, Kind::Plain)], vec![(Layer::Clothes, TORSO, Kind::Skin)]] { let b = wearing(&[vec![skin], more].concat()); for hat in [false, true] { assert_eq!(shown(&b, hat), None); } } assert_eq!(shown(&wearing(&[]), true), None);
    }
    /// Another face on the same body is the same as making both again.
    #[test] fn another_face() {
        let b = wearing(&[(Layer::Skin, HANDS, Kind::Skin), (Layer::Clothes, TORSO, Kind::Plain), (Layer::Headgear, HAIR, Kind::Plain)]); let names = |h: &Head| h.pieces.iter().map(|p| p.shape.name.clone()).collect::<Vec<_>>(); let mut brow = scene::piece(Shape::bare(), None, true); brow.slot = 6; brow.shape.name = "brow".into();
        let mut other = someone(); other.pieces.insert(0, brow); for hat in [true, false] { let n = b.head(&someone(), hat).unwrap().pieces.len(); let mut h = b.under(&someone(), hat).unwrap(); assert_eq!(b.face(&mut h, n, &other, hat), Some(n + 1)); assert_eq!(names(&h), names(&b.under(&other, hat).unwrap())); assert_eq!(b.face(&mut h, n + 1, &someone(), hat), Some(n)); assert_eq!(names(&h), names(&b.under(&someone(), hat).unwrap())); }
    }
}
