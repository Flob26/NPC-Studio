//! Finds the load order: the active MO2 profile (or plain install) and the archives it loads.
use crate::{esp::Db, vfs::Vfs};
use std::{collections::HashSet, path::{Path, PathBuf}};

pub struct Game { pub vfs: Vfs, pub db: Db, pub order: Vec<String>, pub parts_by_name: std::collections::HashMap<String, crate::esp::Key>, /// finer versions of the game's own parts, by the name of the part
    pub high: std::collections::HashMap<String, crate::esp::Key>, /// our plugin exists but is not switched on in the mod manager
    pub ours_off: bool, /// plugins that the mod manager loads after ours
    pub after_ours: Vec<String>, /// names from the game's own list of Creation Club content
    creations: HashSet<String>, /// person -> whose look SkyPatcher gives them in game
    pub looks_from: std::collections::HashMap<crate::esp::Key, crate::esp::Key>, /// person -> the outfit SkyPatcher gives them in game, and its file that does
    pub outfits_from: std::collections::HashMap<crate::esp::Key, (crate::esp::Key, String)> }
impl Game {
    /// Part of the game itself: Skyrim, its add-ons and official Creation Club content.
    pub fn official(&self, p: &str) -> bool { let l = p.to_ascii_lowercase(); BASE.iter().any(|b| b.eq_ignore_ascii_case(p)) || l == "_resourcepack.esl" || creation(&l) || self.creations.contains(&l) }
}
/// Creation Club files are named cc + studio + sse + number, such as ccbgssse001-fish.esm.
fn creation(l: &str) -> bool { let Some(r) = l.strip_prefix("cc") else { return false }; let n = r.find(|c: char| !c.is_ascii_lowercase()).unwrap_or(r.len()); n > 3 && r[..n].ends_with("sse") && r[n..].bytes().take(3).filter(|b| b.is_ascii_digit()).count() == 3 }
#[cfg(test)]
#[test]
fn official_names() { for p in ["ccbgssse001-fish.esm", "cckrtsse001_altar.esl", "cccbhsse001-gaunt.esl", "ccvsvsse004-beafarmer.esl"] { assert!(creation(p), "{p}"); } for p in ["cc_cause_3dnpcsynergy.esp", "ccor.esp", "ccsse001.esp", "3dnpc.esp", "dbm_cc_acarcanearcherhowpatch.esp"] { assert!(!creation(p), "{p}"); } }
/// MO2 writes its own lists in UTF-8, but plugins.txt in the letters of the PC, because that is how the game reads it.
pub(crate) fn lines(p: &Path) -> Vec<String> { std::fs::read(p).map(|b| { let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b).to_vec(); crate::text(&b).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && (!l.starts_with('#') || is_plugin(l))).collect() }).unwrap_or_default() }
pub(crate) fn is_plugin(p: &str) -> bool { let b = p.as_bytes(); b.len() > 4 && [&b".esp"[..], b".esm", b".esl"].iter().any(|e| b[b.len() - 4..].eq_ignore_ascii_case(e)) }
/// Plugins that count as masters load before all others, whatever the list says.
fn master(vfs: &Vfs, p: &str) -> bool { use std::io::Read; if !p.to_ascii_lowercase().ends_with(".esp") { return true; } let mut b = [0u8; 12]; vfs.loose(p).and_then(|f| std::fs::File::open(f).ok()).is_some_and(|mut f| f.read_exact(&mut b).is_ok()) && &b[..4] == b"TES4" && b[8] & 1 != 0 }
const BASE: [&str; 5] = ["Skyrim.esm", "Update.esm", "Dawnguard.esm", "HearthFires.esm", "Dragonborn.esm"];

/// `lists` = folder with plugins.txt / loadorder.txt, `game` = game root, `roots` = Data plus any mod folders, lowest priority first.
pub fn open(game: &Path, lists: &Path, ini: Option<&Path>, roots: Vec<PathBuf>, store: &crate::save::Store) -> Game {
    store.prepare(); let mut vfs = Vfs::new(roots); store.lay_over(&mut vfs);
    let mut active: HashSet<String> = lines(&lists.join("plugins.txt")).iter().filter_map(|l| l.strip_prefix('*')).map(|s| s.to_ascii_lowercase()).collect();
    let ccc = lines(&game.join("Skyrim.ccc"));
    active.extend(BASE.iter().map(|s| s.to_ascii_lowercase())); active.extend(ccc.iter().map(|s| s.to_ascii_lowercase()));
    let named: Vec<String> = lines(&lists.join("plugins.txt")).iter().filter_map(|l| l.strip_prefix('*').map(String::from)).collect(); let own = || BASE.iter().map(|s| s.to_string()).chain(ccc.iter().cloned());
    // loadorder.txt is MO2's; without MO2 it can be left over from another tool, and the game only knows plugins.txt
    let mut order: Vec<String> = if store.own_folder && store.by == crate::save::By::Mo2 { lines(&lists.join("loadorder.txt")) } else { vec![] }; if order.is_empty() { order = own().collect(); } order.extend(named); order.extend(own());
    let mut seen = HashSet::new();
    order.retain(|p| { let l = p.to_ascii_lowercase(); is_plugin(p) && active.contains(&l) && seen.insert(l.clone()) && vfs.loose(&l).is_some() });
    let (mut first, rest): (Vec<String>, Vec<String>) = order.into_iter().partition(|p| master(&vfs, p)); first.extend(rest); let order = &mut first; let mut order = std::mem::take(order);
    let mut tongue = "english".to_string(); for f in [ini.map(|p| p.to_path_buf()), Some(game.join("Skyrim_Default.ini"))].into_iter().flatten() { if let Some(l) = setting(&f, "sLanguage").filter(|l| !l.is_empty()) { tongue = l.to_ascii_lowercase(); break; } } vfs.tongue = tongue;
    // archives named in the ini, then each plugin's own
    let mut arch: Vec<String> = vec![];
    for f in [Some(game.join("Skyrim_Default.ini")), ini.map(|p| p.to_path_buf())].into_iter().flatten().rev() {
        let l = lines(&f);
        for key in ["sresourcearchivelist", "sresourcearchivelist2"] {
            if let Some(v) = l.iter().find_map(|x| { let (k, v) = x.split_once('=')?; (k.trim().eq_ignore_ascii_case(key)).then(|| v.to_string()) }) { arch.extend(v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty())); }
        }
        if !arch.is_empty() { break; }
    }
    if arch.is_empty() {
        arch = ["Misc", "Shaders", "Interface", "Animations", "Meshes0", "Meshes1", "Sounds"].iter().map(|s| format!("Skyrim - {s}.bsa")).chain((0..9).map(|i| format!("Skyrim - Textures{i}.bsa"))).collect();
    }
    for p in &order { let s = &p[..p.len() - 4]; arch.push(format!("{s}.bsa")); arch.push(format!("{s} - Textures.bsa")); }
    let mut seen = HashSet::new();
    for a in arch { if seen.insert(a.to_ascii_lowercase()) { vfs.add_archive(&a); } }
    let mine = store.dir.join(&store.plugin); let mine = crate::vortex::real(&mine, vfs.notes).unwrap_or(mine); let ours_off = !store.plugin.is_empty() && mine.is_file() && !order.iter().any(|p| p.eq_ignore_ascii_case(&store.plugin));
    if ours_off { vfs.pinned.insert(store.plugin.to_ascii_lowercase(), mine); order.push(store.plugin.clone()); }
    // whatever its place in the list, our plugin is read last: it may use parts from any other mod
    let mut after_ours = vec![]; if let Some(i) = order.iter().position(|p| p.eq_ignore_ascii_case(&store.plugin)) { let me = order.remove(i); if !ours_off { after_ours = order[i..].to_vec(); } order.push(me); }
    let mut db = Db::load(&vfs, &order, &store.plugin); db.tattoos = std::sync::Arc::new(crate::tattoos::find(&vfs, &db)); store.find_stale(&vfs, &db);
    let parts_by_name = db.all(b"HDPT").into_iter().map(|k| (db.edid(k).to_ascii_lowercase(), k)).collect();
    let (looks_from, outfits_from) = crate::skypatch::load(&vfs, &db);
    // people also add their own mods to that file to force them on, so only real Creation Club names count
    let creations = ccc.iter().map(|s| s.to_ascii_lowercase()).filter(|s| s.starts_with("cc")).collect(); let high = crate::high::find(&db); Game { vfs, db, order, parts_by_name, high, ours_off, after_ours, creations, looks_from, outfits_from }
}
/// Folders of the switched-on mods that hold faces, highest priority first, without our own.
pub fn face_mods(prof: &Path, mods: &Path, over: &Path, ours: &Path) -> Vec<PathBuf> {
    let has = |r: &PathBuf| { let mut d = r.clone(); for n in ["meshes", "actors", "character", "facegendata"] { d = if cfg!(windows) { d.join(n) } else { match std::fs::read_dir(&d).ok().and_then(|r| r.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(n))) { Some(e) => e.path(), None => return false } }; } d.is_dir() };
    mods_on(prof, mods, over).into_iter().filter(|r| r != ours).filter(has).collect()
}
/// Folders of all switched-on mods, highest priority first.
pub fn mods_on(prof: &Path, mods: &Path, over: &Path) -> Vec<PathBuf> { std::iter::once(over.to_path_buf()).chain(lines(&prof.join("modlist.txt")).iter().filter_map(|l| l.strip_prefix('+')).map(|m| mods.join(m))).collect() }
pub(crate) fn setting(ini: &Path, k: &str) -> Option<String> { lines(ini).iter().find_map(|x| { let (a, b) = x.split_once('=')?; a.trim().eq_ignore_ascii_case(k).then(|| unquote(b.trim())) }) }
/// A value as Qt writes it: letters it does not trust are \x and their number, and byte arrays hold UTF-8 byte by byte.
fn unquote(v: &str) -> String {
    let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v); let mut o = String::new(); let mut c = v.chars().peekable();
    while let Some(x) = c.next() { if x != '\\' { o.push(x); continue; } match c.peek().copied() {
        Some('x') => { c.next(); let mut n = 0u32; let mut l = 0; while let Some(d) = c.peek().and_then(|d| d.to_digit(16)).filter(|_| l < 4) { n = n * 16 + d; l += 1; c.next(); } if let Some(q) = char::from_u32(n) { o.push(q); } }
        Some(y @ ('\\' | '"')) => { c.next(); o.push(y); } _ => o.push('\\') } }
    let Some(b) = o.strip_prefix("@ByteArray(").and_then(|b| b.strip_suffix(')')) else { return o }; let bytes: Option<Vec<u8>> = b.chars().map(|c| u8::try_from(c as u32).ok()).collect(); bytes.and_then(|b| String::from_utf8(b).ok()).unwrap_or_else(|| b.to_string())
}
#[cfg(test)]
#[test]
fn qt_values() { for (a, b) in [("@ByteArray(E:\\\\Games\\\\Skyrim)", "E:\\Games\\Skyrim"), ("\"E:/a, b\"", "E:/a, b"), ("@ByteArray(Fl\\xc3\\xb6)", "Flö"), ("@ByteArray(FlÃ¶)", "Flö"), ("D:/\\x41c\\x43e\\x434", "D:/Мод"), ("D:/Мод", "D:/Мод"), ("true", "true"), ("C:\\new", "C:\\new")] { assert_eq!(unquote(a), b, "{a}"); } }
/// Open an MO2 profile directly, without going through MO2.
pub fn open_mo2(game: &Path, instance: &Path, profile: &str, store: &crate::save::Store) -> Game {
    let prof = instance.join("profiles").join(profile);
    let mut roots: Vec<PathBuf> = vec![instance.join("overwrite")];
    roots.extend(lines(&prof.join("modlist.txt")).iter().filter_map(|l| l.strip_prefix('+')).map(|m| instance.join("mods").join(m)));
    roots.push(game.join("Data"));
    roots.reverse();
    open(game, &prof, Some(&prof.join("skyrim.ini")), roots, store)
}

/// The mods folder of an MO2 instance, from its ModOrganizer.ini.
pub fn mo2_mods(ini: &Path) -> Option<PathBuf> { crate::home::Mo2::read(ini).map(|m| m.mods) }
/// Mods of an MO2 profile with our plugin: the switched-on one that wins, and the one to go on with (that one, or else one that is switched off).
pub fn ours(prof: &Path, mods: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let has = |d: &PathBuf| d.join(crate::save::PLUGIN).is_file(); let on = lines(&prof.join("modlist.txt")).iter().filter_map(|l| l.strip_prefix('+')).map(|m| mods.join(m)).find(has); let usual = mods.join(crate::save::MOD);
    let any = on.clone().or_else(|| Some(usual).filter(has)).or_else(|| std::fs::read_dir(mods).ok()?.flatten().map(|e| e.path()).find(has)); (on, any)
}
