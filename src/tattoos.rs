//! Tattoos and makeup that mods add through RaceMenu. They are in no plugin: a script on a quest hands RaceMenu a name and a picture for each one. That script is only read here, never run.
use crate::{esp::*, face::{race, Npc, Tint, TintMask}, rooted, save::Store, text, vfs::Vfs, vortex::real, Rd};
use std::{collections::{HashMap, HashSet}, path::PathBuf};

/// The first number for a layer that no race has. The game's own count from 0 and never get near it. These numbers are made up anew at every start and are never saved.
pub const FIRST: u16 = 0x8000;
/// A picture with colors of its own that RaceMenu lays over the face, instead of a mask that takes one color. As the kind of a layer.
pub const PICTURE: u16 = 107;
pub fn added(index: u16) -> bool { index >= FIRST }

/// Everything RaceMenu would list for the face, without what cannot be shown: (name, picture, kind).
pub fn find(vfs: &Vfs, db: &Db) -> Vec<TintMask> {
    use rayon::prelude::*; let mut names: Vec<(String, u16)> = db.all(b"QUST").into_par_iter().filter_map(|k| Some(scripts(&db.data(db.winner(k)?.1)).into_iter().map(|s| (s, k.plugin)).collect::<Vec<_>>())).flatten().collect(); names.sort();
    let mut done: HashSet<String> = HashSet::new(); let mut out: Vec<(String, String, u16, u16)> = vec![];
    // a script can get its list from the one it is built on
    while !names.is_empty() { names.retain(|n| done.insert(n.0.clone())); let v: Vec<(Script, u16)> = names.par_iter().filter_map(|n| Some((vfs.read(&format!("scripts\\{}.pex", n.0))?, n.1))).filter_map(|(b, by)| Some((pex(&b)?, by))).collect(); names = v.iter().filter(|s| !s.0.parent.is_empty()).map(|s| (s.0.parent.clone(), s.1)).collect(); names.sort(); out.extend(v.into_iter().flat_map(|(s, by)| s.paints.into_iter().map(move |(n, f, k)| (n, f, k, by)))); }
    // RaceMenu also lists the game's own paints, of every race and both sexes. Each race has its own already.
    if out.is_empty() { return vec![]; } let mut seen: HashSet<String> = db.all(b"RACE").into_iter().filter_map(|k| race(db, k)).flat_map(|r| r.sex.into_iter().flat_map(|s| s.tints).map(|t| t.file)).collect();
    out.retain(|x| seen.insert(x.1.clone())); out.into_par_iter().filter(|x| vfs.source(&x.1).is_some()).collect::<Vec<_>>().into_iter().take((u16::MAX - FIRST) as usize).enumerate().map(|(i, (name, file, kind, by))| TintMask { index: FIRST + i as u16, file, kind, default: NONE, presets: vec![], name, by }).collect()
}
/// Names of the scripts on a quest, in lower case.
fn scripts(d: &[u8]) -> Vec<String> { let mut v = vec![]; if let Some(s) = subs(d).iter().find(|s| &s.0 == b"VMAD") { let _ = script_names(s.1, &mut v); } v }
fn script_names(b: &[u8], out: &mut Vec<String>) -> Option<()> {
    let mut r = Rd::new(b); let ver = r.u16()?; r.skip(2)?; let n = r.u16()?; fn word<'a>(r: &mut Rd<'a>) -> Option<&'a [u8]> { let l = r.u16()? as usize; r.take(l) }
    fn value(r: &mut Rd, t: u8) -> Option<()> { match t { 0 => Some(()), 1 => r.skip(8), 2 => word(r).map(|_| ()), 3 | 4 => r.skip(4), 5 => r.skip(1), 11..=15 => { for _ in 0..r.u32()? { value(r, t - 10)?; } Some(()) } _ => None } }
    for _ in 0..n { out.push(text(word(&mut r)?).replace(':', "\\").to_ascii_lowercase()); if ver >= 4 { r.skip(1)?; } for _ in 0..r.u16()? { word(&mut r)?; let t = r.u8()?; if ver >= 4 { r.skip(1)?; } value(&mut r, t)?; } } Some(())
}

// ---- what is remembered ----
pub const FILE: &str = "tattoos.txt";
const HEAD: &str = "# The RaceMenu tattoos on people in your mod, which a plugin can't name: the plugin and id of the person | color and strength | the picture. NPC Studio needs this file.";
/// A worn tattoo in words. None: it is a layer of the race.
pub fn line(db: &Db, t: &Tint) -> Option<String> { if !added(t.index) { return None; } let m = db.tattoos.get((t.index - FIRST) as usize)?; let c = t.color; Some(format!("{} {} {} {} | {}", c[0], c[1], c[2], t.value, m.file)) }
/// The other way round. None: the mod with this tattoo is off.
pub fn tint(db: &Db, s: &str) -> Option<Tint> {
    let (a, f) = s.split_once('|')?; let v: Vec<f32> = a.split_whitespace().filter_map(|x| x.parse().ok()).collect(); let &[r, g, b, value] = v.as_slice() else { return None }; let f = crate::norm(f.trim()); let m = db.tattoos.iter().find(|m| m.file == f)?;
    value.is_finite().then(|| Tint { index: m.index, color: [r as u8, g as u8, b as u8, 0], value: value.clamp(0.0, 1.0), preset: -1 })
}
/// The look as a plugin can say it.
pub fn without(n: &Npc) -> Npc { let mut n = n.clone(); n.tints.retain(|t| !added(t.index)); n }
fn who(db: &Db, l: &str) -> Option<Key> { let mut p = l.splitn(3, '|'); Some(Key { plugin: db.plugin_index(p.next()?.trim())?, id: u32::from_str_radix(p.next()?.trim(), 16).ok()? }) }
impl Store {
    fn tattoo_lines(&self) -> Option<Vec<String>> { let b = std::fs::read(real(&self.own().join(FILE), self.notes())?).ok()?; Some(text(&b).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()) }
    /// Who wears which, from the last save.
    pub(crate) fn tattooed(&self, db: &Db) -> HashMap<Key, Vec<Tint>> { let mut m: HashMap<Key, Vec<Tint>> = HashMap::new(); for l in self.tattoo_lines().unwrap_or_default() { if let Some((k, t)) = who(db, &l).zip(l.splitn(3, '|').nth(2).and_then(|x| tint(db, x))) { m.entry(k).or_default().push(t); } } m }
    /// The list as it should be on disk, or None when there is nothing to write. Whoever is not in this save keeps their lines, also when the mod with the tattoo is off.
    pub(crate) fn tattoos(&self, db: &Db, looks: &HashMap<Key, Npc>, now: &dyn Fn(Key) -> bool) -> Option<(PathBuf, String)> {
        let old = self.tattoo_lines(); let mut v: Vec<String> = old.iter().flatten().filter(|l| who(db, l).is_none_or(|k| !now(k) && looks.contains_key(&k))).cloned().collect();
        for (k, n) in looks.iter().filter(|x| now(*x.0)) { v.extend(n.tints.iter().filter(|t| t.value > 0.0).filter_map(|t| line(db, t)).map(|l| format!("{} | {:06X} | {l}", db.plugins[k.plugin as usize].name, k.id))); }
        v.sort(); (old.is_some() || !v.is_empty()).then(|| (self.own().join(FILE), std::iter::once(HEAD.to_string()).chain(v).map(|l| l + "\r\n").collect()))
    }
}

// ---- compiled scripts ----
#[derive(Default, Debug, PartialEq)]
struct Script { parent: String, paints: Vec<(String, String, u16)> }
/// The same reader with the byte order of these files.
struct Pex<'a> { r: Rd<'a>, words: Vec<String> }
/// One value in the code.
#[derive(Clone, Debug)]
enum Val { None, Id(u16), Str(String), Int(i32), Other }
impl Pex<'_> {
    fn u8(&mut self) -> Option<u8> { self.r.u8() }
    fn u16(&mut self) -> Option<u16> { self.r.u16().map(|v| v.swap_bytes()) }
    fn u32(&mut self) -> Option<u32> { self.r.u32().map(|v| v.swap_bytes()) }
    fn str(&mut self) -> Option<String> { let n = self.u16()? as usize; self.r.take(n).map(text) }
    fn word(&self, i: u16) -> String { self.words.get(i as usize).cloned().unwrap_or_default() }
    fn val(&mut self) -> Option<Val> { Some(match self.u8()? { 0 => Val::None, 1 => Val::Id(self.u16()?), 2 => { let i = self.u16()?; Val::Str(self.word(i)) } 3 => Val::Int(self.u32()? as i32), 4 => { self.u32()?; Val::Other } 5 => { self.u8()?; Val::Other } _ => return None }) }
    fn function(&mut self, out: &mut Script) -> Option<()> {
        self.r.skip(9)?; for _ in 0..2 { let n = self.u16()? as usize; self.r.skip(n * 4)?; }
        // words that are put together from fixed pieces are followed; lists that are counted up in a loop are not
        let mut known: HashMap<u16, String> = HashMap::new(); let say = |known: &HashMap<u16, String>, v: &Val| match v { Val::Str(s) => Some(s.clone()), Val::Int(i) => Some(i.to_string()), Val::Id(i) => known.get(i).cloned(), _ => None };
        for _ in 0..self.u16()? {
            let op = self.u8()?; let (n, more) = match op { 0 => (0, false), 0x01..=0x09 | 0x0f..=0x13 => (3, false), 0x0a..=0x0e => (2, false), 0x14 | 0x1a => (1, false), 0x15 | 0x16 => (2, false), 0x17 | 0x19 => (3, true), 0x18 => (2, true), 0x1b..=0x1d => (3, false), 0x1e | 0x1f => (2, false), 0x20 | 0x21 => (3, false), 0x22 | 0x23 => (4, false), _ => return None };
            let mut a = vec![]; for _ in 0..n { a.push(self.val()?); } let mut rest = vec![]; if more { let Val::Int(c) = self.val()? else { return None }; for _ in 0..c { rest.push(self.val()?); } }
            let to = |i: usize| match a.get(i) { Some(Val::Id(x)) => Some(*x), _ => None };
            match op {
                0x0d | 0x0e => if let Some(t) = to(0) { match say(&known, &a[1]) { Some(s) => { known.insert(t, s); } None => { known.remove(&t); } } }
                0x1b => if let Some(t) = to(0) { match say(&known, &a[1]).zip(say(&known, &a[2])) { Some((x, y)) => { known.insert(t, x + &y); } None => { known.remove(&t); } } }
                0x17 | 0x18 => { let (name, res) = if op == 0x17 { (0, 2) } else { (0, 1) }; if let Some(t) = to(res) { known.remove(&t); }
                    let Some(kind) = to(name).and_then(|f| match self.word(f).to_ascii_lowercase().as_str() { "addwarpaint" => Some(7), "addfacepaint" => Some(PICTURE), _ => None }) else { continue };
                    if let [n, f, ..] = &rest[..] { if let (Some(n), Some(f)) = (say(&known, n), say(&known, f)) { if f.to_ascii_lowercase().ends_with(".dds") { out.paints.push((n, rooted("textures", &f), kind)); } } } }
                0x01..=0x0c | 0x0f..=0x13 | 0x19 | 0x1c | 0x1e..=0x20 | 0x22 | 0x23 => if let Some(t) = to(if matches!(op, 0x19 | 0x1c) { 2 } else { 0 }) { known.remove(&t); }
                _ => {}
            }
        } Some(())
    }
}
/// Only for the tests with damaged files.
pub fn readable(d: &[u8]) -> bool { let _ = script_names(d, &mut vec![]); pex(d).is_some() }
fn pex(d: &[u8]) -> Option<Script> {
    let mut p = Pex { r: Rd::new(d), words: vec![] }; if p.u32()? != 0xFA57C0DE { return None; } p.r.skip(12)?; for _ in 0..3 { p.str()?; }
    for _ in 0..p.u16()? { let s = p.str()?; p.words.push(s); }
    if p.u8()? != 0 { p.r.skip(8)?; for _ in 0..p.u16()? { p.r.skip(7)?; let n = p.u16()? as usize; p.r.skip(n * 2)?; } }
    let n = p.u16()? as usize; p.r.skip(n * 3)?; let mut out = Script::default();
    for _ in 0..p.u16()? { p.r.skip(6)?; let i = p.u16()?; if out.parent.is_empty() { out.parent = p.word(i).to_ascii_lowercase(); }
        if p.words.iter().any(|w| w.eq_ignore_ascii_case("addwarpaint") || w.eq_ignore_ascii_case("addfacepaint")) { let _ = object(&mut p, &mut out); } break; }
    Some(out)
}
fn object(p: &mut Pex, out: &mut Script) -> Option<()> {
    p.r.skip(8)?; for _ in 0..p.u16()? { p.r.skip(8)?; p.val()?; }
    for _ in 0..p.u16()? { p.r.skip(10)?; let f = p.u8()?; if f & 4 != 0 { p.r.skip(2)?; } else { for b in [1, 2] { if f & b != 0 { p.function(out)?; } } } }
    for _ in 0..p.u16()? { p.r.skip(2)?; for _ in 0..p.u16()? { p.r.skip(2)?; p.function(out)?; } } Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A small compiled script: `code` is one function, with its words by number.
    fn script(words: &[&str], count: u16, code: &[u8], lines: bool) -> Vec<u8> {
        let s = |v: &mut Vec<u8>, w: &str| { v.extend((w.len() as u16).to_be_bytes()); v.extend(w.as_bytes()); }; let mut v = 0xFA57C0DEu32.to_be_bytes().to_vec(); v.extend([0; 12]); for w in ["a.psc", "me", "pc"] { s(&mut v, w); } v.extend((words.len() as u16).to_be_bytes()); for w in words { s(&mut v, w); }
        if lines { v.push(1); v.extend([0; 8]); v.extend([0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 7, 0, 8]); } else { v.push(0); } v.extend([0, 1, 0, 0, 0]); // one user flag
        v.extend([0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 5, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0]); // one object: parent is word 1, one variable, no properties, one state with one function
        v.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]); v.extend(count.to_be_bytes()); v.extend(code); v
    }
    #[test] fn reads_scripts() {
        let w = ["", "RaceMenuBase", "AddWarpaint", "self", "::nonevar", "Rune", "Mods\\Rune.dds", "::temp0", "Mods/Swirl_", "2", ".dds", "AddFacePaint", "AddBodyPaint"]; let id = |i: u8| [1, 0, i]; let st = |i: u8| [2, 0, i];
        let call = |f: u8, a: [u8; 3], b: [u8; 3]| [vec![0x17], id(f).to_vec(), id(3).to_vec(), id(4).to_vec(), vec![3, 0, 0, 0, 2], a.to_vec(), b.to_vec()].concat(); let cat = |a: [u8; 3], b: [u8; 3]| [vec![0x1b], id(7).to_vec(), a.to_vec(), b.to_vec()].concat();
        let code = [call(2, st(5), st(6)), cat(st(8), st(9)), cat(id(7), st(10)), call(11, st(5), id(7)), call(12, st(5), st(6)), call(2, st(5), id(9))].concat();
        for lines in [false, true] { let d = script(&w, 6, &code, lines); let s = pex(&d).unwrap(); assert_eq!(s.parent, "racemenubase"); assert_eq!(s.paints, [("Rune".into(), "textures\\mods\\rune.dds".into(), 7), ("Rune".into(), "textures\\mods\\swirl_2.dds".into(), PICTURE)]); for i in 0..d.len() { let _ = pex(&d[..i]); } }
    }
    #[test] fn finds_scripts() { let w = |s: &str| [&(s.len() as u16).to_le_bytes()[..], s.as_bytes()].concat(); let v = [vec![5, 0, 2, 0, 2, 0], w("One"), vec![0, 2, 0], w("P"), vec![2, 1], w("text"), w("Q"), vec![11, 1, 2, 0, 0, 0], vec![0; 16], w("Two"), vec![0, 0, 0]].concat(); let mut o = vec![]; assert!(script_names(&v, &mut o).is_some()); assert_eq!(o, ["one", "two"]); for i in 0..v.len() { let _ = script_names(&v[..i], &mut vec![]); } }
    #[test] fn worn_ones_are_remembered() {
        let mut db = Db::empty(); let t = |i: u16, f: &str| TintMask { index: FIRST + i, file: f.into(), ..Default::default() }; db.tattoos = std::sync::Arc::new(vec![t(0, "textures\\a.dds"), t(1, "textures\\b c.dds")]);
        let x = Tint { index: FIRST + 1, color: [1, 2, 255, 0], value: 0.35, preset: -1 }; let l = line(&db, &x).unwrap(); db.tattoos = std::sync::Arc::new(vec![t(0, "textures\\b c.dds")]); assert_eq!(tint(&db, &l), Some(Tint { index: FIRST, ..x.clone() })); db.tattoos = Default::default(); assert_eq!(tint(&db, &l), None); assert_eq!(line(&db, &Tint { index: 5, ..x }), None);
    }
}
