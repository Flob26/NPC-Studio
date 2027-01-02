//! Saving: a normal mod folder with one plugin, exported faces and skins, plus untouched copies of whatever was replaced.
use crate::{bc7, dds, esp::*, espw, face::*, nif, nifw::{self, Doc, Part}, scene::{self, Head, Kind}, setup::Game, vfs::Vfs, vortex::{self, real}};
use std::{collections::{BTreeMap, HashMap}, path::{Path, PathBuf}, sync::Arc};

/// What puts mods into the game on this PC.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum By { #[default] Mo2, Vortex, /// something else, or nothing at all
    Other }
#[derive(Clone, Default)]
pub struct Store { pub by: By, pub dir: PathBuf, pub plugin: String, /// true when `dir` is its own mod folder rather than the game's Data
    pub own_folder: bool, /// mod folders that hold faces, highest priority first, without ours; empty when unknown
    pub below: Vec<PathBuf>, /// Vortex's list, when our mod is in its folder of mods
    pub vortex: Option<Arc<crate::vortex::Deployed>>, /// with Vortex, the mods in `below` and which of them wins each face
    pub others: Option<Arc<crate::vortex::Below>>, /// where originals, the list of chosen faces and the last good plugin are; empty: in `NPC Studio` inside `dir`
    pub side: PathBuf, /// people whose face another mod changed after they were edited here
    pub stale: Arc<std::sync::RwLock<HashMap<Key, Stale>>>, /// people who wear the face of a mod the user picked
    pub chosen: Arc<crate::chosen::Chosen>, /// what keeps the saved mod whole
    pub safe: Arc<safe::Safe> }
#[path = "safe.rs"]
pub mod safe;
#[derive(Clone)]
pub struct Stale { /// the record the edit was made on
    pub loc: Loc, /// what brought the newer face
    pub from: String, /// the user chose to go on with the newer face
    pub on_new: bool, pub why: Why }
#[derive(Clone, Copy, PartialEq)]
pub enum Why { /// another mod changed this person after the edit
    Newer, /// taken out of our mod in this session: inside MO2 the file below ours stays hidden until the program is started again
    Removed, /// version 0.4 could save the data of one face with the file of another
    Repair }
/// A trial copy, built with NPCS_TRIAL set, keeps away from everything that belongs to the real one.
const TRIAL: bool = option_env!("NPCS_TRIAL").is_some();
pub const PLUGIN: &str = if TRIAL { "NPC Studio Outfit Test.esp" } else { "NPC Studio.esp" };
pub const MOD: &str = if TRIAL { "NPC Studio Outfit Test" } else { "NPC Studio Output" };
/// The folder for settings.
pub const ROOM: &str = if TRIAL { "NPC Studio Outfit Test" } else { "NPC Studio" };
pub struct Report { /// people whose change could not be saved, and why; they stay as they were
    pub refused: Vec<(Key, String)>, pub people: usize, pub removed: usize, pub first: bool, pub looks: HashMap<Key, Npc>, pub warnings: Vec<String>, /// plugins the saved mod depends on
    pub needs: Vec<String> }

/// What goes into a file: worked out already, or copied from a chosen face when it is written. Skins are big, and a hundred of them do not fit in memory.
enum Data { Here(Vec<u8>), Chosen(crate::chosen::Pick), /// put aside until everyone is done
    Aside(PathBuf) }
/// A folder for finished files once there are too many of them for memory.
struct Aside { dir: PathBuf, n: std::sync::atomic::AtomicUsize, held: std::sync::atomic::AtomicUsize }
impl Aside {
    const ROOM: usize = 300 << 20;
    fn new() -> Aside { static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0); let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Aside { dir: std::env::temp_dir().join(format!("NPC Studio {}-{n}", std::process::id())), n: Default::default(), held: Default::default() } }
    fn keep(&self, b: &[u8]) -> std::io::Result<PathBuf> { std::fs::create_dir_all(&self.dir)?; let p = self.dir.join(self.n.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_string()); std::fs::write(&p, b)?; if std::fs::metadata(&p)?.len() != b.len() as u64 { return Err(std::io::ErrorKind::WriteZero.into()); } Ok(p) }
    /// In memory while there is room, or when it can't be put anywhere else.
    fn data(&self, b: Vec<u8>) -> Data { if self.held.fetch_add(b.len(), std::sync::atomic::Ordering::Relaxed) + b.len() > Self::ROOM { if let Ok(p) = self.keep(&b) { self.held.fetch_sub(b.len(), std::sync::atomic::Ordering::Relaxed); return Data::Aside(p); } } Data::Here(b) }
}
impl Drop for Aside { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }
pub(crate) fn os(p: &str) -> String { if cfg!(windows) { p.into() } else { p.replace('\\', "/") } }
/// The head part a person's record asks for. The game hides pieces of a face file that the record does not name.
fn head_name(db: &Db, n: &Npc) -> Option<String> { let r = race(db, n.race)?; parts(db, n, &r).iter().find(|p| p.kind == 1).map(|p| p.edid.to_ascii_lowercase()) }
/// Names the record asks for against names in the face file: (missing in the file, not in the record).
fn unmatched(db: &Db, n: &Npc, r: &Race, file: &[&str]) -> (Vec<String>, Vec<String>) {
    let want: Vec<String> = parts(db, n, r).into_iter().filter(|p| !p.model.is_empty() && p.model != "meshes\\").map(|p| p.edid).collect();
    (want.iter().filter(|w| !file.iter().any(|f| f.eq_ignore_ascii_case(w))).cloned().collect(), file.iter().filter(|f| !want.iter().any(|w| f.eq_ignore_ascii_case(w))).map(|f| f.to_string()).collect())
}
/// A file below a folder; names match in any case, as on Windows.
pub fn find(root: &Path, f: &str) -> Option<PathBuf> { if cfg!(windows) { return Some(root.join(f)).filter(|p| p.is_file()); } let mut d = root.to_path_buf(); for part in f.split('\\') { d = std::fs::read_dir(&d).ok()?.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?.path(); } d.is_file().then_some(d) }
pub fn find_dir(root: &Path, f: &str) -> Option<PathBuf> { if cfg!(windows) { return Some(root.join(f)).filter(|p| p.is_dir()); } let mut d = root.to_path_buf(); for part in f.split('\\') { d = std::fs::read_dir(&d).ok()?.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?.path(); } d.is_dir().then_some(d) }
impl Store {
    /// The folder for everything that is not part of the mod itself.
    pub fn own(&self) -> PathBuf { if self.side.as_os_str().is_empty() { self.dir.join("NPC Studio") } else { self.side.clone() } }
    pub(crate) fn keep(&self, f: &str) -> PathBuf { self.own().join("originals").join(os(f)) }
    /// The file as it was before we first replaced it.
    pub fn original(&self, g: &Game, k: Key, f: &str) -> Option<Vec<u8>> { if self.dir.as_os_str().is_empty() { return None; } if self.on_new(k) { return self.beneath(&g.vfs, f).map(|x| x.0); } self.kept(f) }
    /// The same, whoever it belongs to.
    pub(crate) fn kept(&self, f: &str) -> Option<Vec<u8>> { std::fs::read(real(&self.keep(f), self.notes())?).ok() }
    /// Is this file in one of the mod folders below ours?
    pub fn in_mod(&self, f: &str) -> bool { if self.others.is_some() { return !self.under(f).is_empty(); } self.below.iter().any(|r| find(r, f).is_some()) }
    fn on_new(&self, k: Key) -> bool { self.stale.read().unwrap().get(&k).is_some_and(|s| s.on_new) }
    pub fn outdated(&self, k: Key) -> Option<Stale> { self.stale.read().unwrap().get(&k).cloned() }
    pub fn to_repair(&self) -> Vec<Key> { self.stale.read().unwrap().iter().filter(|s| s.1.why == Why::Repair).map(|s| *s.0).collect() }
    /// What the game would use if our mod were not there, and where it comes from.
    pub(crate) fn beneath(&self, vfs: &Vfs, f: &str) -> Option<(Vec<u8>, String)> {
        let notes = self.notes(); if let Some(r) = self.alone().then(|| self.loose_below(vfs, f)).flatten() { return std::fs::read(r).ok().map(|b| (b, self.label(Path::new("")))); }
        self.under(f).iter().find_map(|r| vortex::find(r, f, notes).and_then(|p| std::fs::read(p).ok()).map(|b| (b, self.label(r)))).or_else(|| vfs.archives.iter().rev().find_map(|a| a.read(f).map(|b| (b, a.path.file_stem().map(|n| n.to_string_lossy().trim_end_matches(" - Textures").to_string()).unwrap_or_default()))))
    }
    /// Find people whose face was replaced by another mod after they were edited here. Their edit belongs to the older face, so record and mesh of that one are used until the user decides.
    pub fn find_stale(&self, vfs: &Vfs, db: &Db) {
        self.read_picks(vfs, db);
        let mut out = HashMap::new(); if self.below.is_empty() { return; }
        let names = std::cell::OnceCell::new(); let part = |f: &str| names.get_or_init(|| db.all(b"HDPT").into_iter().map(|k| (db.edid(k).to_ascii_lowercase(), k)).collect::<HashMap<String, Key>>()).get(f).and_then(|k| head_part(db, *k));
        let whole = db.plugin_index(&self.plugin).is_none_or(|i| db.plugins[i as usize].missing.is_empty()); // with a needed mod off, nobody's hair can be told for sure
        let swap = |b: &[u8], look: &Npc| whole && nif::parse(b).zip(race(db, look.race)).is_some_and(|(m, r)| scene::swapped(&part, &parts(db, look, &r), &m.shapes.iter().map(|s| s.name.to_ascii_lowercase()).collect()));
        for (k, look) in &self.looks(db) { if self.is_chosen(*k) { continue; } let f = facegen_paths(db, *k).0; let me = db.plugin_index(&self.plugin); let newest = db.recs[k].1.iter().rev().find(|l| Some(l.plugin) != me).copied();
            // saved with the wrong file: our face lacks the head its own data asks for, while the file below has it
            let has = |b: &[u8], h: &str| nif::parse(b).is_some_and(|n| n.shapes.iter().any(|s| s.name.eq_ignore_ascii_case(h))); if let (Some(h), Some(loc), Ok(ours)) = (head_name(db, look), newest, real(&self.dir.join(os(&f)), self.notes()).ok_or(()).and_then(|p| std::fs::read(p).map_err(|_| ()))) { if !has(&ours, &h) { if let Some((_, from)) = self.beneath(vfs, &f).filter(|b| has(&b.0, &h)) { out.insert(*k, Stale { loc, from, on_new: true, why: Why::Repair }); continue; } } else if swap(&ours, look) { if let Some((_, from)) = self.beneath(vfs, &f) { out.insert(*k, Stale { loc, from, on_new: true, why: Why::Repair }); continue; } } }
            let Some(kept) = self.kept(&f) else { continue }; let Some((now, from)) = self.beneath(vfs, &f) else { continue }; if now == kept { continue; }
            // a file straight in the game folder cannot be told apart from ours inside MO2: only trust a copy whose origin is known
            if !self.in_mod(&f) && !vfs.archives.iter().any(|a| a.read(&f).is_some_and(|b| b == kept)) { continue; }
            let Some(m) = nif::parse(&kept) else { continue }; let worn: std::collections::BTreeSet<String> = m.shapes.iter().map(|s| s.name.to_ascii_lowercase()).collect(); let me = db.plugin_index(&self.plugin); let mut best: Option<(f32, Loc)> = None;
            for l in db.recs[k].1.iter().rev().filter(|l| Some(l.plugin) != me) { let n = npc_from(db, *k, *l); let Some(r) = race(db, n.race) else { continue }; let has: std::collections::BTreeSet<String> = parts(db, &n, &r).iter().filter(|p| !p.model.is_empty() && p.model != "meshes\\").map(|p| p.edid.to_ascii_lowercase()).collect(); let fit = worn.intersection(&has).count() as f32 / worn.union(&has).count().max(1) as f32; if best.is_none_or(|b| fit > b.0) { best = Some((fit, *l)); } }
            // the mod of the older face is gone: no data fits that file any more, so only the face that is there now can be the ground
            let bad = |b: &[u8], l: Loc| nif::parse(b).is_some_and(|m| { let n = npc_from(db, *k, l); race(db, n.race).is_some_and(|r| scene::swapped(&part, &parts(db, &n, &r), &m.shapes.iter().map(|s| s.name.to_ascii_lowercase()).collect())) });
            if let Some((_, loc)) = best { let on_new = bad(&kept, loc); out.insert(*k, Stale { loc, from, on_new, why: Why::Newer }); } }
        *self.stale.write().unwrap() = out;
    }
    pub fn use_new(&self, k: Key, on: bool) { if let Some(s) = self.stale.write().unwrap().get_mut(&k) { s.on_new = on; } }
    /// Everyone already in our plugin.
    pub fn looks(&self, db: &Db) -> HashMap<Key, Npc> { let Some(me) = db.plugin_index(&self.plugin) else { return HashMap::new() }; let tattoos = self.tattooed(db); db.recs.iter().filter(|(_, r)| &r.0 == b"NPC_").filter_map(|(k, r)| r.1.iter().find(|l| l.plugin == me).map(|l| { let mut n = npc_from(db, *k, *l); tidy(&mut n); (*k, n) })).map(|(k, mut n)| { n.tints.extend(tattoos.get(&k).into_iter().flatten().cloned()); (k, n) }).collect() }
}
/// Unused values are stored as huge numbers; show and compare them as zero.
pub fn tidy(n: &mut Npc) { if !n.sliders.is_empty() { n.sliders.resize(19, 0.0); for s in &mut n.sliders { if !s.is_finite() || s.abs() > 1e6 { *s = 0.0; } } } }
pub fn same_look(a: &Npc, b: &Npc) -> bool {
    let s = |n: &Npc, i: usize| n.sliders.get(i).copied().filter(|v| v.is_finite() && v.abs() < 1e6).unwrap_or(0.0); let p = |n: &Npc, i: usize| n.presets.map(|p| p[i]).filter(|v| *v != u32::MAX).unwrap_or(0);
    let t = |n: &Npc| { let mut v: Vec<(u16, [u8; 3], i32)> = n.tints.iter().filter(|t| t.value > 0.0).map(|t| (t.index, [t.color[0], t.color[1], t.color[2]], (t.value * 100.0).round() as i32)).collect(); v.sort(); v }; let k = |n: &Npc| { let mut v = n.parts.clone(); v.sort(); v };
    (0..18).all(|i| (s(a, i) - s(b, i)).abs() < 1e-4) && [0, 2, 3].iter().all(|i| p(a, *i) == p(b, *i)) && t(a) == t(b) && k(a) == k(b) && a.hair_color == b.hair_color && (a.weight - b.weight).abs() < 1e-3 && a.wear == b.wear
}
/// The same without the clothes, which are not in the files of the face.
fn same_face(a: &Npc, b: &Npc) -> bool { same_look(a, &Npc { wear: a.wear.clone(), ..b.clone() }) }
/// The exported face mesh for an edited head.
pub fn mesh(g: &Game, o: &Head, h: &Head, tint_path: Option<&str>) -> Result<Vec<u8>, String> {
    let base = match &o.mesh { Some(m) if o.exported => Some(Doc::parse(m).ok_or("The original face is in an old format and cannot be saved.")?), _ => None };
    let mut docs: HashMap<String, Arc<Doc>> = HashMap::new(); let mut plan: Vec<(Option<Arc<Doc>>, usize, usize)> = vec![]; let mut nth: HashMap<Key, usize> = HashMap::new();
    let bs = base.as_ref().map(|b| b.shapes()).unwrap_or_default();
    for (i, p) in h.pieces.iter().enumerate() {
        if !p.new { plan.push((None, *bs.get(p.shape.index).ok_or("The original face changed on disk.")?, i)); continue; }
        let q = p.part.as_ref().ok_or("A new part has no record.")?; if !docs.contains_key(&q.model) { let d = g.vfs.read(&q.model).and_then(|d| Doc::parse(&d)).ok_or_else(|| format!("{} uses an old mesh format.", q.edid))?; docs.insert(q.model.clone(), Arc::new(d)); }
        let d = docs[&q.model].clone(); let n = nth.entry(q.key).or_default(); let s = *d.shapes().get(*n).ok_or("A part is missing a shape.")?; *n += 1; plan.push((Some(d), s, i));
    }
    let recolored = h.npc.hair_color != o.npc.hair_color; let toned = skin_tint(&h.npc, &o.race) != skin_tint(&o.npc, &o.race);
    let parts: Vec<Part> = plan.iter().map(|(d, s, i)| { let p = &h.pieces[*i];
        let mut tex = if p.new { scene::part_textures(&g.db, &h.npc, p.part.as_ref().unwrap()) } else { vec![] }; tex.extend(p.over.iter().cloned()); if p.kind == Kind::Face { if let Some(t) = tint_path { tex.push((6, t.to_string())); } }
        Part { src: d.as_deref().or(base.as_ref()).unwrap(), shape: *s, name: p.shape.name.clone(), pos: &p.shape.pos, tex: (!tex.is_empty()).then_some(tex), fresh: p.new, tint: ((p.kind == Kind::Hair && (p.new || recolored)) || (p.kind == Kind::Skin && (p.new || toned))).then_some(p.tint) } }).collect();
    let id = facegen_paths(&g.db, h.npc.key).0; let out = nifw::assemble(&id[id.rfind('\\').map(|i| i + 1).unwrap_or(0)..].to_ascii_uppercase(), &parts)?;
    // read it back the way the game's files are read
    let back = nif::parse(&out).ok_or("The new face could not be read back.")?; if back.shapes.len() != h.pieces.len() { return Err("The new face lost a part.".into()); }
    for (a, b) in back.shapes.iter().zip(&h.pieces) { if a.pos != b.shape.pos || a.uv.len() != b.shape.uv.len() || a.tris.len() != b.shape.tris.len() || a.name != b.shape.name { return Err(format!("{} did not save correctly.", b.shape.name)); } }
    Ok(out)
}
fn who(n: &Npc) -> &str { if n.name.is_empty() { &n.edid } else { &n.name } }
fn and(v: &[&str]) -> String { match v { [] => "a mod".into(), [a] => a.to_string(), [a @ .., b] => format!("{} and {b}", a.join(", ")) } }
/// Someone who wears parts or clothes from a switched-off mod, without them. The kinds that nothing was put in place of come from `base`, the person without our edits.
pub fn without_missing(db: &Db, base: &Npc, n: &Npc) -> (Npc, bool) {
    let mut m = n.clone(); m.parts.retain(|k| *k != NONE); if !m.hair_color.is_some() { m.hair_color = base.hair_color; } if m.wear.iter().flatten().any(|k| db.winner(*k).is_none_or(|x| &x.0 != b"ARMO")) { m.wear = base.wear.clone(); } if m.parts.len() == n.parts.len() { return (m, false); } let kind = |k: &Key| head_part(db, *k).map(|h| h.kind); let have: Vec<u32> = m.parts.iter().filter_map(kind).collect(); let mut gap = false;
    for k in &base.parts { if kind(k).is_some_and(|x| x != 0 && !have.contains(&x)) { m.parts.push(*k); gap = true; } } (m, gap)
}
/// Who in our mod wears something from a switched-off mod, and how many people were added by one.
pub fn torn(g: &Game, st: &Store) -> (Vec<Key>, usize) {
    let mut lost = Default::default(); let v = std::fs::read(st.dir.join(&st.plugin)).ok().and_then(|b| espw::read(&b)).map(|o| o.recs(&g.db, &mut lost)).unwrap_or_default(); let n = v.iter().filter(|r| lost.name(r.key).is_some()).count(); (v.iter().filter(|r| lost.name(r.key).is_none() && r.off_look()).map(|r| r.key).collect(), n)
}
/// The record as it goes into our plugin: the one that wins in the load order, with this look on top.
fn record(db: &Db, st: &Store, k: Key, n: &mut Npc) -> Result<espw::Rec, String> {
    let l = scene::carried(db, st, k).ok_or("this person is not in your load order any more")?; if db.flags(l) & 0x20 != 0 { return Err(format!("{} takes this person out of the game", db.plugins[l.plugin as usize].name)); }
    let base = npc_from(db, k, l); let r = race(db, n.race).ok_or("the race is missing from your load order")?; let own = scene::base_npc(db, st, k).unwrap_or_else(|| base.clone()); n.qnam = if skin_color(n, &r) != skin_color(&own, &r) { skin_color(n, &r).or(own.qnam) } else { own.qnam }; n.face_tex = own.face_tex; n.skin = own.skin;
    if let Some(w) = &n.wear { if crate::wear::borrows(&base) { return Err("they share their clothes with somebody else, so they can't have their own. Reset their outfit".into()); } if w.iter().any(|k| db.winner(*k).is_none_or(|x| &x.0 != b"ARMO")) { return Err("the mod of the clothes you picked is switched off. Switch it on again, or pick other clothes".into()); } }
    let mut rec = espw::carry(db, k, l).map_err(|e| format!("the data from {} can't be used ({e})", db.plugins[l.plugin as usize].name))?; rec.restyle(n, &base); Ok(rec)
}
fn named(refused: HashMap<Key, String>, edits: &HashMap<Key, Npc>) -> Vec<(Key, String)> { let mut v: Vec<(Key, String)> = refused.into_iter().map(|(k, e)| (k, format!("{}: {e}", who(&edits[&k])))).collect(); v.sort_by(|a, b| a.1.cmp(&b.1)); v }
/// What one person adds to a save.
struct One { files: Vec<(String, Data)>, keeps: Vec<(String, Data)>, /// kept files of a face that is not theirs any more
    lose: Vec<String>, drop: Vec<String>, back: bool }
fn one(g: &Game, c: &Cache, st: &Store, aside: &Aside, k: Key, n: &mut Npc, had: bool) -> Result<One, String> {
    let db = &g.db; let mut a = One { files: vec![], keeps: vec![], lose: vec![], drop: vec![], back: false }; let pick = st.pick(k); let face = pick.as_ref().filter(|p| p.is_face()); let there = |f: &str| pick.as_ref().and_then(|p| st.chosen_file(g, p, f)).is_some();
    let o = scene::load(g, c, st, k, true).ok_or("the files of this face are missing or damaged. Reinstall the mod it comes from, or choose another face")?; let (mp, tp) = facegen_paths(db, k);
    { let (m, gap) = without_missing(db, &o.npc, n); if gap { let off = db.plugin_index(&st.plugin).map(|i| db.plugins[i as usize].missing.clone()).unwrap_or_default(); return Err(format!("this person wears parts from {}, which is switched off. Switch it on again and start NPC Studio again, or give them other parts", and(&off.iter().map(|s| s.as_str()).collect::<Vec<_>>()))); } *n = Npc { wear: n.wear.clone(), ..m }; }
    if same_look(&o.npc, n) && o.fix.is_none() && face.is_none() { a.back = true; if had { a.drop.extend([mp, tp]); } return Ok(a); }
    let h = scene::dress(g, c, &o, n, None); let lost = scene::missing(g, &o, &h);
    if !lost.is_empty() { return Err(format!("the files for {} are missing from your load order", lost.join(", "))); }
    // the record and the face file must name the same pieces, or the game leaves them out
    let names = |h: &Head| -> Vec<String> { h.pieces.iter().map(|p| p.shape.name.clone()).collect() }; let (was, is) = (names(&o), names(&h)); fn refs(v: &[String]) -> Vec<&str> { v.iter().map(|s| s.as_str()).collect() }
    let (x, y) = (unmatched(db, &o.npc, &o.race, &refs(&was)), unmatched(db, n, &o.race, &refs(&is))); if let Some(x) = y.0.iter().find(|v| !x.0.contains(v)).or(y.1.iter().find(|v| !x.1.contains(v))) { return Err(format!("{x} would not show in game, because the face file and the plugin don't match")); }
    if let Some(x) = head_name(db, n).filter(|x| !is.iter().any(|s| s.eq_ignore_ascii_case(x))) { return Err(format!("the head {x} is missing from your load order, so the face would not show in game. Reset this person, or reinstall the mod that changes them")); }
    let mixed = |names: &[String]| scene::swapped(&|f| g.parts_by_name.get(f).and_then(|k| head_part(db, *k)), &parts(db, n, &o.race), &names.iter().map(|s| s.to_ascii_lowercase()).collect()); if mixed(&is) { return Err("the face file has other hair, eyes or brows than the plugin asks for, so they would be missing in game. Choose another face, or reinstall the mod that changes this person".into()); }
    let skin = !{ let mut m = o.npc.clone(); m.tints = n.tints.clone(); same_look(&m, &o.npc) };
    // keep what is there now, the first time only
    if let Some(p) = pick.as_ref().filter(|_| st.pick_moved(k)) { for f in [&mp, &tp] { if there(f) { if *f == mp || !p.is_face() { a.keeps.push((f.clone(), Data::Chosen(p.clone()))); } } else { a.lose.push(f.clone()); } } } else if st.on_new(k) { for f in [&mp, &tp] { if let Some(b) = st.original(g, k, f) { a.keeps.push((f.clone(), aside.data(b))); } } } else if !had { for f in [&mp, &tp] { if st.original(g, k, f).is_none() { if let Some(b) = g.vfs.read(f) { a.keeps.push((f.clone(), aside.data(b))); } } } }
    // a chosen face always brings its own skin: the one in the load order can be another mod's
    // Vortex installed our mod again, and the skin that came with a chosen face was only there: the mod it is from has it too
    let again = face.filter(|p| st.vortex.is_some() && !skin && matches!(p.base, crate::chosen::Base::Kept(_)) && !there(&tp)).and_then(|p| crate::faces::versions(g, st, k).into_iter().find(|v| v.from == p.from)).map(|v| crate::chosen::Pick::new(db, v)).filter(|p| st.chosen_file(g, p, &tp).is_some());
    let own = again.as_ref().or(face.filter(|_| !skin && there(&tp))); let paint = own.is_none() && (skin || !o.exported || face.is_some());
    if let Some(p) = face { if own.is_some() { a.lose.push(tp.clone()); } else if there(&tp) && (st.pick_moved(k) || !st.keep(&tp).is_file()) { a.keeps.push((tp.clone(), Data::Chosen(p.clone()))); } }
    a.files.push((mp, match face.filter(|_| !paint && same_face(&o.npc, n)) { Some(p) => Data::Chosen(p.clone()), None => aside.data(mesh(g, &o, &h, paint.then_some(tp.as_str()))?) }));
    if let Some(p) = own { a.files.push((tp, Data::Chosen(p.clone()))); } else if paint {
        let s = tint_size(g, c, n, &o.race).max(o.paint.as_ref().map(|p| p.w.max(p.h).min(2048)).unwrap_or(0)).next_power_of_two(); let px = rgba(&scene::paint(g, c, &o, n, s)); let d = bc7::dds(s, &px);
        let i = dds::parse(&d).and_then(|d| d.decode()).ok_or("the new skin could not be read back")?; let e = (i.px.iter().zip(&px).map(|(a, b)| (*a as f64 - *b as f64).powi(2)).sum::<f64>() / px.len() as f64).sqrt(); if e > 3.0 { return Err("the skin texture did not save correctly".into()); }
        a.files.push((tp, aside.data(d)));
    } else { a.drop.push(tp); }
    record(db, st, k, &mut n.clone())?; Ok(a)
}
/// `edits` replaces or adds looks; anyone whose look equals their original is taken out of the mod. Someone who can't be saved stays as they were and does not hold up the others.
pub fn save(g: &Game, c: &Cache, st: &Store, saved: &HashMap<Key, Npc>, edits: &HashMap<Key, Npc>, step: &(dyn Fn(usize, usize) + Sync)) -> Result<Report, String> {
    let db = &g.db; let disk = st.on_disk()?; let mut all = edits.clone(); for k in st.moved() { if let Some(n) = scene::base_npc(db, st, k).filter(|_| !all.contains_key(&k)) { all.insert(k, n); } } if st.vortex.is_some() { let v: Vec<(&Key, &Npc)> = saved.iter().collect(); let f: Vec<_> = v.iter().map(|x| facegen_paths(db, *x.0)).collect(); for ((k, n), _) in v.into_iter().zip(st.gone(&f)).filter(|x| x.1) { all.entry(*k).or_insert_with(|| n.clone()); } } // whoever lost their face files gets them again
    let mut edits = all; // a choice of face is saved even if nobody listed it
    let aside = Aside::new(); let mut warnings = vec![]; let first = !st.real(&st.dir.join(&st.plugin)).exists(); let done = std::sync::atomic::AtomicUsize::new(0); let total = edits.len(); step(0, total);
    // what our plugin says about everyone now. People who need a switched-off mod can't be read in full, so their records are taken over as they are
    let mut lost = espw::Lost::default(); let old: Vec<espw::Rec> = disk.as_deref().and_then(espw::read).map(|o| o.recs(db, &mut lost)).unwrap_or_default(); let (mut as_is, mut strangers): (HashMap<Key, espw::Rec>, Vec<espw::Rec>) = Default::default(); let mut left: Vec<(String, u32)> = vec![];
    let had: HashMap<Key, u32> = old.iter().filter_map(|r| Some((r.key, r.outfit()?))).collect(); // their outfits keep their numbers
    for r in old { match lost.name(r.key) { None => { as_is.insert(r.key, r); } Some(p) if st.safe.is_without(p) => left.push((p.into(), r.key.id)), Some(_) => strangers.push(r) } }
    // everyone is worked out on their own, several at a time; what comes out does not depend on the order
    let mut keys: Vec<Key> = edits.keys().copied().collect(); keys.sort(); use rayon::prelude::*;
    let made: Vec<(Key, Npc, Result<One, String>)> = keys.par_iter().map(|k| { let mut n = edits[k].clone(); let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(g, c, st, &aside, *k, &mut n, saved.contains_key(k)))).unwrap_or_else(|_| Err("something unexpected went wrong; details are in NPC Studio log.txt".into())); step(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1, total); (*k, n, r) }).collect();
    let mut refused: HashMap<Key, String> = HashMap::new(); let mut good: BTreeMap<Key, One> = BTreeMap::new(); for (k, n, r) in made { match r { Ok(a) => { edits.insert(k, n); good.insert(k, a); } Err(e) => { refused.insert(k, e); } } }
    // put it together and check it, without whoever makes it fail
    let (raw, needs, looks) = loop {
        if !refused.is_empty() && good.is_empty() && !st.safe.asked() { return Ok(Report { refused: named(refused, &edits), people: saved.len(), removed: 0, first, looks: saved.clone(), warnings, needs: disk.as_deref().and_then(espw::read).map(|o| o.masters).unwrap_or_default() }); }
        let mut looks = saved.clone(); for (k, a) in &good { if a.back { looks.remove(k); } else { looks.insert(*k, edits[k].clone()); } }
        let mut recs: Vec<espw::Rec> = vec![]; let mut same: HashMap<Key, espw::Rec> = HashMap::new(); let mut gone = vec![]; let mut bad: Option<(Key, String)> = None; let mut order: Vec<Key> = looks.keys().copied().collect(); order.sort_by_key(|k| (good.contains_key(k), *k)); let mut used: std::collections::BTreeSet<u16> = strangers.iter().flat_map(|r| r.needs()).collect();
        for k in order {
            let mine = good.contains_key(&k); let keep = as_is.get(&k).filter(|r| !mine && (refused.contains_key(&k) || r.off_look())); let r = match keep { Some(r) => { same.insert(k, r.clone()); r.clone() } None => match record(db, st, k, looks.get_mut(&k).unwrap()) { Ok(r) => r, Err(e) if mine => { bad = Some((k, e)); break; }
                Err(_) if as_is.contains_key(&k) => { let r = as_is[&k].clone(); same.insert(k, r.clone()); r } Err(_) => { gone.push(k); continue; } } };
            let more: std::collections::BTreeSet<u16> = used.union(&r.needs()).copied().collect(); if more.len() > espw::MOST { if mine { bad = Some((k, format!("one plugin can use parts and people from {} mods at most, and yours is at that limit", espw::MOST))); break; } return Err(format!("Your mod needs more than {} other mods, and one plugin can't do that", espw::MOST)); } used = more; recs.push(r);
        }
        if let Some((k, e)) = bad { good.remove(&k); refused.insert(k, e); continue; }
        for k in gone { let n = looks.remove(&k); warnings.push(format!("{} is no longer in your load order, so their look was left out.", n.map(|n| who(&n).to_string()).unwrap_or_else(|| db.label(k)))); }
        recs.extend(strangers.iter().cloned()); espw::number(&mut recs, &had)?; let raw = espw::plugin(db, &lost, &recs, "NPC Studio", "Faces edited with NPC Studio")?; same.extend(strangers.iter().map(|r| (r.key, r.clone())));
        match check(db, st, &raw, &looks, &same, &lost) { Ok(n) => break (raw, n, looks), Err((Some(k), e)) if good.contains_key(&k) => { good.remove(&k); refused.insert(k, e); } Err((k, e)) => return Err(match k.and_then(|k| looks.get(&k)) { Some(n) => format!("{}: {e}. Nothing was saved", who(n)), None => format!("{e}. Nothing was saved") }) }
    };
    // everything is built and checked; only now touch the mod
    fn get<'a>(g: &Game, st: &Store, f: &str, d: &'a Data) -> Result<std::borrow::Cow<'a, [u8]>, String> { match d { Data::Here(b) => Ok(b.as_slice().into()), Data::Aside(p) => std::fs::read(p).map(|b| b.into()).map_err(|e| format!("{f} could not be read back: {e}")), Data::Chosen(p) => st.chosen_file(g, p, f).map(|b| b.into()).ok_or(format!("{f} could not be read from {}", p.from)) } }
    let mut plan: Vec<(PathBuf, safe::Do)> = vec![]; let put = |p: PathBuf, f: &'_ str, d| -> (PathBuf, safe::Do) { let f = f.to_string(); (p, safe::Do::Write(Box::new(move || get(g, st, &f, d)))) }; let removed: Vec<Key> = good.iter().filter(|(k, a)| a.back && saved.contains_key(k)).map(|x| *x.0).collect(); let raw = &raw;
    for a in good.values() { for (f, d) in &a.keeps { plan.push(put(st.keep(f), f, d)); } }
    for a in good.values() { for (f, d) in &a.files { plan.push(put(st.dir.join(os(f)), f, d)); } }
    for k in good.keys().filter(|k| st.pick_moved(**k)) { let p = st.look_file(&facegen_paths(db, *k).0); plan.push((p, match st.pick(*k).as_ref().and_then(|p| p.look()) { Some(n) => { let s = crate::chosen::write_look(db, n); safe::Do::Write(Box::new(move || Ok(s.clone().into_bytes().into()))) } None => safe::Do::Remove })); }
    if let Some((p, s)) = st.below_list(db, &looks) { plan.push((p, safe::Do::Write(Box::new(move || Ok(s.clone().into_bytes().into()))))); }
    if st.vortex.is_some() { // the copies for bad days belong to the save: an old one beside an empty mod would bring back people who were taken out
        plan.push((st.good(&st.plugin), safe::Do::Write(Box::new(move || Ok(raw.into()))))); if let Some((_, s)) = st.list(db, &looks, &refused) { plan.push((st.good(crate::chosen::FILE), safe::Do::Write(Box::new(move || Ok(s.clone().into_bytes().into()))))); }
        let (was, off) = (st.skins(), strangers.iter().filter_map(|r| Some(crate::face::facegen_names(lost.name(r.key)?, r.key.id).1)).collect::<Vec<_>>()); let there = |t: &String| was.contains(t) || st.real(&st.dir.join(os(t))).is_file();
        let mut v: Vec<String> = looks.keys().filter_map(|k| { let t = facegen_paths(db, *k).1; match good.get(k) { Some(a) => a.files.iter().any(|f| f.0 == t), None => there(&t) }.then_some(t) }).chain(off.into_iter().filter(there)).collect(); v.sort();
        let s = format!("# The skins NPC Studio made for your mod. It uses this list to see whether one is gone.\r\n{}", v.iter().map(|t| format!("{t}\r\n")).collect::<String>()); plan.push((st.own().join(SKINS), safe::Do::Write(Box::new(move || Ok(s.clone().into_bytes().into())))));
    }
    if let Some((p, s)) = st.tattoos(db, &looks, &|k| good.contains_key(&k)) { plan.push((p, safe::Do::Write(Box::new(move || Ok(s.clone().into_bytes().into()))))); }
    if let Some((p, s)) = st.list(db, &looks, &refused) { plan.push((p, safe::Do::Write(Box::new(move || Ok(s.clone().into_bytes().into()))))); }
    plan.push((st.dir.join(&st.plugin), safe::Do::Write(Box::new(move || Ok(raw.into())))));
    for a in good.values() { for f in &a.drop { plan.push((st.dir.join(os(f)), safe::Do::Withdraw(Some(st.keep(f))))); } }
    for a in good.values() { for f in &a.lose { plan.push((st.keep(f), safe::Do::Remove)); } }
    if st.own_folder { for (p, i) in &left { let (a, b) = crate::face::facegen_names(p, *i); for f in [&a, &b] { plan.push((st.dir.join(os(f)), safe::Do::Remove)); plan.push((st.keep(f), safe::Do::Remove)); } plan.push((st.look_file(&a), safe::Do::Remove)); }
        for k in &removed { let (a, b) = facegen_paths(db, *k); plan.push((st.look_file(&a), safe::Do::Remove)); for f in [a, b] { plan.push((st.keep(&f), safe::Do::Remove)); } } }
    warnings.extend(safe::all_or_nothing(st, plan)?); st.saved(raw);
    let done: Vec<Key> = good.keys().copied().collect(); { let mut w = st.stale.write().unwrap(); w.retain(|k, s| !((s.on_new || st.pick(*k).is_some()) && good.contains_key(k))); if !st.below.is_empty() { for k in &removed { if let Some(l) = scene::base_loc_plain(db, st, *k) { w.insert(*k, Stale { loc: l, from: String::new(), on_new: true, why: Why::Removed }); } } } }
    let gone: Vec<Key> = done.iter().filter(|k| !looks.contains_key(k)).copied().collect(); st.picks_saved(done.iter().copied(), &gone); 
    Ok(Report { refused: named(refused, &edits), people: looks.len(), removed: removed.len(), first, looks, warnings, needs })
}
/// Read the saved mod back from disk: the plugin and every face. Returns the plugins it needs, and those it needs that are not switched on.
pub fn verify(g: &Game, st: &Store, looks: &HashMap<Key, Npc>) -> Result<(Vec<String>, Vec<String>), String> {
    let p = st.real(&st.dir.join(&st.plugin)); let raw = std::fs::read(&p).map_err(|e| format!("{} could not be opened: {e}.", p.display()))?; if espw::read(&raw).is_none() { return Err(format!("{} is damaged.", p.display())); } let r = read_back(&g.db, st, &raw, looks, None).map_err(|(k, e)| match k.and_then(|k| looks.get(&k)) { Some(n) => format!("{}: {e}.", who(n)), None => format!("{e}.") })?;
    use rayon::prelude::*;
    looks.par_iter().try_for_each(|(k, n)| { let who = who(n); let f = st.real(&st.dir.join(os(&facegen_paths(&g.db, *k).0))); std::fs::read(&f).ok().and_then(|b| nif::parse(&b)).filter(|m| !m.shapes.is_empty()).ok_or(format!("the face file of {who} is missing or damaged.")).and_then(|m| match head_name(&g.db, n) { Some(h) if !m.shapes.iter().any(|s| s.name.eq_ignore_ascii_case(&h)) => Err(format!("the face file and the plugin don't match for {who}, so the face would be missing in game.")), _ if r.1.is_empty() && race(&g.db, n.race).is_some_and(|r| scene::swapped(&|f| g.parts_by_name.get(f).and_then(|k| head_part(&g.db, *k)), &parts(&g.db, n, &r), &m.shapes.iter().map(|s| s.name.to_ascii_lowercase()).collect())) => Err(format!("the face file and the plugin don't match for {who}, so hair, eyes or brows would be missing in game.")), _ => Ok(()) }) })?; Ok(r)
}
/// Everything about a person that is not their look, compared between our plugin and the record it should come from. None: one of them can't be read in full.
fn same_rest(db: &Db, st: &Store, d: &Db, me: u16, k: Key) -> Option<bool> {
    const LOOK: [&str; 10] = ["PNAM", "HCLF", "QNAM", "NAM9", "NAMA", "TINI", "TINC", "TINV", "TIAS", "NAM7"]; let mine = d.recs.get(&k)?.1.iter().find(|l| l.plugin == me)?; let old = scene::carried(db, st, k)?; let chosen = st.is_chosen(k) || st.outdated(k).is_some(); let dressed = npc_from(d, k, *mine).wear.is_some();
    let f = |v: Vec<(String, Vec<u8>, Vec<Key>)>| v.into_iter().filter(|x| !LOOK.contains(&x.0.as_str()) && !(chosen && (x.0 == "FTST" || x.0 == "WNAM")) && !(dressed && x.0 == "DOFT")).collect::<Vec<_>>(); Some(f(espw::fields(db, old).ok()?) == f(espw::fields(d, *mine).ok()?))
}
/// People in our mod whose other data (stats, gear, schedule) another mod changed since the last save. Saving again brings them up to date.
pub fn behind(g: &Game, st: &Store) -> Vec<Key> {
    let db = &g.db; let Some(me) = db.plugin_index(&st.plugin).filter(|_| !st.safe.fresh()) else { return vec![] }; use rayon::prelude::*; st.looks(db).into_par_iter().map(|x| x.0).filter(|k| same_rest(db, st, db, me, *k) == Some(false)).collect()
}
/// How many of these people have their saved face hidden by another mod's file.
pub fn covered(g: &Game, st: &Store, keys: &[Key]) -> usize {
    if st.vortex.is_some() { return 0; } // Vortex's own list tells, see standing.rs
    use rayon::prelude::*;
    keys.par_iter().filter(|k| { let (a, b) = facegen_paths(&g.db, **k); [a, b].iter().any(|f| std::fs::read(st.dir.join(os(f))).is_ok_and(|ours| g.vfs.read(f).is_some_and(|seen| seen != ours))) }).count()
}
/// Skins only belong to some people, so the ones we made are listed beside the originals. That tells when one of them is gone.
const SKINS: &str = "skins.txt";
impl Store {
    fn skins(&self) -> std::collections::BTreeSet<String> { std::fs::read_to_string(self.own().join(SKINS)).unwrap_or_default().lines().filter(|l| !l.starts_with('#')).map(|l| l.to_string()).collect() }
    /// Which of these faces and skins are gone from our mod, for example after Vortex installed it again.
    pub fn gone(&self, faces: &[(String, String)]) -> Vec<bool> { let l = self.skins(); let there = |f: &str| self.real(&self.dir.join(os(f))).is_file(); faces.iter().map(|(m, t)| !there(m) || l.contains(t) && !there(t)).collect() }
}
/// Someone in particular, or the whole plugin, and what is wrong.
type Wrong = (Option<Key>, String);
/// Load the finished plugin on top of the real load order and compare every field of every person. `same`: records that were taken over as they are.
fn check(db: &Db, st: &Store, raw: &[u8], looks: &HashMap<Key, Npc>, same: &HashMap<Key, espw::Rec>, lost: &espw::Lost) -> Result<Vec<String>, Wrong> {
    let mut l = lost.clone(); let back: HashMap<Key, espw::Rec> = espw::read(raw).ok_or((None, "The plugin could not be read back".to_string()))?.recs(db, &mut l).into_iter().map(|r| (r.key, r)).collect(); for (k, r) in same { if back.get(k) != Some(r) { return Err((Some(*k), "the record did not survive saving".into())); } }
    let (n, m) = read_back(db, st, raw, looks, Some(same))?; if let Some(m) = m.iter().find(|m| !same.values().any(|r| r.off(lost).iter().any(|o| o.eq_ignore_ascii_case(m)))) { return Err((None, format!("{m} is needed but not switched on"))); } Ok(n)
}
/// `same`: known only while saving. Afterwards someone whose data can't be read in full is not a mistake of ours.
fn read_back(db: &Db, st: &Store, raw: &[u8], looks: &HashMap<Key, Npc>, same: Option<&HashMap<Key, espw::Rec>>) -> Result<(Vec<String>, Vec<String>), Wrong> {
    let mut d = db.without(&st.plugin); let name = "\u{1}check.esp"; d.add(&Vfs::default(), name, Some(raw.to_vec())); let me = d.plugin_index(name).ok_or((None, "The plugin could not be read back".to_string()))?; let missing = d.plugins[me as usize].missing.clone(); let mut seen = 0;
    for (k, n) in looks {
        let e = |s: &str| (Some(*k), s.to_string()); let mine = d.recs.get(k).and_then(|r| r.1.iter().find(|l| l.plugin == me)).ok_or(e("missing from the plugin"))?; seen += 1; if same.is_some_and(|s| s.contains_key(k)) { continue; }
        if same.is_some() && same_rest(db, st, &d, me, *k) != Some(true) { return Err(e("something other than the look changed")); }
        let got = npc_from(&d, *k, *mine); if !same_look(&got, &crate::tattoos::without(n)) || got.face_tex != n.face_tex || got.skin != n.skin { return Err(e("the look did not survive saving")); }
    }
    if d.recs.values().filter(|r| &r.0 == b"NPC_").flat_map(|r| &r.1).filter(|l| l.plugin == me).count() != seen { return Err((None, "The plugin contains someone it should not".into())); } Ok((d.masters(name), missing))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sub(t: &str, b: &[u8]) -> Vec<u8> { let mut v = vec![]; if b.len() > 65535 { v.extend(b"XXXX\x04\0"); v.extend((b.len() as u32).to_le_bytes()); } v.extend(t.as_bytes()); v.extend((if b.len() > 65535 { 0 } else { b.len() as u16 }).to_le_bytes()); v.extend(b); v }
    fn rec(id: u32, b: Vec<u8>) -> Vec<u8> { let mut v = b"NPC_".to_vec(); v.extend((b.len() as u32).to_le_bytes()); v.extend([0; 4]); v.extend(id.to_le_bytes()); v.extend([0; 8]); v.extend(b); v }
    fn plugin(masters: &[&str], recs: Vec<Vec<u8>>) -> Vec<u8> { let h: Vec<u8> = sub("HEDR", &[0; 12]).into_iter().chain(masters.iter().flat_map(|m| sub("MAST", format!("{m}\0").as_bytes()))).collect(); let mut v = b"TES4".to_vec(); v.extend((h.len() as u32).to_le_bytes()); v.extend([0; 16]); v.extend(h); let r = recs.concat(); v.extend(b"GRUP"); v.extend((r.len() as u32 + 24).to_le_bytes()); v.extend(b"NPC_"); v.extend([0; 12]); v.extend(r); v }
    fn db(on: &[&str]) -> Db { let mut d = Db::empty(); for p in on { d.add(&Vfs::default(), p, Some(plugin(&[], vec![]))); } d }
    #[test] fn mod_switched_off() {
        let all = ["A.esm", "People.esp", "B.esp", "Hair.esp", "C.esp"]; let id = |p: u32, i: u32| (p << 24 | i).to_le_bytes().to_vec(); let (one, two, three) = (rec(0x10, sub("PNAM", &id(3, 1))), rec(0x0100_0020, sub("EDID", b"Two\0")), rec(0x30, sub("PNAM", &id(4, 7)))); let ours = plugin(&all, vec![one, two, three]);
        // nothing of what needs the switched-off mods is lost, in whatever order plugins are gone and back
        let full = db(&all); let mut none = Default::default(); let want = espw::read(&ours).unwrap().recs(&full, &mut none); assert_eq!(want.len(), 3); assert!(want.iter().all(|r| r.off(&none).is_empty()));
        for on in [&["A.esm"][..], &["A.esm", "Hair.esp"], &["A.esm", "People.esp", "B.esp"], &["C.esp"], &all] { let d = db(on); let mut lost = Default::default(); let recs = espw::read(&ours).unwrap().recs(&d, &mut lost); assert_eq!(recs.len(), 3); let raw = espw::plugin(&d, &lost, &recs, "x", "y").unwrap(); let mut none = Default::default(); let mut back = espw::read(&raw).unwrap().recs(&full, &mut none); back.sort_by_key(|r| (r.key.id != 0x10, r.key.id != 0x20)); assert_eq!(back, want, "{on:?}");
            let mut e = db(&all); e.add(&Vfs::default(), PLUGIN, Some(raw)); assert_eq!(e.masters(PLUGIN), ["A.esm", "People.esp", "Hair.esp", "C.esp"], "{on:?}"); }
        let d = db(&["A.esm", "People.esp", "B.esp", "C.esp"]); let mut lost = Default::default(); let recs = espw::read(&ours).unwrap().recs(&d, &mut lost); assert_eq!(recs.iter().map(|r| r.off(&lost)).collect::<Vec<_>>(), [vec!["Hair.esp"], vec![], vec![]]);
    }
    #[test] fn damaged_plugin() { let ours = plugin(&["A.esm"], vec![rec(1, sub("EDID", b"One\0")), rec(2, [sub("EDID", b"Two\0"), sub("VMAD", &vec![0; 70000])].concat())]); assert!(espw::read(&ours).is_some()); for n in 0..ours.len() { if n != 24 + 18 + 12 { assert!(espw::read(&ours[..n]).is_none(), "{n}"); } } assert!(espw::read(&vec![0; ours.len()]).is_none()); }
    #[test] fn big_and_odd_fields() {
        let script: Vec<u8> = { let mut v = vec![5, 0, 2, 0, 1, 0, 1, 0, b's', 0]; let names = 3000u16; v.extend(names.to_le_bytes()); for i in 0..names { let n = format!("property number {i:06}"); v.extend((n.len() as u16).to_le_bytes()); v.extend(n.as_bytes()); v.extend([1, 1]); v.extend([0, 0, 0xff, 0xff]); v.extend((0x0100_0000 | i as u32 + 1).to_le_bytes()); } v }; assert!(script.len() > 65535);
        let hit: Vec<u8> = { let mut v = vec![0u8; 44]; v[8..12].copy_from_slice(&0x0100_0005u32.to_le_bytes()); v[28..32].copy_from_slice(&0x0100_0006u32.to_le_bytes()); v[32..36].copy_from_slice(&1.0f32.to_le_bytes()); v };
        let mut d = db(&["A.esm", "B.esp", "S.esp"]); d.add(&Vfs::default(), "Who.esp", Some(plugin(&["A.esm", "S.esp"], vec![rec(0x10, [sub("VMAD", &script), sub("ATKD", &hit), sub("EDID", b"x\0")].concat())]))); let k = Key { plugin: 0, id: 0x10 }; let l = *d.recs[&k].1.last().unwrap();
        let r = espw::carry(&d, k, l).unwrap(); let raw = espw::plugin(&d, &Default::default(), &[r], "x", "y").unwrap(); let f = espw::fields(&d, l).unwrap(); d.add(&Vfs::default(), PLUGIN, Some(raw.clone())); let mine = *d.recs[&k].1.last().unwrap(); assert_eq!(d.plugins[mine.plugin as usize].name, PLUGIN); assert!(espw::fields(&d, mine).unwrap() == f); assert_eq!((f[0].2.len(), f[1].2.len()), (3000, 2)); assert!(espw::read(&raw).is_some());
    }
    /// Clothes that were picked come back from our plugin, keep their number, and stay while their mod is off.
    #[test] fn own_clothes() {
        let d = || db(&["A.esm", "Who.esp", "Dress.esp"]); let k = |plugin, id| Key { plugin, id }; let robe = vec![k(2, 5), k(0, 6)]; let dressed = |p: Key, w: &[Key]| { let mut r = espw::Rec::bare(p); r.restyle(&Npc { wear: Some(w.to_vec()), ..Npc::default() }, &Npc::default()); r };
        let mut v = vec![dressed(k(1, 0x20), &robe), dressed(k(0, 0x10), &[]), espw::Rec::bare(k(0, 0x30))]; espw::number(&mut v, &[(k(1, 0x20), 0x900)].into()).unwrap(); assert_eq!(v.iter().map(|r| r.outfit()).collect::<Vec<_>>(), [Some(0x900), Some(0x800), None]);
        let raw = espw::plugin(&d(), &Default::default(), &v, "x", "y").unwrap(); let mut full = d(); full.add(&Vfs::default(), PLUGIN, Some(raw.clone())); assert!(full.problems.is_empty()); let l = |k: Key| npc_from(&full, k, *full.recs[&k].1.last().unwrap()).wear; assert_eq!((l(k(1, 0x20)), l(k(0, 0x10)), l(k(0, 0x30))), (Some(robe), Some(vec![]), None));
        let off = db(&["A.esm", "Who.esp"]); let mut lost = Default::default(); let recs = espw::read(&raw).unwrap().recs(&off, &mut lost); assert_eq!((recs.len(), recs.iter().filter(|r| r.off_look()).count()), (3, 1)); let raw = espw::plugin(&off, &lost, &recs, "x", "y").unwrap(); let mut none = Default::default(); let mut back = espw::read(&raw).unwrap().recs(&d(), &mut none); back.sort_by_key(|r| v.iter().position(|x| x.key == r.key)); assert_eq!(back, v);
        let mut many: Vec<_> = (1..2050).map(|i| dressed(k(0, i), &[])).collect(); assert!(espw::number(&mut many, &Default::default()).is_err()); many.pop(); assert!(espw::number(&mut many, &Default::default()).is_ok());
    }
    #[test] fn too_many_mods() { let names: Vec<String> = (0..300).map(|i| format!("M{i}.esp")).collect(); let d = db(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>()); let rec = |i: u16| espw::Rec::bare(Key { plugin: i, id: 1 }); assert!(espw::plugin(&d, &Default::default(), &(0..253).map(rec).collect::<Vec<_>>(), "", "").is_ok()); assert!(espw::plugin(&d, &Default::default(), &(0..254).map(rec).collect::<Vec<_>>(), "", "").is_err()); }
}
