//! The face chosen for a person when several mods have one: what is in effect, the list of choices kept beside the originals, and the look a chosen face starts from.
use crate::{esp::*, face::*, faces::{Source, Version}, save::{same_look, tidy, Store}, scene::base_loc_plain, setup::Game, vfs::Vfs, vortex::{find, real}};
use std::{collections::HashMap, sync::RwLock};

/// Where the untouched face of a person comes from when it is not simply the load order's.
#[derive(Clone, Debug)]
pub enum Base { /// chosen now, waiting for Save
    New(Box<Version>), /// chosen and saved earlier: its look, with mesh and skin among the originals
    Kept(Box<Npc>), /// back to what the load order gives, although the saved mod still has another face
    Order }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum News { /// the mod it came from has another face for them now
    Changed, /// that mod is not switched on any more
    Gone }
#[derive(Clone, Debug)]
pub struct Pick { /// the mod in words, as in `Version::from`
    pub from: String, /// the plugin whose record belongs to the face
    pub plugin: String, pub base: Base, pub news: Option<News> }
impl Pick {
    pub fn new(db: &Db, v: Version) -> Pick { Pick { from: v.from.clone(), plugin: db.plugins[v.loc.plugin as usize].name.clone(), base: Base::New(Box::new(v)), news: None } }
    /// The face a RaceMenu preset makes. It is remembered under the name of the preset file.
    pub fn preset(name: &str, w: crate::preset::Worn) -> Pick { Pick::made(format!("{name}{}", crate::preset::EXT), w) }
    /// A finished face that no mod ships.
    pub fn made(from: String, w: crate::preset::Worn) -> Pick { Pick { from: from.clone(), plugin: String::new(), news: None, base: Base::New(Box::new(Version { from, official: false, source: Source::Made(std::sync::Arc::new(w.made)), loc: w.loc, look: w.look, fit: 1.0, also: vec![], top: false })) } }
    pub fn order() -> Pick { Pick { from: String::new(), plugin: String::new(), base: Base::Order, news: None } }
    /// A mod's face, rather than whatever the load order gives.
    pub fn is_face(&self) -> bool { !matches!(self.base, Base::Order) }
    fn id(&self) -> (u8, &str) { (match self.base { Base::New(_) => 1, Base::Kept(_) => 2, Base::Order => 3 }, &self.from) }
    /// The look as its mod made it.
    pub fn look(&self) -> Option<&Npc> { match &self.base { Base::New(v) => Some(&v.look), Base::Kept(n) => Some(n), Base::Order => None } }
}
#[derive(Default)]
pub struct Chosen { now: RwLock<HashMap<Key, Pick>>, saved: RwLock<HashMap<Key, Pick>> }
impl Store {
    /// The choice in effect, saved or not.
    pub fn pick(&self, k: Key) -> Option<Pick> { self.chosen.now.read().unwrap().get(&k).cloned() }
    pub fn pick_saved(&self, k: Key) -> Option<Pick> { self.chosen.saved.read().unwrap().get(&k).cloned() }
    /// Is a mod's face chosen for them?
    pub fn is_chosen(&self, k: Key) -> bool { self.chosen.now.read().unwrap().get(&k).is_some_and(|p| p.is_face()) }
    /// Is the choice in effect another one than the saved mod has?
    pub fn pick_moved(&self, k: Key) -> bool { let (a, b) = (self.chosen.now.read().unwrap(), self.chosen.saved.read().unwrap()); a.get(&k).map(|p| p.id()) != b.get(&k).map(|p| p.id()) }
    pub fn moved(&self) -> Vec<Key> { let v: Vec<Key> = self.chosen.now.read().unwrap().keys().copied().collect(); v.into_iter().filter(|k| self.pick_moved(*k)).collect() }
    /// Choose a face; `Order` for the load order's. What the saved mod has anyway is not a change.
    pub fn choose(&self, k: Key, p: Pick) -> Option<Pick> {
        let had = self.pick_saved(k); let p = match (&p.base, had) { (Base::New(v), Some(h)) if h.news != Some(News::Changed) && (v.from == h.from || v.also.contains(&h.from)) && self.same_made(v, &h) => Some(h), (Base::Order, None) if self.outdated(k).is_none_or(|s| s.on_new) => None, _ => Some(p) }; self.put_pick(k, p)
    }
    /// A preset can have been saved again in RaceMenu since its face was saved here, and a person whose look was copied can look different by now.
    fn same_made(&self, v: &Version, had: &Pick) -> bool { let Source::Made(m) = &v.source else { return true }; if had.look().is_none_or(|l| l.skin != v.look.skin || !same_look(l, &v.look)) || self.kept(&m.file).is_none_or(|b| Some(b) != m.mesh.read()) { return false; }
        // paint and skin color are only in the picture
        let f = m.file.replace("meshes", "textures").replace("facegeom", "facetint").replace(".nif", ".dds"); self.kept(&f).or_else(|| std::fs::read(real(&self.dir.join(crate::save::os(&f)), self.notes())?).ok()).is_some_and(|b| Some(b) == m.skin.read()) }
    /// Set the choice as it is, for undoing. Gives back what was there.
    pub fn put_pick(&self, k: Key, p: Option<Pick>) -> Option<Pick> { let mut w = self.chosen.now.write().unwrap(); match p { Some(p) => w.insert(k, p), None => w.remove(&k) } }
    /// What Save wrote is in effect now.
    pub(crate) fn picks_saved(&self, keys: impl Iterator<Item = Key>, gone: &[Key]) {
        let (mut a, mut b) = (self.chosen.now.write().unwrap(), self.chosen.saved.write().unwrap());
        for k in keys { match a.get(&k).cloned().filter(|p| p.is_face() && !gone.contains(&k)) { None => { a.remove(&k); b.remove(&k); } Some(mut p) => { if let Base::New(v) = p.base { p = Pick { base: Base::Kept(Box::new(v.look)), news: None, ..p }; } a.insert(k, p.clone()); b.insert(k, p); } } }
    }
    /// The untouched files of a chosen face. None: no choice in effect, or the file is not there.
    pub fn chosen_file(&self, g: &Game, p: &Pick, f: &str) -> Option<Vec<u8>> { match &p.base { Base::New(v) => if f.starts_with("textures") { v.skin(g, self, f) } else { v.source.read(g, f) }, Base::Kept(_) => self.kept(f).or_else(|| if f.starts_with("textures") { std::fs::read(real(&self.dir.join(crate::save::os(f)), self.notes())?).ok() } else { None }), /* a skin nobody painted on is only in the mod itself: they are big */ Base::Order => self.beneath(&g.vfs, f).map(|x| x.0) } }
    /// Read the choices of everyone in our plugin, and see whether the mods they come from still have the same faces.
    pub fn read_picks(&self, vfs: &Vfs, db: &Db) {
        let there = |p: std::path::PathBuf| real(&p, self.notes()); let d = there(self.list_file()).and_then(|p| std::fs::read(p).ok()); let good = self.good_list(); if d.is_none() && good.is_none() { return; } let looks = self.looks(db); let mut m = HashMap::new();
        for mut e in whole(d.as_deref(), good.as_deref()) { let Some(k) = db.plugin_index(&e.who.0).map(|i| Key { plugin: i, id: e.who.1 }) else { continue }; let Some(ours) = looks.get(&k) else { continue }; let f = facegen_paths(db, k).0; if let Some(n) = self.called(&e.from, &f) { e.from = n; }
            let theirs = db.plugin_index(&e.plugin).and_then(|p| db.recs.get(&k)?.1.iter().find(|l| l.plugin == p)).map(|l| { let mut n = npc_from(db, k, *l); tidy(&mut n); n });
            let kept = there(self.look_file(&f)).and_then(|p| std::fs::read_to_string(p).ok()).map(|s| read_look(db, k, ours.female, &s)); let look = kept.clone().or(theirs.clone()).unwrap_or_else(|| ours.clone());
            let news = self.news(vfs, &e.from, &f, kept.as_ref().zip(theirs.as_ref())); m.insert(k, Pick { from: e.from, plugin: e.plugin, base: Base::Kept(Box::new(look)), news }); }
        *self.chosen.now.write().unwrap() = m.clone(); *self.chosen.saved.write().unwrap() = m;
    }
    fn news(&self, vfs: &Vfs, from: &str, f: &str, looks: Option<(&Npc, &Npc)>) -> Option<News> {
        if crate::copy::made(from).is_some() { return None; } // a face made here is finished, whatever happens to the preset or person it is from
        let folder = self.below.iter().filter(|r| self.label(r) == from).find_map(|r| find(r, f, self.notes())).and_then(|p| std::fs::read(p).ok());
        let Some(now) = folder.or_else(|| (0..vfs.archives.len()).rev().filter(|i| crate::faces::stem(vfs, *i) == from).find_map(|i| vfs.archives[i].read(f))) else { return (!self.below.is_empty()).then_some(News::Gone) };
        // other pieces mean another mesh too, so only the rest of the look is compared
        let kept = self.kept(f)?; (kept != now || looks.is_some_and(|(a, b)| !same_look(&Npc { parts: vec![], ..a.clone() }, &Npc { parts: vec![], ..b.clone() }))).then_some(News::Changed)
    }
    fn list_file(&self) -> std::path::PathBuf { self.own().join(FILE) }
    /// The look of a chosen face, beside its mesh in the originals.
    pub(crate) fn look_file(&self, mesh: &str) -> std::path::PathBuf { self.keep(mesh).with_extension("txt") }
    /// The list as it should be on disk for these people, or None when nobody has a chosen face.
    /// `not`: people whose new choice is not saved this time.
    pub(crate) fn list(&self, db: &Db, looks: &HashMap<Key, Npc>, not: &HashMap<Key, String>) -> Option<(std::path::PathBuf, String)> {
        let (now, was) = (self.chosen.now.read().unwrap(), self.chosen.saved.read().unwrap()); let mut v: Vec<Entry> = now.iter().filter(|x| !not.contains_key(x.0)).chain(was.iter().filter(|x| not.contains_key(x.0))).filter(|(_, p)| p.is_face()).filter_map(|(k, p)| Some(Entry { who: (db.plugins.get(k.plugin as usize)?.name.clone(), k.id), from: p.from.clone(), plugin: p.plugin.clone(), name: looks.get(k).map(|n| if n.name.is_empty() { n.edid.clone() } else { n.name.clone() })? })).collect();
        v.sort_by(|a, b| a.name.cmp(&b.name).then(a.who.cmp(&b.who))); (!v.is_empty() || real(&self.list_file(), self.notes()).is_some()).then(|| (self.list_file(), write(&v)))
    }
}
/// The person as the load order has them, with a chosen face's look. Name, race, height, gear and everything else stay.
/// The skin of the body goes with the face, or the neck would not match; a face made for another race does not change the race.
pub fn graft(db: &Db, now: &Npc, face: &Npc) -> Npc {
    let f = face.clone(); let mut n = Npc { parts: f.parts, hair_color: f.hair_color, sliders: f.sliders, presets: f.presets, tints: f.tints, weight: f.weight, qnam: f.qnam, face_tex: f.face_tex, skin: f.skin, ..now.clone() };
    if face.race != now.race { if let (Some(a), Some(b)) = (race(db, face.race), race(db, now.race)) { let (a, b) = (&a.sex[now.female as usize], &b.sex[now.female as usize]);
        // what the face's own race wears by itself has to be named now, and skin layers are numbered differently for each race
        let have: Vec<u32> = n.parts.iter().filter_map(|k| head_part(db, *k)).map(|h| h.kind).collect(); for (_, k) in &a.parts { if head_part(db, *k).is_some_and(|h| h.kind == 0 || !have.contains(&h.kind)) && !n.parts.contains(k) && !b.parts.iter().any(|p| p.1 == *k) { n.parts.push(*k); } }
        let file = |s: &RaceSex, i: u16| s.tints.iter().find(|m| m.index == i).map(|m| m.file.clone()); n.tints.retain(|t| crate::tattoos::added(t.index) || file(a, t.index).is_some() && file(a, t.index) == file(b, t.index)); if !n.hair_color.is_some() { n.hair_color = a.hair_default; } }
        // with a skin that is not made for their race they would have no body
        if n.skin.is_some() && crate::body::bare(db, n.skin, now.race, now.female).is_none() { n.skin = now.skin; } } n
}
/// The person without our edits: the load order's record, wearing the chosen face when there is one.
pub fn untouched(db: &Db, st: &Store, k: Key, p: &Pick) -> Option<Npc> { let n = npc_from(db, k, base_loc_plain(db, st, k)?); Some(match p.look() { Some(f) => graft(db, &n, f), None => n }) }

// ---- the files ----
pub const FILE: &str = "chosen faces.txt";
const HEAD: &str = "# The faces you chose in NPC Studio, one person on each line: the plugin and id of the person | the mod the face is from | the plugin that belongs to it | the person's name.";
#[derive(Clone, Debug, PartialEq)]
pub struct Entry { pub who: (String, u32), pub from: String, pub plugin: String, pub name: String }
pub fn write(v: &[Entry]) -> String {
    let c = |s: &str| s.chars().map(|c| if c.is_control() || c == '|' { ' ' } else { c }).collect::<String>().trim().to_string();
    let mut s = format!("{HEAD}\r\n"); for e in v { s += &format!("{} | {:06X} | {} | {} | {}\r\n", c(&e.who.0), e.who.1, c(&e.from), c(&e.plugin), c(&e.name)); } s
}
/// Lines that make no sense are left out; when someone is listed twice, the last line counts.
pub fn parse(s: &str) -> Vec<Entry> {
    let mut v: Vec<Entry> = vec![];
    for l in s.trim_start_matches('\u{feff}').lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with('#')) { let p: Vec<&str> = l.split('|').map(|x| x.trim()).collect(); let &[who, id, from, plugin, ..] = p.as_slice() else { continue };
        let Some(id) = u32::from_str_radix(id, 16).ok().filter(|i| *i > 0 && *i <= 0xff_ffff) else { continue }; if !who.contains('.') || from.is_empty() { continue; }
        let e = Entry { who: (who.into(), id), from: from.into(), plugin: plugin.into(), name: p[4..].join(" ") }; v.retain(|x| x.who.1 != id || !x.who.0.eq_ignore_ascii_case(who)); v.push(e); } v
}
/// The list as it is on disk. When it is gone or damaged, whoever is missing from it comes from the copy of the last save.
fn whole(now: Option<&[u8]>, good: Option<&[u8]>) -> Vec<Entry> {
    let read = |d: &[u8]| String::from_utf8_lossy(d).split('\0').collect::<Vec<_>>().join("\n"); let s = now.map(read); let fine = s.as_ref().is_some_and(|s| !now.unwrap().contains(&0) && s.trim_start_matches('\u{feff}').trim_start().starts_with('#') && s.lines().map(|l| l.trim()).all(|l| l.is_empty() || l.starts_with('#') || !parse(l).is_empty()));
    let now = s.map(|s| parse(&s)).unwrap_or_default(); if fine { return now; } let mut v = good.map(|g| parse(&read(g))).unwrap_or_default(); v.retain(|x| !now.iter().any(|y| y.who.1 == x.who.1 && y.who.0.eq_ignore_ascii_case(&x.who.0))); v.extend(now); v
}
fn key(db: &Db, s: &str) -> Key { s.trim().rsplit_once('|').and_then(|(p, i)| Some(Key { plugin: db.plugin_index(p.trim())?, id: u32::from_str_radix(i.trim(), 16).ok()? })).unwrap_or(NONE) }
/// A look in words, so that a chosen face can be worked on without the mod it came from.
pub fn write_look(db: &Db, n: &Npc) -> String {
    let k = |k: Key| format!("{}|{:06X}", db.plugins[k.plugin as usize].name, k.id); let nums = |v: &[f32]| v.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(" "); let mut s = "# The chosen face as its mod made it. NPC Studio needs this file.\r\n".to_string(); let mut add = |a: &str, b: String| s += &format!("{a} = {b}\r\n");
    for (a, x) in [("race", n.race), ("hair color", n.hair_color), ("head texture", n.face_tex), ("skin", n.skin)] { if x.is_some() { add(a, k(x)); } } for p in n.parts.iter().filter(|p| p.is_some()) { add("part", k(*p)); }
    add("weight", n.weight.to_string()); if let Some(q) = n.qnam { add("tone", nums(&q)); } if !n.sliders.is_empty() { add("sliders", nums(&n.sliders)); } if let Some(p) = n.presets { add("shapes", p.map(|v| v.to_string()).join(" ")); }
    for t in &n.tints { if let Some(l) = crate::tattoos::line(db, t) { add("tattoo", l); continue; } let c = t.color; add("layer", format!("{} {} {} {} {} {} {}", t.index, c[0], c[1], c[2], c[3], t.value, t.preset)); } s
}
pub fn read_look(db: &Db, k: Key, female: bool, s: &str) -> Npc {
    let mut n = Npc { key: k, female, race: NONE, hair_color: NONE, face_tex: NONE, skin: NONE, template: NONE, weight: 50.0, height: 1.0, ..Default::default() }; let nums = |v: &str| v.split_whitespace().filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<f32>>();
    for (a, b) in s.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=')) { let v = nums(b); match a.trim() {
        "race" => n.race = key(db, b), "hair color" => n.hair_color = key(db, b), "head texture" => n.face_tex = key(db, b), "skin" => n.skin = key(db, b), "part" => { let k = key(db, b); if k != NONE { n.parts.push(k); } }
        "weight" => n.weight = v.first().copied().unwrap_or(50.0), "tone" => if let [r, g, b] = v[..] { n.qnam = Some([r, g, b]) }, "sliders" => n.sliders = v, "shapes" => { let p: Vec<u32> = b.split_whitespace().filter_map(|x| x.parse().ok()).collect(); if let [a, b, c, d] = p[..] { n.presets = Some([a, b, c, d]) } }
        "tattoo" => n.tints.extend(crate::tattoos::tint(db, b)), "layer" => if let [i, r, g, b, a, value, preset] = v[..] { n.tints.push(Tint { index: i as u16, color: [r as u8, g as u8, b as u8, a as u8], value, preset: preset as i16 }) }, _ => {} } } n
}
#[cfg(test)]
mod tests {
    use super::*;
    fn e(p: &str, i: u32, from: &str, plugin: &str, name: &str) -> Entry { Entry { who: (p.into(), i), from: from.into(), plugin: plugin.into(), name: name.into() } }
    #[test] fn list_survives() { let v = vec![e("Skyrim.esm", 0xA2C8E, "Northbourne NPCs of Whiterun Hold", "Northbourne.esp", "Lydia"), e("Dawnguard.esm", 0x2B6C, "Skyrim", "Dawnguard.esm", "Séréna - \"x\""), e("a b.esp", 0x800, "[KS] Faces (v2) = new", "", "")]; assert_eq!(parse(&write(&v)), v); }
    #[test] fn odd_lines() { for l in ["", "# x", "Skyrim.esm", "Skyrim.esm | 0A2C8E", "Skyrim.esm | 0A2C8E | X", "Skyrim.esm | zz | X | Y.esp", "Skyrim | 1 | X | Y.esp", "Skyrim.esm | 0 | X | Y.esp", "Skyrim.esm | 1 |  | Y.esp", "Skyrim.esm | FE000800 | X | Y.esp"] { assert!(parse(l).is_empty(), "{l}"); } }
    #[test] fn by_hand() { assert_eq!(parse("\u{feff}# head\n  skyrim.esm|a2c8e|My Mod|My.esp\n\nnonsense\nSkyrim.esm | 0A2C8E | Other | O.esp | Lydia | x"), vec![e("Skyrim.esm", 0xA2C8E, "Other", "O.esp", "Lydia x")]); }
    #[test] fn bars_and_breaks() { let v = parse(&write(&[e("A.esp", 1, "x|y\nz", "A.esp", "n|m")])); assert_eq!(v, vec![e("A.esp", 1, "x y z", "A.esp", "n m")]); }
    #[test] fn damaged_list() {
        let (a, b, c) = (e("A.esp", 1, "x", "A.esp", "n"), e("B.esp", 2, "y", "B.esp", "m"), e("B.esp", 2, "z", "B.esp", "m")); let good = write(&[a.clone(), b.clone()]); let g = Some(good.as_bytes());
        assert_eq!(whole(Some(write(&[c.clone()]).as_bytes()), g), vec![c.clone()]); assert_eq!(whole(None, g), vec![a.clone(), b.clone()]); assert_eq!(whole(Some(b""), g), vec![a.clone(), b.clone()]); assert_eq!(whole(Some(&[0; 500]), g), vec![a.clone(), b.clone()]);
        let mut cut = write(&[c.clone(), a.clone()]); cut.truncate(cut.find("A.esp |").unwrap() + 9); assert_eq!(whole(Some(cut.as_bytes()), g), vec![a.clone(), c]); assert_eq!(whole(Some(b"\0\0"), None), vec![]);
    }
    #[test] fn look_survives() {
        let mut db = Db::empty(); db.add(&Vfs::default(), "A.esm", Some(b"TES4\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0".to_vec())); let k = |i| Key { plugin: 0, id: i };
        let n = Npc { key: k(1), female: true, race: k(2), hair_color: k(3), face_tex: NONE, skin: k(4), template: NONE, parts: vec![k(5), k(6)], weight: 33.3, height: 1.0, qnam: Some([0.1, 0.2, 0.7]), sliders: vec![0.123456789, -1.0, 0.0], presets: Some([1, u32::MAX, 0, 7]), tints: vec![Tint { index: 9, color: [1, 2, 3, 0], value: 0.55, preset: -1 }], ..Default::default() };
        let b = read_look(&db, k(1), true, &write_look(&db, &n)); assert_eq!((b.race, b.hair_color, b.face_tex, b.skin, &b.parts, b.weight, b.qnam, &b.sliders, b.presets, &b.tints), (n.race, n.hair_color, n.face_tex, n.skin, &n.parts, n.weight, n.qnam, &n.sliders, n.presets, &n.tints));
        let gone = read_look(&db, k(1), true, "part = B.esp|000001\r\npart = A.esm|000005\r\nweight = x"); assert_eq!(gone.parts, vec![k(5)]);
    }
}
