#![cfg_attr(windows, windows_subsystem = "windows")]
mod give;
mod ui;
use npcstudio::{esp::Key, face::*, home, save::{self, By, Store}, scene::{self, Head}, setup::{self, Game}, spot::{Kind, Spot, Standing}};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::{mpsc, Arc, Condvar, Mutex}};

pub struct Core { pub game: Game, pub cache: Cache, pub people: Vec<Person>, pub parts: Vec<HeadPart>, pub store: Store, /// which mod a file comes from
    pub whose: npcstudio::whose::Whose, /// where edits go, unless the command line said it
    pub spot: Option<Spot>, /// looks already in our mod, and looks waiting to be saved
    /// mods with a face for each person, and the towns and hold they belong to (true: a hold)
    pub faces: HashMap<Key, Vec<String>>, pub places: HashMap<Key, Vec<(String, bool)>>, pub saved: Mutex<HashMap<Key, Npc>>, pub pending: Mutex<HashMap<Key, Npc>> }
impl Core { /* one lock at a time: the window takes both in the other order, and the two would wait for each other forever */ pub fn look(&self, k: Key) -> Option<Npc> { let p = self.pending.lock().unwrap().get(&k).cloned(); if p.is_some() { return p; } self.saved.lock().unwrap().get(&k).cloned() } }
#[derive(Clone)]
pub struct Person { pub key: Key, pub name: String, pub edid: String, pub search: String, pub race: String, pub female: bool, pub unique: bool, pub named: bool, pub plugin: String, pub home: String, /// added by Skyrim itself, its add-ons or Creation Club
    pub official: bool, /// the mod that gives them the face they have now, when that is not the one that added them
    pub face: Option<String> }
pub enum Job { Thumb(Key), Open(Key), Choice(u32, usize, Box<Npc>, Arc<Head>), /// the same for clothes, which need the whole body; the key is the one piece to look at
    Clothes(u32, usize, Box<Npc>, Arc<Head>, Option<Key>, bool), /// anything else: runs in the background, the answer is applied to the window
    Task(&'static str, Box<dyn FnOnce(&Arc<Core>, &Queue) -> Apply + Send>) }
pub type Apply = Box<dyn FnOnce(&mut ui::App, &eframe::glow::Context, &mut eframe::Frame) + Send>;
pub enum Done { Ready(Arc<Core>), Failed(String), Thumb(Key, Option<(Box<Head>, npcstudio::render::Files)>), Open(Key, Option<(Arc<Head>, Box<Head>, npcstudio::render::Files)>), Choice(u32, usize, Option<(Box<Head>, npcstudio::render::Files, bool, Option<npcstudio::render::Camera>)>), Step(usize, usize), Saved(Result<save::Report, String>), Checked(Box<Checks>), Misfits(Vec<Key>), Apply(Apply) }
/// What the finish screen reports about the saved mod.
pub struct Checks { /// why a saved file is not right
    pub broken: Option<String>, pub missing: Vec<String>, pub mod_on: bool, /// plugins it needs that load after it
    pub late: Vec<String>, pub hidden: Option<(String, usize)>, pub covered: usize, /// plugins it needs
    pub needs: Vec<String>, pub now: Outside }
/// What the mod manager has made of our mod by now. Without MO2 this changes while the program is open.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Outside { pub plugin_on: bool, /// plugins that load after ours
    pub after: Vec<String>, /// what is saved has reached the game's Data folder; only looked at for a folder the user picked
    pub there: bool, /// with our mod in Vortex
    pub standing: Option<Standing> }
#[derive(Default)]
pub struct Queue { pub jobs: Mutex<Vec<Job>>, pub bell: Condvar, pub have: Mutex<HashSet<(String, bool)>> }

/// The mod whose face someone has now: the archive their face comes from, else the last mod that changed their look.
fn face_mod(g: &Game, st: &Store, k: Key) -> Option<String> {
    let home = &g.db.plugins[k.plugin as usize].name; let theirs = |p: &str| !g.official(p) && !p.eq_ignore_ascii_case(home);
    if let Some(a) = g.vfs.source(&facegen_paths(&g.db, k).0).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bsa"))) { let s = a.file_stem()?.to_string_lossy().to_lowercase(); if let Some(p) = g.db.plugins.iter().find(|p| p.name.to_lowercase().rsplit_once('.').is_some_and(|n| n.0 == s)) { if theirs(&p.name) { return Some(p.name.clone()); } } }
    let me = g.db.plugin_index(&st.plugin); let v: Vec<Npc> = g.db.recs.get(&k)?.1.iter().filter(|l| Some(l.plugin) != me).map(|l| { let mut n = npc_from(&g.db, k, *l); n.weight = 0.0; n }).collect();
    let i = (1..v.len()).rev().find(|i| !save::same_look(&v[i - 1], &v[*i]))?; if save::same_look(&v[0], v.last()?) { return None; } let p = &g.db.plugins[v[i].plugin as usize].name; theirs(p).then(|| p.clone())
}
fn people(g: &Game, st: &Store) -> Vec<Person> {
    use rayon::prelude::*;
    let races: std::collections::HashMap<Key, (Race, bool)> = g.db.all(b"RACE").into_iter().filter_map(|k| race(&g.db, k).map(|r| { let f = r.flags & 2 != 0; (k, (r, f)) })).collect();
    let mut v: Vec<Person> = g.db.all(b"NPC_").par_iter().filter_map(|k| {
        let n = scene::base_npc(&g.db, st, *k)?; if n.template_flags & 1 != 0 && n.template.is_some() { return None; }
        let (r, head) = races.get(&n.race)?; if !head { return None; }
        let named = !n.name.trim().is_empty(); let name = if named { n.name.clone() } else { n.edid.clone() };
        let plugin = g.db.plugins[n.plugin as usize].name.clone(); let home = g.db.plugins[k.plugin as usize].name.clone();
        let official = g.official(&home); let face = face_mod(g, st, *k);
        Some(Person { key: *k, search: format!("{} {} {} {} {}", name, n.edid, r.name, origin(g, &home), face.as_deref().map(plain).unwrap_or_default()).to_lowercase(), race: if r.name.is_empty() { r.edid.clone() } else { r.name.clone() }, name, edid: n.edid.clone(), female: n.female, unique: n.flags & 0x20 != 0, named, plugin, home, official, face })
    }).collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.key.cmp(&b.key))); v
}
/// Where something comes from, in words: Creation Club file names mean nothing to anyone.
fn origin(g: &Game, p: &str) -> String { let n = plain(p); if g.official(p) && p.to_lowercase().starts_with(['c', '_']) { match n.split_once(['-', '_']).filter(|x| !x.0.is_empty()) { Some((_, t)) => format!("Creation Club ({t})"), None => "Creation Club".into() } } else { n } }
fn plain(p: &str) -> String { p.trim_end_matches(".esp").trim_end_matches(".esm").trim_end_matches(".esl").to_string() }
/// Look at the saved mod on disk and at how the mod manager loads it.
pub fn checks(c: &Core) -> Checks {
    let looks = c.saved.lock().unwrap().clone(); let g = &c.game; let now = outside(c); let plugin_on = !g.ours_off && g.db.plugin_index(&c.store.plugin).is_some(); let (broken, needs, missing) = match save::verify(g, &c.store, &looks) { Ok((n, m)) => (None, n, m), Err(e) => (Some(e), vec![], vec![]) };
    // people added in this session are not in the mod manager's view yet, so only the ones it already had can be compared
    let me = g.db.plugin_index(&c.store.plugin); let old: Vec<Key> = if plugin_on { looks.keys().filter(|k| g.db.recs.get(k).is_some_and(|r| r.1.iter().any(|l| Some(l.plugin) == me))).copied().collect() } else { vec![] };
    let r = Checks { broken, missing, mod_on: g.vfs.loose(&c.store.plugin).is_some(), late: late(&needs, &now.after), hidden: hidden(c, &now.after), covered: save::covered(g, &c.store, &old), needs, now };
    log(&format!("checks: broken {:?}, missing {:?}, on {} {}, late {:?}, hidden {:?}, covered {}, {:?}", r.broken, r.missing, r.mod_on, r.now.plugin_on, r.late, r.hidden, r.covered, r.now.standing)); r
}
/// Look at the mod manager again. Quick, but it reads files: not in the window's thread.
pub fn outside(c: &Core) -> Outside {
    let g = &c.game; let me = g.db.plugin_index(&c.store.plugin); let mut o = Outside { plugin_on: !g.ours_off && me.is_some(), after: g.after_ours.clone(), there: true, standing: None };
    let Some(s) = c.spot.as_ref().filter(|_| c.store.by != By::Mo2) else { return o };
    // the game's own list. Plugins that count as masters load first, wherever they stand in it
    if let Ok(b) = std::fs::read(s.lists.dir.join("plugins.txt")) { let master = |p: &str| g.db.plugin_index(p).is_some_and(|i| g.db.plugins[i as usize].esm); let v: Vec<String> = npcstudio::text(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).lines().filter_map(|l| l.trim().strip_prefix('*')).map(|l| l.to_string()).collect();
        let at = v.iter().position(|p| p.eq_ignore_ascii_case(&c.store.plugin)); o.plugin_on = at.is_some(); o.after = at.map(|i| v[i + 1..].iter().filter(|p| !master(p)).cloned().collect()).unwrap_or_default(); }
    if s.kind == Kind::Folder { let f = |d: &std::path::Path| std::fs::read(d.join(&c.store.plugin)).ok(); o.there = f(&c.store.dir).is_some_and(|b| f(&s.game.join("Data")) == Some(b)); }
    o.standing = standing(c); if let Some(s) = &o.standing { o.plugin_on = s.plugin_on; } o
}
/// What our mod is called in the mod manager.
pub fn our_mod(c: &Core) -> String { c.store.dir.file_name().filter(|_| c.store.by != By::Other).map_or(save::MOD.into(), |n| npcstudio::vortex::plain_name(&n.to_string_lossy())) }
/// How our mod stands in Vortex. `--standing waiting|off|beaten|plugin|lost|good` pretends, also several with commas, or read each time from a file that is named there.
fn standing(c: &Core) -> Option<Standing> {
    let Some(w) = arg("--standing") else { let s = c.spot.as_ref().filter(|_| c.store.vortex.is_some())?; let p: Vec<(String, String)> = c.saved.lock().unwrap().keys().map(|k| facegen_paths(&c.game.db, *k)).collect(); return Some(npcstudio::standing::standing(&c.store, &s.game.join("Data"), &s.lists.dir, &p)); }; let w = std::fs::read_to_string(&w).unwrap_or(w); let has = |n: &str| w.trim().split(',').any(|x| x == n);
    Some(Standing { waiting: if has("waiting") { 3 } else { 0 }, off: has("off"), beaten: if has("beaten") { vec![("KS Hair for Northbourne".into(), 2), ("Northbourne NPCs of Whiterun Hold".into(), 1)] } else { vec![] }, plugin_on: !has("plugin") && !has("off"), lost: if has("lost") { 2 } else { 0 } })
}
/// Plugins our plugin uses that load after it. The game crashes at the main menu then.
pub fn late(needs: &[String], after: &[String]) -> Vec<String> { needs.iter().filter(|n| after.iter().any(|a| a.eq_ignore_ascii_case(n))).cloned().collect() }
/// The plugin after ours that overrides the most edited people, and how many.
pub fn hidden(c: &Core, after: &[String]) -> Option<(String, usize)> {
    let later: HashSet<u16> = after.iter().filter_map(|p| c.game.db.plugin_index(p)).collect(); let mut over: HashMap<u16, usize> = HashMap::new(); for k in c.saved.lock().unwrap().keys() { if let Some(l) = c.game.db.recs.get(k).and_then(|r| r.1.iter().rev().find(|l| later.contains(&l.plugin))) { *over.entry(l.plugin).or_default() += 1; } }
    over.into_iter().max_by_key(|x| x.1).map(|(p, n)| (c.game.db.plugins[p as usize].name.clone(), n))
}
/// A damaged mesh must not take the program down.
fn guard<T>(f: impl FnOnce() -> Option<T>) -> Option<T> { std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(None) }
fn flag(name: &str) -> bool { std::env::args().any(|a| a == name) }
fn arg(name: &str) -> Option<String> { let a: Vec<String> = std::env::args().collect(); a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).cloned() }
/// Started from MO2? Its virtual file system is loaded into this process.
pub fn inside_mo2() -> bool {
    #[cfg(windows)] unsafe { use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA; return !GetModuleHandleA(b"usvfs_x64.dll\0".as_ptr()).is_null(); }
    #[cfg(not(windows))] false
}
/// Is this a folder with the game in it?
#[cfg(windows)]
fn is_game(p: &std::path::Path) -> bool { p.join("Data").join("Skyrim.esm").is_file() }
/// The game, when MO2 does not say where it is: the folder this program is in, then what Windows and the stores know.
fn game_folder() -> Option<PathBuf> {
    if let Some(p) = arg("--game") { return Some(p.into()); }
    if let Some(p) = std::env::current_exe().ok().and_then(|p| home::around(&p)) { return Some(p); }
    #[cfg(windows)] {
        use winreg::{enums::*, RegKey}; let get = |root, k: &str, v: &str| RegKey::predef(root).open_subkey(k).and_then(|k| k.get_value::<String, _>(v)).ok().map(PathBuf::from); let mut v: Vec<PathBuf> = vec![];
        for k in ["SOFTWARE\\WOW6432Node\\Bethesda Softworks\\Skyrim Special Edition", "SOFTWARE\\Bethesda Softworks\\Skyrim Special Edition"] { v.extend(get(HKEY_LOCAL_MACHINE, k, "Installed Path")); }
        if let Some(s) = get(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath") { let l = std::fs::read(s.join("steamapps").join("libraryfolders.vdf")).map(|b| home::steam_libraries(&String::from_utf8_lossy(&b))).unwrap_or_default(); v.extend(std::iter::once(s).chain(l).map(|s| s.join("steamapps").join("common").join("Skyrim Special Edition"))); }
        if let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\WOW6432Node\\GOG.com\\Games") { v.extend(k.enum_keys().flatten().filter_map(|n| k.open_subkey(n).ok()?.get_value::<String, _>("path").ok()).map(PathBuf::from).filter(|p| p.join("SkyrimSE.exe").is_file())); }
        if let Some(d) = std::env::var_os("ProgramData") { if let Ok(r) = std::fs::read_dir(PathBuf::from(d).join("Epic\\EpicGamesLauncher\\Data\\Manifests")) { v.extend(r.flatten().filter_map(|e| home::epic_folder(&String::from_utf8_lossy(&std::fs::read(e.path()).ok()?))).filter(|p| p.join("SkyrimSE.exe").is_file())); } }
        v.extend((b'C'..=b'Z').map(|d| PathBuf::from(format!("{}:\\XboxGames\\The Elder Scrolls V- Skyrim Special Edition (PC)\\Content", d as char))));
        if let Some(p) = v.into_iter().find(|p| is_game(p)) { return Some(p); }
    }
    None
}
/// The folders of this user. Documents is often somewhere else, for example in OneDrive, so Windows is asked.
fn pc() -> home::Pc {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_default(); #[allow(unused_mut)] let mut docs = var("USERPROFILE").join("Documents");
    #[cfg(windows)] unsafe { use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::*}; let mut p: *mut u16 = std::ptr::null_mut(); if SHGetKnownFolderPath(&FOLDERID_Documents, 0, std::ptr::null_mut(), &mut p) == 0 && !p.is_null() { let n = (0..).take_while(|i| *p.add(*i) != 0).count(); docs = { use std::os::windows::ffi::OsStringExt; std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, n)).into() }; } CoTaskMemFree(p as _); }
    home::Pc { local: var("LOCALAPPDATA"), docs }
}
/// The settings files of the MO2 that is running: the instance it was last switched to, and the one in its own folder.
#[cfg(windows)]
fn mo2_inis() -> Vec<PathBuf> {
    use windows_sys::Win32::{Foundation::*, System::{Diagnostics::ToolHelp::*, Threading::*}};
    let mut found: Vec<(u32, PathBuf)> = vec![]; let mut parent = 0;
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0); if s == INVALID_HANDLE_VALUE { return vec![]; } let me = GetCurrentProcessId(); let mut e: PROCESSENTRY32W = std::mem::zeroed(); e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(s, &mut e); while ok != 0 { let n = String::from_utf16_lossy(&e.szExeFile[..e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0)]); if e.th32ProcessID == me { parent = e.th32ParentProcessID; }
            if n.eq_ignore_ascii_case("ModOrganizer.exe") { let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID); if !h.is_null() { let mut b = [0u16; 1024]; let mut l = 1024u32; if QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut l) != 0 { found.push((e.th32ProcessID, PathBuf::from(String::from_utf16_lossy(&b[..l as usize])))); } CloseHandle(h); } }
            ok = Process32NextW(s, &mut e); } CloseHandle(s);
    }
    found.sort_by_key(|f| f.0 != parent); let mut v: Vec<PathBuf> = vec![]; if found.is_empty() { return v; } let all = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("ModOrganizer");
    if let Ok(n) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("Software\\Mod Organizer Team\\Mod Organizer").and_then(|k| k.get_value::<String, _>("CurrentInstance")) { if !n.is_empty() { v.push(all.join(n)); } }
    v.extend(found.iter().filter_map(|f| f.1.parent().map(|p| p.into()))); if let Ok(r) = std::fs::read_dir(all) { v.extend(r.flatten().map(|e| e.path())); }
    let mut seen = HashSet::new(); v.into_iter().map(|p| p.join("ModOrganizer.ini")).filter(|p| p.is_file() && seen.insert(p.clone())).collect()
}
#[cfg(not(windows))]
fn mo2_inis() -> Vec<PathBuf> { vec![] }
/// Is an MO2 running that could have started this program?
pub fn mo2_running() -> bool { !mo2_inis().is_empty() || flag("--mo2-runs") }
const NO_GAME: &str = "Skyrim Special Edition was not found. Run its launcher once so Windows knows where it is, then try again. If that does not help, put the NPC Studio folder into the folder with SkyrimSE.exe.";
/// Does this start have to ask where edits go? Not when the command line says it.
pub fn greets() -> bool { ["--output", "--data"].iter().all(|a| arg(a).is_none()) }
/// The game when nobody has to be asked: what the command line says, what the user picked, the folder this program lies or was started in, the copy that Vortex manages when Vortex started us, and only then what Windows knows.
fn own_game(pc: &home::Pc) -> Option<(PathBuf, &'static str)> {
    if let Some(p) = arg("--game") { return Some((p.into(), "command line")); } let found = |p: Option<PathBuf>, why| p.map(|p| (p, why));
    found(npcstudio::settings::Settings::read(&pc.local).game().filter(|g| home::is_game(g)), "picked by the user").or_else(|| found(std::env::current_exe().ok().and_then(|p| home::around(&p)), "around this program")).or_else(|| found(std::env::current_dir().ok().and_then(|p| home::around(&p)), "started in"))
        .or_else(|| found(give::vortex_game().filter(|_| give::from_vortex()), "from Vortex")).or_else(|| found(game_folder(), "from Windows"))
}
/// The place to save when MO2 started us, or when its profile is named on the command line. None: no MO2.
fn mo2_spot(pc: &home::Pc) -> Option<Result<Spot, String>> {
    let good = |g: Option<PathBuf>| match g { None => Err(NO_GAME.to_string()), Some(g) => home::wrong_game(&g).map_or(Ok(g), Err) };
    if let (Some(i), Some(p)) = (arg("--instance"), arg("--profile")) { let i = PathBuf::from(i); let prof = i.join("profiles").join(p); let m = home::Mo2 { ini: i.join("ModOrganizer.ini"), mods: i.join("mods"), over: i.join("overwrite"), game: None, prof: prof.clone() }; return Some(good(game_folder()).map(|g| Spot::in_mo2(&g, &home::Lists { ini: prof.join("skyrim.ini"), dir: prof }, pc, &m, true))); }
    if !inside_mo2() { return None; } let inis = mo2_inis(); let mo2 = home::inside(&inis, pc); log(&format!("settings {inis:?}, mo2 {mo2:?}"));
    // without its mods folder everything would be written through MO2, into whichever mod has a file of that name
    let Some((m, lists)) = mo2.filter(|m| m.0.mods.is_dir()) else { return Some(Err("NPC Studio was started from MO2 but could not find MO2's settings or mods folder, so it does not know where to save. Please report this and send NPC Studio log.txt. Until then, make an empty mod in MO2, open the settings of the NPC Studio entry in its list of programs, and write --output \"the folder of that mod\" under Arguments.".into())) };
    // many lists come with their own copy of the game, and MO2 shows its mods only there
    Some(good(m.game.clone().filter(|_| arg("--game").is_none()).or_else(game_folder)).map(|g| Spot::in_mo2(&g, &lists, pc, &m, false)))
}
/// The game and the place to save. Without a game the page asks for it.
fn find_spot() -> Result<Spot, String> {
    let pc = pc(); if let Some(r) = mo2_spot(&pc) { let s = r?; log(&format!("folders {pc:?}. {}", told(&s))); return Ok(s); } let (g, why) = own_game(&pc).unwrap_or_default(); if let Some(e) = home::wrong_game(&g) { return Err(e); } let mut s = spot_for(&g, &pc); if let Some(w) = arg("--spot") { s.pretend(&w); } log(&format!("folders {pc:?}, game {why}. {}", told(&s))); Ok(s)
}
fn spot_for(g: &std::path::Path, pc: &home::Pc) -> Spot { Spot::find_for(g, &home::plain(g, pc), pc, give::from_vortex()) }
/// One line for the log.
fn told(s: &Spot) -> String { format!("{}, lists {:?}, {:?} {:?} {}, staging {:?}, {} from an older version, warning {:?}, trouble {:?}", s.game.display(), s.lists, s.by, s.kind, s.dir.display(), s.staging, s.old, s.warning, s.trouble) }
/// The user points at another copy of the game. Remembered for the next start.
fn other_game(p: &std::path::Path) -> Result<Spot, String> {
    if let Some(e) = home::wrong_game(p) { return Err(e); } let g = home::around(p).ok_or("There is no Skyrim Special Edition in that folder. Pick the one with SkyrimSE.exe and Data in it")?; let pc = pc(); npcstudio::settings::remember_game(&pc.local, Some(&g)).map_err(|e| format!("NPC Studio could not write down your choice: {e}"))?; let s = spot_for(&g, &pc); log(&format!("another game: {}", told(&s))); Ok(s)
}
/// What saving works with, for the place the user has.
fn store(s: &Spot) -> Store { s.store() }
/// The game, what saving works with, and MO2's switched-on mods.
fn open_game(spot: Option<&Spot>) -> Result<(Game, Store, Vec<PathBuf>), String> {
    if let Some(s) = spot { let st = store(s); log(&format!("game {}, lists {:?}, saving to {}, {} mods with faces below", s.game.display(), s.lists, st.dir.display(), st.below.len()));
        return Ok((s.open(&st), st, s.mods())); }
    let out = arg("--output").map(|o| Store { dir: o.into(), plugin: save::PLUGIN.into(), own_folder: true, ..Default::default() });
    if let Some(d) = arg("--data") { let d = PathBuf::from(d); let l = d.join("order.txt"); let t = d.join(".lists"); let _ = std::fs::create_dir_all(&t); let st = out.unwrap_or_default();
        let o = std::fs::read_to_string(&l).map_err(|e| e.to_string())?; std::fs::write(t.join("loadorder.txt"), &o).ok(); std::fs::write(t.join("plugins.txt"), o.lines().map(|l| format!("*{l}\n")).collect::<String>()).ok(); return Ok((setup::open(&d, &t, None, vec![d.clone()], &st), st, vec![])); }
    // only --output is left: everything else has asked on the start page
    let mut st = out.unwrap_or_default(); if let Some(Ok(s)) = mo2_spot(&pc()) { st.below = s.below(&st.dir); log(&format!("saving to {}, {} mods with faces below", st.dir.display(), st.below.len())); return Ok((s.open(&st), st, s.mods())); }
    let g = game_folder().ok_or(NO_GAME)?; if let Some(e) = home::wrong_game(&g) { return Err(e); } let lists = home::plain(&g, &pc()); log(&format!("game {}, lists {lists:?}, saving to {}", g.display(), st.dir.display()));
    Ok((setup::open(&g, &lists.dir, Some(&lists.ini), vec![g.join("Data")], &st), st, vec![]))
}
/// Where the log goes: beside the program, or into the user's own folder when Windows protects that place.
fn log_file() -> &'static Option<PathBuf> {
    static F: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    F.get_or_init(|| { let mut v: Vec<PathBuf> = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.into())).into_iter().collect(); if let Some(p) = std::env::var_os("LOCALAPPDATA") { v.push(PathBuf::from(p).join(save::ROOM)); }
        v.into_iter().enumerate().find_map(|(i, d)| { if i > 0 { let _ = std::fs::create_dir_all(&d); } let p = d.join("NPC Studio log.txt"); std::fs::OpenOptions::new().create(true).append(true).open(&p).ok()?;
            // only the newer half of a log that got long
            if let Ok(b) = std::fs::read(&p) { if b.len() > 1 << 20 { let at = b.len() / 2; let at = b[at..].iter().position(|c| *c == b'\n').map_or(at, |i| at + i + 1); let _ = std::fs::write(&p, &b[at..]); } } Some(p) }) })
}
/// Errors go to a log beside the program, and to a message box when nothing else could show them.
fn log(s: &str) { use std::io::Write; if let Some(p) = log_file() { if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{s}"); } } let _ = writeln!(std::io::stderr(), "{s}"); }
fn alert(s: &str) {
    log(s);
    #[cfg(windows)] unsafe { use windows_sys::Win32::UI::WindowsAndMessaging::*; let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>(); MessageBoxW(std::ptr::null_mut(), w(s).as_ptr(), w(ui::TITLE).as_ptr(), MB_OK | MB_ICONERROR); }
}
fn main() {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    log(&format!("--- start {t} v{} mo2={}", env!("CARGO_PKG_VERSION"), inside_mo2()));
    std::panic::set_hook(Box::new(|i| { let main = std::thread::current().name() == Some("main"); let s = format!("Something went wrong: {i}"); if main && !ui::CAUGHT.load(std::sync::atomic::Ordering::Relaxed) { alert(&format!("NPC Studio has to close, and changes you did not save are lost. What you saved is safe.\n\nPlease report this and send the file NPC Studio log.txt.\n\n{s}")) } else { log(&s) } }));
    if let Err(e) = run() { alert(&format!("NPC Studio could not open its window.\n\n{}\n\nDetails: {e}", ui::NO_GRAPHICS)); }
}
fn run() -> eframe::Result {
    let (tx, rx) = mpsc::channel::<Done>(); let queue = Arc::new(Queue::default());
    let opt = eframe::NativeOptions { viewport: eframe::egui::ViewportBuilder::default().with_inner_size(ui::START).with_min_inner_size([560.0, 354.0]).with_title(ui::TITLE).with_icon(eframe::egui::IconData { rgba: include_bytes!("../assets/icon.rgba").to_vec(), width: 64, height: 64 }), ..Default::default() };
    let q2 = queue.clone();
    eframe::run_native(ui::TITLE, opt, Box::new(move |cc| {
        let ctx = cc.egui_ctx.clone(); let tx2 = tx.clone();
        std::thread::spawn(move || {
            // where edits go: the welcome page shows it and waits for Start. Moving edits of an older version there can fail, and then the page says why
            let (mut spot, mut moved) = (None, 0); if greets() { let mut s = match std::panic::catch_unwind(find_spot).unwrap_or_else(|_| Err("The game could not be looked for. Details are in NPC Studio log.txt.".into())) { Ok(s) => s, Err(e) => { let _ = tx.send(Done::Failed(e)); ctx.request_repaint(); return; } }; let (go, start) = mpsc::channel(); let mut ask = !flag("--start") || !s.ready(); let mut wrong = None;
                loop { if ask { let _ = tx.send(ui::welcome(s, go.clone(), wrong.take())); ctx.request_repaint(); s = match start.recv() { Ok(s) => s, Err(_) => return }; }
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.settle())).unwrap_or_else(|_| Err("Something unexpected went wrong. Details are in NPC Studio log.txt".into())) { Ok(n) => { moved = n; for n in s.notes.drain(..) { log(&n); } break; } Err(e) => { for n in s.notes.drain(..) { log(&n); } log(&format!("the place to save is not ready: {e}")); wrong = Some(e); ask = true; } } }
                if let Some(g) = game_folder().filter(|_| arg("--spot").is_some()) { s.dir = if s.kind == Kind::Data { g.join("Data") } else { std::env::temp_dir().join("npcstudio pretended mod") }; s.game = g; } /* only the page was pretended */ let _ = tx.send(ui::settled()); if moved > 0 { log(&format!("{moved} people moved to {}", s.dir.display())); } spot = Some(s); }
            let core = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| open_game(spot.as_ref()))).unwrap_or_else(|_| Err("The load order could not be read. Details are in NPC Studio log.txt.".into())).and_then(|(g, s, m)| match s.safe.trouble() { Some(t) => Err(t), None => Ok((g, s, m)) }) {
                Ok((g, store, mods)) => { let people = people(&g, &store); let parts = g.db.all(b"HDPT").into_iter().filter_map(|k| head_part(&g.db, k)).filter(|h| h.flags & 1 != 0 && h.flags & 8 == 0 && h.has_mesh(&g.db)).collect(); let saved = Mutex::new(store.looks(&g.db)); let again: std::collections::HashMap<Key, Npc> = { let s = saved.lock().unwrap(); store.to_repair().into_iter().filter_map(|k| Some((k, s.get(&k)?.clone()))).collect() }; let faces = npcstudio::faces::counts(&g, &store); let names = npcstudio::places::names(&g.db); let places = people.iter().map(|p| (p.key, npcstudio::places::of_person(&g.db, &store, &names, p.key))).filter(|x| !x.1.is_empty()).collect(); let whose = npcstudio::whose::Whose::new(&g, &store, mods); Arc::new(Core { whose, spot, people, faces, places, parts, saved, pending: Mutex::new(again), store, game: g, cache: Cache::default() }) }
                Err(e) => { let _ = tx.send(Done::Failed(e)); ctx.request_repaint(); return; } };
            log(&format!("loaded {} plugins, {} archives, {} people, {} already in our mod, switched on: {}. problems: {:?} {:?}", core.game.db.plugins.len(), core.game.vfs.archives.len(), core.people.len(), core.saved.lock().unwrap().len(), !core.game.ours_off, core.game.vfs.problems, core.game.db.problems)); let _ = tx.send(Done::Ready(core.clone())); if moved > 0 { let _ = tx.send(ui::moved(moved)); } ctx.request_repaint(); { let (core, tx, ctx) = (core.clone(), tx.clone(), ctx.clone()); std::thread::spawn(move || { let t = std::time::Instant::now(); let hair = Mutex::new(vec![]); let v = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scene::misfits(&core.game, &core.cache, &core.store, &|k, h| if let Some(x) = npcstudio::hairs::other(&core.game, &core.store, k, h) { hair.lock().unwrap().push(x); }))).unwrap_or_default(); let _ = tx.send(Done::Apply(ui::hair_seen(hair.into_inner().unwrap_or_default()))); log(&format!("{} faces hidden by later plugins, looked for {:?}", v.len(), t.elapsed())); if !v.is_empty() { let _ = tx.send(Done::Misfits(v)); ctx.request_repaint(); } }); }
            for _ in 0..3 { let (core, q, tx, ctx) = (core.clone(), q2.clone(), tx.clone(), ctx.clone()); std::thread::spawn(move || loop {
                let job = { let mut j = q.jobs.lock().unwrap(); while j.is_empty() { j = q.bell.wait(j).unwrap(); } j.pop().unwrap() };
                let files = |h: &Head, small: bool| { let have = q.have.lock().unwrap().clone(); let mut f = npcstudio::render::read_files(&core.game.vfs, h, |f| have.contains(&(f.to_string(), small))); if small { npcstudio::render::shrink(&mut f); } f };
                let (g, c, st) = (&core.game, &core.cache, &core.store);
                let r = match job {
                    Job::Task(name, f) => { let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&core, &q))); match r { Ok(a) => Done::Apply(a), Err(_) => { log(&format!("a task failed: {name}")); continue; } } }
                    Job::Thumb(k) => Done::Thumb(k, guard(|| { let o = scene::load(g, c, st, k, core.look(k).is_some())?; let h = match core.look(k) { Some(n) => scene::dress(g, c, &o, &n, None), None => o }; let f = files(&h, true); Some((Box::new(h), f)) })),
                    Job::Open(k) => Done::Open(k, guard(|| { let mut o = scene::load(g, c, st, k, true)?; save::tidy(&mut o.npc); let mut h = scene::dress(g, c, &o, &core.look(k).unwrap_or_else(|| o.npc.clone()), None); scene::sharpen(g, c, &o, &mut h); let mut f = files(&h, false); f.extend(files(&o, false)); Some((Arc::new(o), Box::new(h), f)) })),
                    Job::Choice(gen, i, n, o) => Done::Choice(gen, i, guard(|| { let h = scene::dress(g, c, &o, &n, None);
                        if !scene::missing(g, &o, &h).is_empty() { return None; } let mut physics = false; for p in h.pieces.iter().filter(|p| p.new && o.exported) { physics |= npcstudio::nifw::Doc::parse(&g.vfs.read(&p.part.as_ref()?.model)?)?.physics().is_some(); }
                        let f = files(&h, true); Some((Box::new(h), f, physics, None)) })),
                    Job::Clothes(gen, i, n, o, piece, alone) => Done::Choice(gen, i, guard(|| { let h = scene::dress(g, c, &o, &n, None); let b = npcstudio::outfit::body(g, c, st, &n, &h.race); let one = if alone { b.alone(&h, piece, 0.8) } else { None }; let (h, look) = match one { Some(x) => x, None => { let h = b.under(&h, true)?; let look = b.view(&h, piece, 0.8); (h, look) } };
                        let moves = |f: &str| g.vfs.read(f).and_then(|d| npcstudio::nifw::Doc::parse(&d)).is_some_and(|d| d.physics().is_some()); let physics = b.worn.iter().zip(b.things.iter().skip(1)).any(|(w, t)| piece.is_none_or(|k| k == w.0) && moves(&t.mesh));
                        let f = files(&h, true); Some((Box::new(h), f, physics, Some(look))) })),
                };
                if tx.send(r).is_err() { return; } ctx.request_repaint();
            }); }
        });
        Ok(Box::new(ui::App::new(cc, rx, tx2, queue)?))
    }))
}
