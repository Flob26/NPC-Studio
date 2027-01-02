//! `probe fuzz`: real files, damaged in many small ways, through everything that reads files. Nothing may crash, hang or eat the memory. `probe digest`: one number per kind of file and person, to compare two versions of the readers.
use npcstudio::{esp::*, face::{self, Cache}, nif, nifw::Doc, save::{self, Store}, scene::{self, Head}, setup::{self, Game}, *};
use rayon::prelude::*;
use std::{cell::RefCell, collections::BTreeMap, hash::{Hash, Hasher}, panic::{catch_unwind, AssertUnwindSafe}, path::{Path, PathBuf}, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex}, time::{Duration, Instant}};

type Digest = std::collections::hash_map::DefaultHasher;
fn floats<const N: usize>(h: &mut Digest, v: &[[f32; N]]) { v.len().hash(h); for x in v { for f in x { f.to_bits().hash(h); } } }
fn shape(h: &mut Digest, s: &nif::Shape) { s.name.hash(h); floats(h, &s.pos); floats(h, &s.nrm); floats(h, &s.tan); floats(h, &s.uv); s.col.hash(h); s.tris.hash(h); s.bones.hash(h); format!("{:?} {:?} {:?} {:?} {:?} {}", s.mat, s.alpha, s.view, s.xf, s.bone_xf, s.skin.len()).hash(h); }
fn head(o: &Head) -> u64 { let mut h = Digest::new(); for p in &o.pieces { shape(&mut h, &p.shape); p.slot.hash(&mut h); p.tex.hash(&mut h); floats(&mut h, &[p.tint]); p.part.as_ref().map(|q| &q.edid).hash(&mut h); } o.skin.hash(&mut h); o.notes.iter().for_each(|n| n.text.hash(&mut h)); (o.morphable, o.weighable, o.skin_ok, o.exported).hash(&mut h); o.paint.as_ref().map(|p| &p.px).hash(&mut h); h.finish() }
fn of<T>(v: Option<T>, f: impl Fn(&mut Digest, &T)) -> u64 { let mut h = Digest::new(); v.map(|v| f(&mut h, &v)).map_or(0, |_| h.finish()) }
fn read(kind: &str, b: &[u8]) -> u64 {
    match kind {
        "nif" => of(nif::parse(b), |h, n| { n.shapes.iter().for_each(|s| shape(h, s)); n.nodes.iter().for_each(|n| format!("{} {:?}", n.name, n.xf).hash(h)); }) ^ of(Doc::parse(b), |h, d| { d.shapes().hash(h); d.physics().hash(h); d.write().hash(h); }),
        "tri" => of(tri::parse(b), |h, t| { floats(h, &t.verts); t.order.hash(h); let mut k: Vec<_> = t.morphs.iter().collect(); k.sort_by_key(|k| k.0); for (n, v) in k { n.hash(h); floats(h, v); } }),
        "dds" => of(dds::parse(b).and_then(|d| d.decode()), |h, i| { (i.w, i.h).hash(h); i.px.hash(h); }),
        "pex" => tattoos::readable(b) as u64,
        "txt" => { let mut h = Digest::new(); let (v, bad) = likes::parse(b); (likes::write(&v).len(), bad).hash(&mut h); for l in text(b).lines() { skypatch::line(l).hash(&mut h); places::of_faction(l).hash(&mut h); preset::name_of(l).hash(&mut h); } h.finish() }
        _ => of(preset::parse(b), |h, p| format!("{p:?}").hash(h)),
    }
}
pub fn digest(g: &Game, st: &Store) {
    std::panic::set_hook(Box::new(|i| println!("PANIC {i}"))); let c = Cache::default();
    let mut names: Vec<String> = g.vfs.archives.iter().flat_map(|a| a.files.keys().cloned()).chain(["meshes", "textures", "skse"].iter().flat_map(|d| g.vfs.list(d))).collect(); names.sort(); names.dedup();
    let part: Option<(usize, usize)> = std::env::var("PEOPLE").ok().and_then(|p| { let (a, b) = p.split_once('/')?; Some((a.parse().ok()?, b.parse().ok()?)) }); /* only every nth person, no files */ for kind in ["nif", "tri", "dds", "jslot"] { if part.is_some() { break; } let v: Vec<&String> = names.iter().filter(|n| n.ends_with(&format!(".{kind}"))).collect(); let r: Vec<(u64, bool)> = v.par_iter().map(|n| { let b = g.vfs.read(n).unwrap_or_default(); let r = catch_unwind(|| read(kind, &b)).unwrap_or(1); if std::env::var("LIST").is_ok() { println!("{n} {r:x}"); } (r, r != 0) }).collect(); let mut h = Digest::new(); r.hash(&mut h); println!("{kind}: {} files, {} read, {:x}", v.len(), r.iter().filter(|r| r.1).count(), h.finish()); }
    let mut k = g.db.all(b"NPC_"); if let Some((a, b)) = part { let mut i = 0; k.retain(|_| { i += 1; i % b == a }); } let r: Vec<u64> = k.par_iter().map(|k| catch_unwind(AssertUnwindSafe(|| scene::load(g, &c, st, *k, true).map_or(0, |o| head(&o)))).unwrap_or(1)).collect(); if std::env::var("LIST").is_ok() { for (k, r) in k.iter().zip(&r) { println!("{} {} {r:x}", g.db.label(*k), g.db.edid(*k)); } } let mut h = Digest::new(); r.hash(&mut h); println!("people: {}, {} shown, {:x}", r.len(), r.iter().filter(|r| **r != 0).count(), h.finish());
}

// ---- damage ----
/// The largest piece of memory asked for so far.
pub struct Counting; pub static BIGGEST: AtomicUsize = AtomicUsize::new(0);
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 { BIGGEST.fetch_max(l.size(), Relaxed); std::alloc::System.alloc(l) }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) { std::alloc::System.dealloc(p, l) }
    unsafe fn alloc_zeroed(&self, l: std::alloc::Layout) -> *mut u8 { BIGGEST.fetch_max(l.size(), Relaxed); std::alloc::System.alloc_zeroed(l) }
    unsafe fn realloc(&self, p: *mut u8, l: std::alloc::Layout, n: usize) -> *mut u8 { BIGGEST.fetch_max(n, Relaxed); std::alloc::System.realloc(p, l, n) }
}
struct Dice(u64);
impl Dice {
    fn new(seed: u64) -> Dice { Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1234_5678_9abc_def1) }
    fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15); let mut z = self.0; z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9); z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb); z ^ z >> 31 }
    fn below(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T { &v[self.below(v.len())] }
}
const ODD: [u32; 12] = [0, 1, 0xffff_ffff, 0x7fff_ffff, 0x8000_0000, 0xffff, 0x10000, 0x7fc0_0000, 0x7f80_0000, 0x7149_f2ca, 0xff, 0x0100_0000];
/// Cut, flip, fill, repeat or take out; more often near the start, where the counts and sizes are.
fn damage(b: &[u8], d: &mut Dice) -> Vec<u8> {
    let mut v = b.to_vec(); if v.is_empty() { return v; }
    for _ in 0..1 + d.below(4) { let n = v.len(); let near = [64, 512, 4096, n][d.below(4)].min(n).max(1); let at = d.below(near); let l = (1 + d.below(40)).min(n - at);
        match d.below(12) { 0 => v.truncate(at), 1 => { v.drain(at..at + l); } 2 => { let c = v[at..at + l].to_vec(); v.splice(at..at, c); } 3 => v[at..at + l].fill(d.next() as u8), 4 | 5 => for _ in 0..1 + d.below(20) { let i = d.below(near); v[i] = d.next() as u8; }, 6 => { let i = d.below(n); v[i] ^= 1 << d.below(8); } _ => { let x = d.pick(&ODD).to_le_bytes(); let at = if d.below(2) == 0 { at & !3 } else { at }; for (i, x) in x.iter().enumerate() { if let Some(b) = v.get_mut(at + i) { *b = *x; } } } }
        if v.is_empty() { break; } }
    v
}
// ---- keeping watch ----
thread_local! { static NOW: RefCell<(String, usize)> = const { RefCell::new((String::new(), 0)) }; }
#[derive(Default)]
struct Watch { crashed: Mutex<BTreeMap<String, (usize, String)>>, busy: Mutex<BTreeMap<usize, (Instant, String)>>, slow: Mutex<Option<(Duration, String)>>, ran: AtomicUsize }
static WATCH: std::sync::LazyLock<Watch> = std::sync::LazyLock::new(Watch::default);
fn watch() {
    std::panic::set_hook(Box::new(|i| { let at = i.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default(); let s = format!("{at}: {}", i.payload().downcast_ref::<String>().cloned().or(i.payload().downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()); let who = NOW.with(|n| n.borrow().0.clone()); if who.is_empty() { println!("THE TEST ITSELF STOPPED {s}"); return; } WATCH.crashed.lock().unwrap().entry(at).or_insert((0, who)).0 += 1; }));
    std::thread::spawn(|| loop { std::thread::sleep(Duration::from_secs(1)); if let Some((t, w)) = WATCH.busy.lock().unwrap().values().find(|x| x.0.elapsed() > Duration::from_secs(20)) { println!("HANGS for {:?}: {w}", t.elapsed()); std::process::exit(1); } });
}
/// One try, named so that it can be repeated.
fn attempt<T>(name: &str, f: impl FnOnce() -> T) -> Option<T> {
    static N: AtomicUsize = AtomicUsize::new(0); let id = N.fetch_add(1, Relaxed); let t = Instant::now(); let before = NOW.with(|n| n.replace((name.into(), id))); WATCH.busy.lock().unwrap().insert(id, (t, name.into())); let r = catch_unwind(AssertUnwindSafe(f)).ok();
    WATCH.busy.lock().unwrap().remove(&id); NOW.with(|n| n.replace(before)); WATCH.ran.fetch_add(1, Relaxed); let mut s = WATCH.slow.lock().unwrap(); if s.as_ref().is_none_or(|s| s.0 < t.elapsed()) { *s = Some((t.elapsed(), name.into())); } r
}
fn report(what: &str, t: Instant) -> usize {
    let c = std::mem::take(&mut *WATCH.crashed.lock().unwrap()); println!("{what}: {} tries in {:.0?}, {} places crashed, slowest {:?}, largest piece of memory {} MB", WATCH.ran.swap(0, Relaxed), t.elapsed(), c.len(), WATCH.slow.lock().unwrap().take(), BIGGEST.swap(0, Relaxed) >> 20);
    for (at, (n, who)) in &c { println!("   CRASH {at} ({n} times, such as {who})"); } c.len()
}

// ---- what is damaged ----
/// An archive with these files, as tools write them.
fn archive(ver: u32, squeeze: bool, files: &[(String, Vec<u8>)]) -> Vec<u8> {
    use std::io::Write; let mut dirs: BTreeMap<&str, Vec<(&str, Vec<u8>)>> = BTreeMap::new();
    for (p, b) in files { let (d, n) = p.rsplit_once('\\').unwrap(); let b = if !squeeze { b.clone() } else { let mut o = (b.len() as u32).to_le_bytes().to_vec(); if ver == 105 { let mut e = lz4_flex::frame::FrameEncoder::new(&mut o); e.write_all(b).unwrap(); e.finish().unwrap(); } else { let mut e = flate2::write::ZlibEncoder::new(&mut o, flate2::Compression::fast()); e.write_all(b).unwrap(); e.finish().unwrap(); } o }; dirs.entry(d).or_default().push((n, b)); }
    let names: usize = files.iter().map(|f| f.0.rsplit('\\').next().unwrap().len() + 1).sum(); let folders: usize = dirs.keys().map(|d| d.len() + 2).sum(); let mut at = 36 + dirs.len() * if ver == 105 { 24 } else { 16 } + folders + files.len() * 16 + names;
    let mut o = b"BSA\0".to_vec(); for v in [ver, 36, 3 | if squeeze { 4 } else { 0 }, dirs.len() as u32, files.len() as u32, folders as u32, names as u32, 0] { o.extend(v.to_le_bytes()); }
    for v in dirs.values() { o.extend([0; 8]); o.extend((v.len() as u32).to_le_bytes()); o.extend(&[0u8; 12][..if ver == 105 { 12 } else { 4 }]); }
    for (d, v) in &dirs { o.push(d.len() as u8 + 1); o.extend(d.bytes()); o.push(0); for (_, b) in v { o.extend([0; 8]); o.extend((b.len() as u32).to_le_bytes()); o.extend((at as u32).to_le_bytes()); at += b.len(); } }
    for (n, _) in dirs.values().flatten() { o.extend(n.bytes()); o.push(0); } for (_, b) in dirs.values().flatten() { o.extend(b); } o
}
/// A plugin that changes records of Skyrim.esm.
fn plugin(recs: &[(Tag, u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut m = b"MAST\x0b\0Skyrim.esm\0".to_vec(); m.extend(b"DATA\x08\0\0\0\0\0\0\0\0\0"); let mut o = b"TES4".to_vec(); o.extend((m.len() as u32).to_le_bytes()); o.extend([0; 16]); o.extend(m);
    let mut by: BTreeMap<Tag, Vec<u8>> = BTreeMap::new(); for (t, id, fl, d) in recs { let b = by.entry(*t).or_default(); b.extend(t); b.extend((d.len() as u32).to_le_bytes()); b.extend(fl.to_le_bytes()); b.extend(id.to_le_bytes()); b.extend([0; 8]); b.extend(d); }
    for (t, b) in by { o.extend(b"GRUP"); o.extend((b.len() as u32 + 24).to_le_bytes()); o.extend(t); o.extend([0; 12]); o.extend(b); } o
}
/// A record with a few of its fields changed: too short, too long, gone, twice, in another order, pointing at itself or at something else.
fn odd_record(db: &Db, k: Key, l: Loc, all: &[Key], d: &mut Dice) -> (Tag, u32, u32, Vec<u8>) {
    let (t, _) = db.winner(k).unwrap(); let raw = db.data(l); let mut v: Vec<(Tag, Vec<u8>)> = subs(&raw).into_iter().map(|(t, b)| (t, b.to_vec())).collect(); let mut flags = db.flags(l) & !0x4_0000;
    for _ in 0..d.below(6) { if v.is_empty() { break; } let i = d.below(v.len()); match d.below(10) { 0 => { v.remove(i); } 1 => { let n = d.below(v[i].1.len() + 1).min(d.below(9)); v[i].1.truncate(n); } 2 => { let n = d.below(300); v[i].1.extend(std::iter::repeat_n(0xffu8, n)); } 3 => { let c = v[i].clone(); for _ in 0..1 + d.below(3) { v.insert(i, c.clone()); } } 4 => { let j = d.below(v.len()); v.swap(i, j); } 5 => v[i].1.clear(),
        6 | 7 => { let same: Vec<usize> = (0..v.len()).filter(|i| v[*i].1.len() == 4).collect(); if !same.is_empty() { let i = *d.pick(&same); let to = if d.below(3) == 0 { k } else { *d.pick(all) }; v[i].1 = to.id.to_le_bytes().to_vec(); } } _ => v[i].1 = damage(&v[i].1.clone(), d) } }
    // a part that brings itself, a person who looks like themselves
    match (&t, d.below(8)) { (b"HDPT", 0) => v.push((*b"HNAM", k.id.to_le_bytes().to_vec())), (b"HDPT", 1) => for _ in 0..70 { let x = d.pick(all).id; v.push((*b"HNAM", x.to_le_bytes().to_vec())); }, (b"NPC_", 0) => { v.push((*b"TPLT", k.id.to_le_bytes().to_vec())); if let Some(a) = v.iter_mut().find(|s| &s.0 == b"ACBS" && s.1.len() > 19) { a.1[18] |= 1; } } _ => {} }
    let mut o = vec![]; for (t, b) in &v { let b = &b[..b.len().min(65535)]; if d.below(200) == 0 { o.extend(b"XXXX\x04\0"); o.extend((b.len() as u32).to_le_bytes()); o.extend(t); o.extend([0; 2]); } else { o.extend(t); o.extend((b.len() as u16).to_le_bytes()); } o.extend(b); }
    if d.below(12) == 0 { use std::io::Write; let mut e = flate2::write::ZlibEncoder::new((o.len() as u32).to_le_bytes().to_vec(), flate2::Compression::fast()); e.write_all(&o).unwrap(); o = e.finish().unwrap(); if d.below(2) == 0 { o = damage(&o, d); } flags |= 0x4_0000; }
    (t, k.id, flags, o)
}
/// The clothes of the game, for `person` to put on.
static CLOTH: Mutex<Vec<Key>> = Mutex::new(vec![]);
/// Everything the program does with one person: look, edit, paint, save.
fn person(g: &Game, c: &Cache, st: &Store, k: Key, hair: &[Key], d: &mut Dice) -> Option<()> {
    let _ = face::face_source(&g.db, k); places::of_person(&g.db, st, &Default::default(), k); let base = g.db.winner(k)?.1; let _ = espw::carry(&g.db, k, base);
    let o = scene::load(g, c, st, k, true)?; let sane = |h: &Head| assert!(h.pieces.iter().all(|p| p.shape.pos.iter().flatten().all(|v| v.is_finite()) && p.shape.tris.iter().flatten().all(|i| (*i as usize) < p.shape.pos.len())), "points that are nowhere"); sane(&o); render::scene_files(&o);
    let mut n = o.npc.clone(); save::tidy(&mut n); for _ in 0..2 { scene::set_own(g, c, &o, &mut n, 2 + d.below(5) as u32, Some(*d.pick(hair))); } n.weight = d.below(100) as f32; if n.sliders.len() < 19 { n.sliders.resize(19, 0.0); } n.sliders[d.below(18)] = 1.0; for t in &mut n.tints { t.value = 0.7; }
    let mut h = scene::dress(g, c, &o, &n, None); sane(&h); scene::sharpen(g, c, &o, &mut h); face::rgba(&scene::paint(g, c, &o, &n, 256)); scene::missing(g, &o, &h);
    let b = outfit::body(g, c, st, &n, &o.race); b.textures(); for hat in [false, true] { if let Some(h) = b.under(&h, hat) { sane(&h); assert!(outfit::low(&h).is_finite()); } }
    let v = CLOTH.lock().unwrap().clone(); if !v.is_empty() { for _ in 0..3 { n.wear = Some((0..1 + d.below(5)).map(|_| *d.pick(&v)).collect()); let b = outfit::body(g, c, st, &n, &o.race); for k in n.wear.iter().flatten().copied().map(Some).chain([None]) { if let Some((h, cam)) = b.alone(&o, k, 0.8) { sane(&h); assert!(cam.dist.is_finite(), "a camera that is nowhere"); } if let Some(h) = b.under(&h, true) { sane(&h); assert!(b.view(&h, k, 0.8).dist.is_finite(), "a camera that is nowhere"); } } } }
    for (h, t) in [(&h, Some("textures\\a.dds")), (&o, None)] { if let Ok(b) = save::mesh(g, &o, h, t) { assert!(nif::parse(&b).is_some()); } } Some(())
}
/// `probe fuzz`, SEED=n for other damage, MUCH=n for n times as much.
pub fn fuzz(a: &[String], g: Game, st: &Store) {
    let env = |n: &str, d: usize| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d); let (seed, much) = (env("SEED", 1) as u64 * 1_000_003, env("MUCH", 1)); let mut bad = 0; watch(); let tmp = std::env::temp_dir().join(format!("npcs-fuzz-{}", std::process::id())); let _ = std::fs::remove_dir_all(&tmp); std::fs::create_dir_all(&tmp).unwrap();
    // single files
    let mut names: Vec<String> = g.vfs.archives.iter().flat_map(|a| a.files.keys().cloned()).chain(["meshes", "textures", "skse", "scripts"].iter().flat_map(|d| g.vfs.list(d))).collect(); names.sort(); names.dedup(); let t = Instant::now(); let mut d = Dice::new(seed); let mut kept: Vec<(String, Vec<u8>)> = vec![];
    for (kind, many) in [("nif", 60), ("tri", 12), ("dds", 40), ("jslot", 20), ("pex", 60)] { let v: Vec<&String> = names.iter().filter(|n| n.ends_with(&format!(".{kind}"))).collect(); if v.is_empty() { continue; } let mut n = 0; for _ in 0..2000 { let f = d.pick(&v).to_string(); if let Some(b) = g.vfs.read(&f).filter(|b| b.len() < 3 << 20) { kept.push((f, b)); n += 1; if n == many { break; } } } }
    for _ in 0..4 { kept.push(("skse\\lists.txt".into(), "\u{feff}filterByNpcs=Skyrim.esm|B9982,A.esp|0x01000801:copyVisualStyle=JenassaDF.esp|832\r\nPart | A.esp | 000801 | One\r\nPaint | textures\\a.dds | Zwei \u{e4}\r\nTownDragonBridgeFaction\r\nCrimeFactionRift\r\nVale.jslot\r\n".into())); }
    (0..16_000 * much as u64).into_par_iter().for_each(|i| { let mut d = Dice::new(seed + i); let (f, b) = d.pick(&kept); let b = damage(b, &mut d); let kind = f.rsplit('.').next().unwrap(); attempt(&format!("file {} {f}", seed + i), || read(kind, &b)); }); bad += report("files", t);
    // archives: undamaged ones have to give back what went in
    let t = Instant::now(); let few: Vec<(String, Vec<u8>)> = kept.iter().filter(|k| k.1.len() < 200_000).step_by(9).take(8).cloned().collect(); let made: Vec<Vec<u8>> = [(104, false), (104, true), (105, false), (105, true)].iter().map(|(v, s)| archive(*v, *s, &few)).collect();
    let open = |n: String, b: &[u8]| { let p = tmp.join(n); std::fs::write(&p, b).unwrap(); let r = bsa::Bsa::open(&p); let _ = std::fs::remove_file(&p); r }; for (i, m) in made.iter().enumerate() { let a = open(format!("good{i}"), m).unwrap(); for (f, b) in &few { if a.read(f).as_ref() != Some(b) { println!("ARCHIVE {i}: {f} is not what went in"); bad += 1; } } } assert!(open("empty".into(), b"").is_err());
    (0..8_000 * much as u64).into_par_iter().for_each(|i| { let mut d = Dice::new(seed + i); let b = damage(d.pick(&made), &mut d); if let Ok(a) = open(format!("{i}"), &b) { attempt(&format!("archive {}", seed + i), || for f in a.files.keys() { a.read(f); }); } else { attempt("archive", || ()); } }); bad += report("archives", t);
    // whole plugins with bytes changed, and plugins whose records are odd
    let t = Instant::now(); let mut g = g; let full = std::mem::replace(&mut g.db, Db::empty()); let mut base = Db::empty(); base.add(&g.vfs, "Skyrim.esm", None); let small: Vec<Vec<u8>> = g.order.iter().filter_map(|p| g.vfs.loose(p)).filter(|p| std::fs::metadata(p).is_ok_and(|m| (2000..3 << 20).contains(&m.len()))).filter_map(|p| std::fs::read(p).ok()).filter(|b| b.windows(8).any(|w| w == b"GRUP\0\0\0\0" || &w[..4] == b"NPC_")).collect();
    let c = Cache::default(); let worn = |f: &str| g.vfs.source(f).is_some(); let folk: Vec<Key> = base.all(b"NPC_").into_iter().filter(|k| face::npc(&base, *k).is_some_and(|n| n.template_flags & 1 == 0 && face::race(&base, n.race).is_some_and(|r| r.flags & 2 != 0 && face::parts(&base, &n, &r).iter().any(|p| p.kind == 1 && worn(&p.model))))).collect(); let faces: Vec<Key> = folk.iter().copied().filter(|k| worn(&face::facegen_paths(&base, *k).0)).collect(); let hair: Vec<Key> = base.all(b"HDPT").into_iter().filter(|k| face::head_part(&base, *k).is_some_and(|h| worn(&h.model))).collect(); let all: Vec<Key> = [b"HDPT", b"NPC_", b"TXST", b"CLFM", b"FLST", b"RACE"].iter().flat_map(|t| base.all(t)).collect(); println!("{} people, {} with a face file, {} parts, {} plugins", folk.len(), faces.len(), hair.len(), small.len());
    *CLOTH.lock().unwrap() = { let mut v = base.all(b"ARMO"); v.sort(); v }; let wardrobe: Vec<Key> = [b"ARMO", b"ARMA", b"OTFT", b"LVLI"].iter().flat_map(|t| { let mut v = base.all(t); v.sort(); v }).collect();
    for i in 0..130 * much as u64 { let mut d = Dice::new(seed + i); let mut db = base.clone(); let whole = d.below(4) == 0; let raw = if whole { damage(d.pick(&small), &mut d) } else {
            let mut want: Vec<Key> = vec![]; for _ in 0..6 { let k = if !faces.is_empty() && d.below(2) == 0 { *d.pick(&faces) } else { *d.pick(&folk) }; let n = face::npc(&base, k).unwrap(); want.push(k); if d.below(6) == 0 { want.push(n.race); } if let Some(r) = face::race(&base, n.race) { let p = face::parts(&base, &n, &r); for _ in 0..2 { want.push(d.pick(&p).key); } } want.extend([n.hair_color, n.face_tex].iter().filter(|k| k.is_some())); } for _ in 0..40 { want.push(*d.pick(&wardrobe)); } want.sort(); want.dedup();
            let mut p = plugin(&want.iter().filter_map(|k| Some(odd_record(&base, *k, base.winner(*k)?.1, &all, &mut d))).collect::<Vec<_>>()); if d.below(5) == 0 { p = damage(&p, &mut d); } p };
        attempt(&format!("plugin {}", seed + i), || { db.add(&Default::default(), "Odd.esp", Some(raw)); db.lost("Odd.esp"); }); let me = db.plugin_index("Odd.esp"); g.db = db;
        let mut who: Vec<Key> = g.db.recs.iter().filter(|(_, r)| &r.0 == b"NPC_" && r.1.iter().any(|l| Some(l.plugin) == me)).map(|r| *r.0).collect(); who.sort(); who.truncate(12); who.par_iter().for_each(|k| { let mut d = Dice::new(seed + i + k.id as u64); attempt(&format!("plugin {} person {}", seed + i, g.db.label(*k)), || person(&g, &c, st, *k, &hair, &mut d)); });
        if i % 40 == 0 { attempt(&format!("plugin {} names", seed + i), || { places::names(&g.db); skypatch::load(&g.vfs, &g.db); }); } if i % 8 == 0 { if let Some(r) = folk.first().and_then(|k| face::npc(&base, *k)).and_then(|n| face::race(&g.db, n.race)) { attempt(&format!("plugin {} clothes", seed + i), || { npcstudio::wear::Stock::new(&g.db, &r, i % 16 == 0); }); } } }
    bad += report("plugins", t); g.db = full;
    // people whose meshes, shape files and textures are damaged
    let t = Instant::now(); let (game, inst, prof) = (Path::new(&a[1]), Path::new(&a[2]), &a[3]); for n in ["mods", "profiles"] { link(&inst.join(n), &tmp.join(n)); } let over = tmp.join("overwrite"); let mut d = Dice::new(seed); let mut some: Vec<Key> = (0..5).map(|_| *d.pick(&faces)).collect(); some.extend((0..2).map(|_| *d.pick(&folk))); some.sort(); some.dedup(); let hair: Vec<Key> = (0..12).map(|_| *d.pick(&hair)).collect();
    let mut files: Vec<String> = vec![]; for k in &some { files.extend(face::files(&g, &c, &face::npc(&g.db, *k).unwrap())); } for k in &hair { let h = face::head_part(&g.db, *k).unwrap(); files.push(h.model); files.extend(h.tris); } let armor: Vec<Key> = wardrobe.iter().copied().filter(|k| g.db.winner(*k).is_some_and(|w| &w.0 == b"ARMA")).collect(); let mut worn_by = vec![]; for _ in 0..60 { let k = *d.pick(&armor); let (_, l) = g.db.winner(k).unwrap(); let b = g.db.data(l); for s in subs(&b).iter().filter(|s| matches!(&s.0, b"MOD2" | b"MOD3")) { files.push(format!("meshes\\{}", text(s.1)).to_ascii_lowercase()); } worn_by.push(k); } let fit: Vec<Key> = g.db.all(b"ARMO").into_iter().filter(|k| k.plugin == 0 && g.db.winner(*k).is_some_and(|(_, l)| subs(&g.db.data(l)).iter().any(|s| &s.0 == b"MODL" && s.1.len() == 4 && worn_by.contains(&g.db.resolve(l.plugin, u32le(s.1)))))).collect();
    files.sort(); files.dedup(); let files: Vec<(PathBuf, Vec<u8>)> = files.iter().filter_map(|f| Some((over.join(f.replace('\\', "/")), g.vfs.read(f).filter(|b| b.len() < 6 << 20)?))).collect(); for (p, b) in &files { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b).unwrap(); }
    let presets = preset::find(&g); drop(g); let g = setup::open_mo2(game, &tmp, prof, st); let sl = preset::Sliders::read(&g.vfs, &g.order); println!("{} files of {} people and {} clothes", files.len(), some.len(), fit.len()); *CLOTH.lock().unwrap() = fit;
    for i in 0..90 * much as u64 { let mut d = Dice::new(seed + i); let hit: Vec<&(PathBuf, Vec<u8>)> = (0..1 + files.len() / 8).map(|_| d.pick(&files)).collect(); for (p, b) in &hit { std::fs::write(p, damage(b, &mut d)).unwrap(); } let c = Cache::default(); let f = (!presets.is_empty()).then(|| d.pick(&presets));
        some.par_iter().for_each(|k| { let mut d = Dice::new(seed + i + k.id as u64); attempt(&format!("mesh {} person {}", seed + i, g.db.label(*k)), || person(&g, &c, st, *k, &hair, &mut d)); if let Some(f) = f { if k.id % 5 == (i % 5) as u32 { attempt(&format!("mesh {} preset {} on {}", seed + i, f.name, g.db.label(*k)), || preset::wear(&g, &c, st, &sl, *k, f).is_ok()); } } }); for (p, b) in &hit { std::fs::write(p, b).unwrap(); } }
    bad += report("meshes", t); drop(g); let _ = std::fs::remove_dir_all(&tmp); println!("{bad} problems");
}
#[cfg(unix)] fn link(a: &Path, b: &Path) { std::os::unix::fs::symlink(a, b).unwrap(); }
#[cfg(windows)] fn link(a: &Path, b: &Path) { std::os::windows::fs::symlink_dir(a, b).unwrap(); }

/// `probe oldfuzz <file>...`: like the first part of `fuzz`, with face files in the old format, which few load orders have. Needs no game.
pub fn oldfuzz(files: &[String]) {
    let env = |n: &str, d: usize| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d); let seed = env("SEED", 1) as u64 * 1_000_003; watch(); let t = Instant::now(); let through = AtomicUsize::new(0);
    let kept: Vec<Vec<u8>> = files.iter().map(|f| std::fs::read(f).unwrap()).filter(|b| nif::parse(b).is_some_and(|n| n.bsver == 83)).collect(); println!("{} files", kept.len());
    (0..env("MUCH", 1) as u64 * 10_000).into_par_iter().for_each(|i| { let mut d = Dice::new(seed + i); let b = damage(d.pick(&kept), &mut d); attempt(&format!("old {}", seed + i), || { let r = read("nif", &b); if let Some(x) = Doc::parse(&b) { through.fetch_add(1, Relaxed); let w = x.write(); nif::parse(&w); Doc::parse(&w); } r }); });
    println!("{} converted although damaged", through.load(Relaxed)); println!("{} problems", report("old files", t));
}
