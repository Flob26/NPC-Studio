//! Where edits are saved, worked out before anything is loaded: which mod manager is used, the folder, and what an older version left in the game's Data folder.
use crate::{home::{Lists, Mo2, Pc}, moving::{self, Came, Left}, save::{self, By, Store, PLUGIN}, settings::{self, inside, same, Settings, OURS, PICKED, STAGING}, setup::{self, Game}, vortex::{plain_name, Deployed, LIST}};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Arc, time::SystemTime};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { /// the game's own Data folder: only without a mod manager
    Data, /// our mod in Vortex's folder of mods
    Mod, /// a folder the user picked
    Folder, /// Vortex is used and no folder was picked yet
    Nowhere }
#[derive(Clone, Debug)]
pub struct Spot { pub game: PathBuf, pub lists: Lists, pub by: By, pub kind: Kind, /// where saves go; empty for `Nowhere`
    pub dir: PathBuf, /// Vortex's folder of mods, when known
    pub staging: Option<PathBuf>, /// people that an older version saved into Data and that will move to the new place
    pub old: usize, /// something the user has to know before starting; the program can start all the same
    pub warning: Option<String>, /// why it can't start
    pub trouble: Option<String>, /// our mod is in Vortex's folder, but Vortex did not put it into the game
    pub off: bool, /// for the log
    pub notes: Vec<String>, /// the folder for settings of all programs of this user
    local: PathBuf, /// Vortex started this program, so it is used for this game whatever the Data folder looks like
    from_vortex: bool, list: List, /// Vortex's list as it was read the last time, and the mark of that file
    seen: Option<Mark>, /// folders in staging: when they changed, and whether our plugin is in them
    folders: HashMap<std::ffi::OsString, (Option<SystemTime>, bool)>, /// what the user did, in words, until something else is chosen
    said: Option<String>, /// the page is only tried out
    pretended: bool, /// the MO2 that started this program
    mo2: Option<Mods> }
/// What has to be known about MO2. Its list of mods can't change while this program runs.
#[derive(Clone, Debug)]
struct Mods { at: Mo2, /// read its profile without its virtual file system
    stacked: bool, /// the switched-on mod that NPC Studio.esp comes from
    wins: Option<PathBuf>, /// a mod that has our faces already: where saving goes until the user picks a folder
    ours: Option<PathBuf> }
/// Vortex's list of what it put into the game.
#[derive(Clone, Debug, Default)]
enum List { #[default] None, /// it is there and can't be read
    Damaged, Read(Arc<Deployed>) }
/// What a folder is that the user picked.
enum Pick { /// saving goes where it would go without a choice
    Usual, Folder(PathBuf), /// our mod in Vortex's folder of mods
    Ours(PathBuf), /// a mod there that nothing of anyone is in yet
    Empty(PathBuf) }
type Mark = (Option<SystemTime>, u64);
fn mark(p: &Path) -> Option<Mark> { std::fs::metadata(p).ok().map(|m| (m.modified().ok(), m.len())) }
/// Vortex writes this into the folder it keeps its mods in.
const TAG: &str = "__vortex_staging_folder";
const DATA: &str = "This is the game's Data folder. Faces saved here replace files of your other mods. An empty folder outside of the game is safer";

impl Spot {
    pub fn find(game: &Path, lists: &Lists, pc: &Pc) -> Spot { Self::find_for(game, lists, pc, false) }
    /// `from_vortex`: Vortex started this program.
    pub fn find_for(game: &Path, lists: &Lists, pc: &Pc, from_vortex: bool) -> Spot {
        let mut s = Spot { game: game.into(), lists: lists.clone(), by: By::Other, kind: Kind::Data, dir: game.join("Data"), staging: None, old: 0, warning: None, trouble: None, off: false, notes: vec![], local: pc.local.clone(), from_vortex, list: List::None, seen: None, folders: HashMap::new(), said: None, pretended: false, mo2: None };
        s.again(); if s.trouble.is_some() && matches!(s.list, List::Damaged) { std::thread::sleep(std::time::Duration::from_millis(400)); s.seen = None; s.again(); } /* it may be written right now */ s
    }
    /// MO2 started this program. `stacked`: its profile is opened from outside instead.
    pub fn in_mo2(game: &Path, lists: &Lists, pc: &Pc, m: &Mo2, stacked: bool) -> Spot {
        let mut m = m.clone(); if cfg!(windows) { m.mods = m.mods.to_string_lossy().replace('/', "\\").into(); } let (wins, ours) = setup::ours(&m.prof, &m.mods);
        let mut s = Spot { game: game.into(), lists: lists.clone(), by: By::Mo2, kind: Kind::Nowhere, dir: PathBuf::new(), staging: None, old: 0, warning: None, trouble: None, off: false, notes: vec![], local: pc.local.clone(), from_vortex: false, list: List::None, seen: None, folders: HashMap::new(), said: None, pretended: false, mo2: Some(Mods { at: m, stacked, wins, ours }) }; s.again(); s
    }
    /// What a choice is remembered for: this copy of the game, or this MO2, as several can share a game.
    fn key(&self) -> &Path { self.mo2.as_ref().map_or(&self.game, |m| &m.at.mods) }
    /// Where the window for picking a folder opens.
    pub fn near(&self) -> PathBuf { if self.kind != Kind::Nowhere { self.dir.clone() } else { self.mo2.as_ref().map_or(&self.game, |m| &m.at.mods).clone() } }
    /// The folder for what belongs to this copy of the game and is not part of the mod.
    fn room(&self) -> PathBuf { let n = self.game.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Skyrim".into()); self.local.join(save::ROOM).join(format!("{n} {}", settings::short(&self.game))) }
    /// The folder for the originals and the last good copy of our mod in Vortex. A mod that was picked while it was new and empty has its own, so that nobody from an older mod comes back.
    fn beside(&self) -> PathBuf { let own = self.room().join(format!("mod {}", self.dir.file_name().unwrap_or_default().to_string_lossy())); if own.is_dir() { own } else { self.room() } }
    fn data(&self) -> PathBuf { self.game.join("Data") }
    fn deployed(&self) -> Option<&Arc<Deployed>> { match &self.list { List::Read(d) => Some(d), _ => None } }
    fn remember(&mut self, what: &[(&str, Option<&str>)]) { if let Err(e) = settings::remember(&self.local, &self.game, what) { let n = format!("the settings could not be written: {e}"); if !self.notes.contains(&n) { self.notes.push(n); } } }
    /// Look again: things may have changed in Vortex. Quick enough for once a second. True when something is different.
    pub fn again(&mut self) -> bool {
        if self.pretended { return false; }
        let state = |s: &Spot| (s.by, s.kind, s.dir.clone(), s.staging.clone(), s.old, s.warning.clone(), s.trouble.clone()); let was = state(self); let data = self.data();
        if self.game.as_os_str().is_empty() || !data.is_dir() { self.trouble = Some("Skyrim Special Edition was not found. Press Change and pick the folder with SkyrimSE.exe in it".into()); return was != state(self); }
        if let Some(m) = &self.mo2 {
            (self.trouble, self.warning) = (None, self.said.clone()); let picked = Settings::read(&self.local).folder(&m.at.mods, PICKED);
            (self.kind, self.dir) = picked.or_else(|| m.ours.clone()).map_or((Kind::Nowhere, PathBuf::new()), |p| (Kind::Folder, p));
            if self.kind == Kind::Folder { self.trouble = if self.dir.is_dir() { m.other(&self.dir) } else { Some(format!("The folder you picked, {}, can't be found. Pick another folder", self.dir.display())) }; } return was != state(self);
        }
        // the list has a line for every file of every mod: it is only read when it changed
        let now = mark(&data.join(LIST)); if now.is_none() { self.list = List::None; } else if now != self.seen { self.list = Deployed::read(&data).map_or(List::Damaged, |d| List::Read(Arc::new(d))); } self.seen = now;
        let set = Settings::read(&self.local); let known = set.folder(&self.game, STAGING).filter(|p| p.is_dir()); let ours = set.get(&self.game, OURS); let list = self.deployed().cloned(); self.staging = list.as_ref().map(|l| l.staging.clone()).or(known);
        self.by = if !matches!(self.list, List::None) || self.staging.is_some() || self.from_vortex { By::Vortex } else { By::Other }; (self.trouble, self.warning, self.off) = (None, None, false);
        let why = if self.by == By::Other { None } else { match (&self.list, &self.staging) {
            (List::Damaged, _) => Some("Vortex's list of the files in the game can't be read. In Vortex, open Mods, press the ... button and choose Manual apply (Deploy). Then this page goes on".to_string()),
            (List::None, Some(_)) => Some("Vortex has taken all mods out of the game right now. In Vortex, open Mods, press the ... button and choose Manual apply (Deploy). Then this page goes on".into()),
            (List::None, None) => Some("Vortex has not put any mods into the game yet. In Vortex, open Mods, press the ... button and choose Manual apply (Deploy). Then this page goes on".into()),
            (List::Read(d), _) if !d.staging.is_dir() => Some(format!("The folder where Vortex keeps your mods, {}, can't be found. Is its drive connected?", d.staging.display())), _ => None } };
        let picked = set.folder(&self.game, PICKED); let within = |p: &Path| self.staging.as_ref().is_some_and(|s| inside(p, s));
        (self.kind, self.dir) = match picked {
            Some(p) if !within(&p) => { if p.is_dir() || p.parent().is_some_and(|u| u.is_dir()) { self.warning = why; } else { self.trouble = Some(format!("The folder you picked, {}, can't be found. Is its drive connected? You can also pick another folder", p.display())); } (Kind::Folder, p) }
            p if self.by == By::Vortex => { self.trouble = why; match self.ours(ours.as_deref(), p.filter(|p| p.is_dir())) { Some(p) => (Kind::Mod, p), None => (Kind::Nowhere, PathBuf::new()) } }
            _ => { self.warning = Some(DATA.into()); (Kind::Data, data.clone()) }
        };
        if let (Kind::Mod, Some(l)) = (self.kind, &list) { let n = self.dir.file_name().unwrap_or_default().to_string_lossy(); self.off = has_ours(&self.dir) && !l.files.values().any(|p| p.source.eq_ignore_ascii_case(&n)); /* nothing is in the game from a mod that is still empty */ if self.off { self.warning = Some(format!("Your mod \"{}\" is switched off in Vortex, or not deployed yet. Enable it there and deploy, or your faces will not be in the game", plain_name(&n))); } }
        if let Some(l) = &list { let (s, n) = (l.staging.to_string_lossy().into_owned(), self.dir.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|_| self.kind == Kind::Mod)); let mut v = vec![(STAGING, Some(s.as_str()))]; if n.is_some() { v.push((OURS, n.as_deref())); } if self.trouble.is_none() { self.remember(&v); } }
        // what an older version left
        let room = self.room(); let left = if self.fresh() { moving::left(&data, list.as_deref()) } else { Left::Nothing }; self.old = moving::waiting(&room).unwrap_or(0) + match left { Left::Edits(_, n) if !moving::cut_off(&room) => n, _ => 0 };
        let mut more = vec![]; if left == Left::Damaged { more.push("The game's Data folder has an NPC Studio.esp from an earlier version that can't be read. NPC Studio leaves it alone, so the faces in it do not move along".to_string()); }
        if self.old > 0 && self.kind != Kind::Nowhere && moving::people(&moving::seat(&self.as_seen(), PLUGIN)).unwrap_or(0) > 0 && !moving::arrived(&room, &self.as_seen()) { more.push(format!("Your mod has edits already, so the {} from the earlier version will not be mixed in. They are kept in {}", if self.old == 1 { "one".into() } else { self.old.to_string() }, room.display())); self.old = 0; }
        more.extend(self.said.clone()); if !more.is_empty() { self.warning = Some(self.warning.take().into_iter().chain(more).collect::<Vec<_>>().join(". ")); }
        was != state(self)
    }
    /// Can what is in Data be older than the place that saving uses? A copy that the user made of a folder they picked is no older version.
    fn fresh(&self) -> bool { match self.kind { Kind::Data => false, Kind::Folder => !self.dir.join(PLUGIN).is_file(), _ => true } }
    /// Our mod in Vortex's folder of mods: the one that is in the game, one the user picked there, the one from last time, else the newest.
    fn ours(&mut self, last: Option<&str>, picked: Option<PathBuf>) -> Option<PathBuf> {
        let staging = self.staging.clone()?; if let Some(p) = self.deployed().and_then(|l| l.files.get(&crate::norm(PLUGIN))).map(|p| staging.join(&p.source)).filter(|p| p.is_dir()) { return Some(p); }
        if picked.is_some() { return picked; } if let Some(p) = last.map(|n| staging.join(n)).filter(|p| has_ours(p)) { return Some(p); }
        let mut now = HashMap::new(); let mut found: Vec<PathBuf> = vec![];
        for e in std::fs::read_dir(&staging).ok()?.flatten() {
            let n = e.file_name(); let name = n.to_string_lossy().to_lowercase(); if name.ends_with(".installing") { continue; } let Ok(m) = e.metadata() else { continue }; if !m.is_dir() { continue; } let t = m.modified().ok();
            // thousands of folders: only those that changed, and what is called like our mod
            let hit = match self.folders.get(&n) { Some((old, hit)) if *old == t && t.is_some() && !name.starts_with("npc studio") => *hit, _ => has_ours(&e.path()) }; if hit { found.push(e.path()); } now.insert(n, (t, hit));
        }
        self.folders = now; let age = |p: &PathBuf| [PLUGIN.to_string(), format!("{PLUGIN}{}", moving::NOTE)].iter().filter_map(|f| std::fs::metadata(p.join(f)).ok()?.modified().ok()).max(); found.sort_by_key(|p| (age(p), std::fs::metadata(p).and_then(|m| m.modified()).ok(), p.clone())); found.pop()
    }
    /// What saving works with.
    pub fn store(&self) -> Store { let mut s = self.as_seen(); if s.vortex.is_some() { if let Some(d) = Deployed::read(&self.data()) { s.vortex = Some(Arc::new(d)); } } crate::vortex::fill(&mut s, &self.game, &self.lists.dir); if self.mo2.is_some() { s.below = self.below(&s.dir); } s }
    /// MO2's mods with faces, without the one that is saved into.
    pub fn below(&self, dir: &Path) -> Vec<PathBuf> { self.mo2.as_ref().map(|m| setup::face_mods(&m.at.prof, &m.at.mods, &m.at.over, dir)).unwrap_or_default() }
    /// All of MO2's switched-on mods, highest priority first; empty without MO2.
    pub fn mods(&self) -> Vec<PathBuf> { self.mo2.as_ref().map(|m| setup::mods_on(&m.at.prof, &m.at.mods, &m.at.over)).unwrap_or_default() }
    /// The same with Vortex's list as it was read the last time.
    fn as_seen(&self) -> Store {
        let ours = self.kind == Kind::Mod; let vortex = self.deployed().filter(|_| ours).cloned();
        Store { by: self.by, dir: self.dir.clone(), plugin: PLUGIN.into(), own_folder: self.kind != Kind::Data, vortex, side: if ours { self.beside() } else { PathBuf::new() }, ..Default::default() }
    }
    /// The game as it is with our mod on top.
    pub fn open(&self, st: &Store) -> Game { if let Some(m) = self.mo2.as_ref().filter(|m| m.stacked) { return setup::open_mo2(&self.game, m.at.mods.parent().unwrap_or(&m.at.mods), &m.at.prof.file_name().unwrap_or_default().to_string_lossy(), st); } setup::open(&self.game, &self.lists.dir, Some(&self.lists.ini), vec![self.game.join("Data")], st) }
    pub fn ready(&self) -> bool { self.kind != Kind::Nowhere && self.trouble.is_none() }
    /// Save into this folder from now on; None: back to the usual place. Remembered for the next start, for this game.
    pub fn choose(&mut self, dir: Option<&Path>) -> Result<(), String> {
        let had = if matches!(self.kind, Kind::Mod | Kind::Folder) { (self.dir.clone(), moving::people(&moving::seat(&self.as_seen(), PLUGIN)).unwrap_or(0)) } else { Default::default() };
        let pick = match dir { None => Pick::Usual, Some(d) => self.fits(d)? }; let text = match &pick { Pick::Folder(p) | Pick::Empty(p) => Some(p.to_string_lossy().into_owned()), _ => None }; let name = match &pick { Pick::Ours(p) | Pick::Empty(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()), _ => None };
        // the one from last time that Vortex emptied gets its people back; any other empty mod is a clean start
        if let (Pick::Empty(_), Some(n)) = (&pick, &name) { let room = self.room(); let last = Settings::read(&self.local).get(&self.game, OURS).is_some_and(|l| l.eq_ignore_ascii_case(n)); if !last && ["last good", "originals"].iter().any(|d| room.join(d).is_dir()) { let own = room.join(format!("mod {n}")); std::fs::create_dir_all(&own).map_err(|e| save::safe::why(&own, &e).replace("then save again", "then try again"))?; } }
        // only in memory it would be forgotten at the next start, and that start would save somewhere else
        let mut what = vec![(PICKED, text.as_deref())]; if name.is_some() { what.push((OURS, name.as_deref())); } settings::remember(&self.local, self.key(), &what).map_err(|e| format!("NPC Studio could not write down your choice: {e}"))?;
        self.said = None; self.again(); if had.1 > 0 && !same(&had.0, &self.dir) && moving::people(&moving::seat(&self.as_seen(), PLUGIN)).unwrap_or(0) == 0 { self.said = Some(format!("The {} you edited before {} in {}", if had.1 == 1 { "person".into() } else { format!("{} people", had.1) }, if had.1 == 1 { "stays" } else { "stay" }, had.0.display())); self.again(); } Ok(())
    }
    /// Can faces be saved there?
    fn fits(&self, d: &Path) -> Result<Pick, String> {
        let data = self.data(); let no = |t: &str| Err(t.to_string()); if !d.is_absolute() { return no("Pick a folder on this PC"); } if d.is_file() { return no("That is a file. Pick a folder"); }
        if let Some(m) = &self.mo2 {
            let mods = &m.at.mods; if !inside(d, mods) { return Err(format!("MO2 does not see that folder. Pick the folder of an empty mod in {}", mods.display())); } if same(d, mods) { return no("That is the folder where MO2 keeps all your mods. Pick the folder of an empty mod in it"); }
            let Some(p) = mod_with(d, mods) else { return no(MISSING) }; if let Some(t) = m.other(&p) { return Err(t); } if !has_ours(&p) { foreign_files(&p)?; } writable(&p)?; return Ok(Pick::Folder(p));
        }
        if same(d, &data) { return if self.by == By::Vortex { no("That is the game's Data folder. Vortex looks after it and would ask about every face saved there. Pick the folder of an empty mod instead") } else { Ok(Pick::Usual) }; }
        if inside(d, &data) { return no("That folder is inside the game's Data folder. Pick one outside of it"); } if same(d, &self.game) { return no("That is the folder of the game itself. Pick another one, or make a new folder"); } if inside(&self.game, d) { return no("The game itself is inside that folder. Pick another one, or make a new folder"); } if d.parent().is_none() { return no("That is a whole drive. Pick a folder on it, or make a new one"); }
        // a folder of mods that Vortex marked as its own
        let staging = self.staging.clone(); let tag = d.ancestors().find(|a| a.join(TAG).is_file()).map(|a| a.to_path_buf()); let foreign = tag.filter(|t| !staging.as_ref().is_some_and(|s| same(s, t)));
        if let Some(t) = foreign { let ours = std::fs::read_to_string(t.join(TAG)).ok().and_then(|s| crate::vortex::parse(&s)).is_some_and(|j| matches!(j, crate::vortex::Json::Object(o) if o.iter().any(|(k, v)| k == "game" && *v == crate::vortex::Json::Text("skyrimse".into())))); return if ours && staging.is_none() { no("That folder belongs to Vortex, but Vortex has no mods in this game right now. In Vortex, open Mods, press the ... button and choose Manual apply (Deploy) first") } else { no("That folder belongs to Vortex, but not for this game. Pick another folder") }; }
        if let Some(s) = staging.filter(|s| inside(d, s)) {
            if same(d, &s) { return no("That is the folder where Vortex keeps all your mods. Pick the folder of an empty mod in it"); }
            let Some(m) = mod_with(d, &s) else { return no(MISSING) };
            if let Some(n) = self.deployed().and_then(|l| l.owner(PLUGIN)).filter(|n| !same(&s.join(n), &m)) { return Err(format!("Vortex has another NPC Studio mod in the game: {}. Switch that one off in Vortex first", plain_name(n))); }
            if has_ours(&m) { return Ok(Pick::Ours(m)); } foreign_files(&m)?; writable(&m)?; return Ok(Pick::Empty(m));
        }
        if d.is_dir() && !d.join(PLUGIN).is_file() { foreign_files(d)?; } writable(d)?; Ok(Pick::Folder(d.into()))
    }
    /// Old edits leave Data. Without Vortex's list nobody can tell whose files are there.
    fn take_out(&mut self) -> Result<(), String> { let room = self.room(); if !moving::cut_off(&room) && (moving::waiting(&room).is_some() || !self.fresh()) { return Ok(()); } if self.by == By::Vortex && self.deployed().is_none() { return match moving::left(&self.data(), None) { Left::Edits(..) => Err("An earlier version saved faces into the game's Data folder, and they can only be moved while Vortex has your mods in the game. In Vortex, open Mods, press the ... button and choose Manual apply (Deploy). Then start again".into()), _ => Ok(()) }; } let mut n = vec![]; let r = moving::take_out(&self.data(), &room, self.deployed().map(|d| &**d), &mut n); self.notes.extend(n); r }
    /// Right before loading: bring old edits to the new place. How many people moved.
    pub fn settle(&mut self) -> Result<usize, String> {
        if self.pretended { return Ok(0); } self.again(); if let Some(t) = &self.trouble { return Err(t.clone()); } if self.kind == Kind::Nowhere { return Err("NPC Studio has no place to save yet".into()); } if self.mo2.is_some() { return Ok(0); } let mut moved = 0;
        // twice: something can wait from an earlier start, and Data can have more
        for _ in 0..2 { self.take_out()?; let mut n = vec![]; let r = moving::bring_in(&self.room(), &self.store(), &mut n); self.notes.extend(n); match r? { Came::In(n) => moved += n, Came::Kept(n, p) => self.notes.push(format!("{n} people were not mixed in, they are kept in {}", p.display())), Came::Nothing => break } }
        self.again(); Ok(moved)
    }
    /// For trying the page out: `--spot data|folder|none|mod|warning|trouble`.
    pub fn pretend(&mut self, w: &str) {
        self.pretended = true; let s = PathBuf::from("E:\\Skyrim Modding\\Vortex Staging"); let ours = s.join("NPC Studio Output"); self.game = "E:\\SteamLibrary\\steamapps\\common\\Skyrim Special Edition".into(); self.dir = self.game.join("Data"); self.warning = (w == "data").then(|| DATA.into());
        match w { "folder" => { self.kind = Kind::Folder; self.dir = "D:\\My mods\\NPC faces".into(); } "none" => { self.by = By::Vortex; self.kind = Kind::Nowhere; self.dir = PathBuf::new(); self.staging = Some(s); } "mod" | "warning" => { self.by = By::Vortex; self.kind = Kind::Mod; self.staging = Some(s); self.dir = ours; if w == "warning" { self.warning = Some("Your mod \"NPC Studio Output\" is switched off in Vortex. Switch it on, or your faces will not be in the game".into()); } }
            "trouble" => self.trouble = Some("Vortex has taken all mods out of the game right now. In Vortex, open Mods, press the ... button and choose Manual apply (Deploy). Then start again".into()), _ => {} }
    }
}
impl Mods {
    /// Two mods with our plugin: the game only sees the upper one, and its people would end up in the other.
    fn other(&self, d: &Path) -> Option<String> { let w = self.wins.as_ref().filter(|w| !same(w, d))?; Some(format!("MO2 has another NPC Studio mod switched on: {}. Close NPC Studio, untick that mod, and start again. Or pick its folder here", w.file_name().unwrap_or_default().to_string_lossy())) }
}
const MISSING: &str = "That folder does not exist yet. Make it first, then pick it";
/// The mod that a folder belongs to, in a folder of mods.
fn mod_with(d: &Path, mods: &Path) -> Option<PathBuf> { let r = settings::real(d); let first = r.strip_prefix(settings::real(mods)).ok()?.components().next()?.as_os_str().to_string_lossy().to_lowercase(); std::fs::read_dir(mods).ok()?.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == first).map(|e| e.path()) }
/// Our plugin is in this mod, or a note that says where Vortex moved it.
fn has_ours(m: &Path) -> bool { m.join(PLUGIN).is_file() || m.join(format!("{PLUGIN}{}", moving::NOTE)).is_file() }
/// Another mod lives in this folder: its files would get mixed up with ours.
fn foreign_files(d: &Path) -> Result<(), String> {
    let end = |n: &str, e: &[&str]| { let n = n.to_lowercase(); let n = n.strip_suffix(moving::NOTE).unwrap_or(&n).to_string(); e.iter().any(|e| n.ends_with(e)) }; let names = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).collect::<Vec<_>>();
    let plugin = names(d).into_iter().find(|n| end(&n.0, &[".esp", ".esm", ".esl", ".bsa"])).map(|n| n.0); let faces = save::find_dir(d, "meshes\\actors\\character\\facegendata\\facegeom").is_some_and(|g| names(&g).iter().any(|p| names(&p.1).iter().any(|n| end(&n.0, &[".nif"]))));
    if plugin.is_none() && !faces { return Ok(()); } Err(format!("Another mod is in that folder ({}). Pick an empty folder, or make a new one", plugin.unwrap_or_else(|| "it has faces of its own".into())))
}
/// Make the folder when it is not there, and try a small file in it.
fn writable(d: &Path) -> Result<(), String> {
    let e = |x: std::io::Error| match x.kind() { std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => format!("Windows does not let NPC Studio write into {}. Pick another folder", d.display()), std::io::ErrorKind::StorageFull => format!("The drive with {} is full", d.display()), _ => format!("{} can't be used: {x}", d.display()) };
    std::fs::create_dir_all(d).map_err(e)?; let t = d.join("NPC Studio test.tmp"); let r = std::fs::write(&t, b"NPC Studio").and_then(|_| std::fs::read(&t)); let _ = std::fs::remove_file(&t); if r.map_err(e)? == b"NPC Studio" { Ok(()) } else { Err(format!("{} does not keep what is written into it. Pick another folder", d.display())) }
}
/// How our saved mod stands in Vortex, read from its list on disk. Cheap enough for every two seconds while the finish screen is open.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Standing { /// people whose saved face is not in the game yet: Vortex has to deploy
    pub waiting: usize, /// our mod is not deployed at all: it is switched off, or Vortex has not deployed since it was added
    pub off: bool, /// mods in Vortex whose files lie over ours, and for how many people
    pub beaten: Vec<(String, usize)>, /// NPC Studio.esp is switched on in Vortex's plugin list
    pub plugin_on: bool, /// people in our mod whose face files are gone, for example because the mod was reinstalled
    pub lost: usize }
#[cfg(test)]
mod tests {
    use super::*;
    const F: &str = "meshes/actors/character/facegendata/facegeom/skyrim.esm/00013bab.nif";
    const AT: &str = "meshes\\actors\\character\\facegendata\\facegeom\\skyrim.esm\\00013bab.nif";
    const ALPHA: &str = "Alpha-1-1-0-1700000000";
    struct Pc2 { root: PathBuf, game: PathBuf, staging: PathBuf, lists: Lists, pc: Pc }
    impl Drop for Pc2 { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.root); } }
    fn put(p: PathBuf, b: &[u8]) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b).unwrap(); }
    /// A game, and two mods in Vortex with a face for the same person. The second one wins; the first is still there with its plugin.
    fn rig(n: &str) -> Pc2 {
        let root = std::env::temp_dir().join(format!("nps-spot-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&root); let (game, staging) = (root.join("game"), root.join("staging")); put(game.join("SkyrimSE.exe"), b""); put(staging.join(TAG), b"{\"instance\":\"x\",\"game\":\"skyrimse\"}");
        for (m, b) in [("Alpha-1-1-0-1700000000", "alpha"), ("Beta-2-1-0-1700000000", "beta")] { put(staging.join(m).join(F), b.as_bytes()); } put(staging.join(ALPHA).join("Alpha.esp"), b"TES4"); let pc = Pc { local: root.join("local"), docs: root.join("docs") }; let lists = crate::home::plain(&game, &pc); let r = Pc2 { root, game, staging, lists, pc }; r.deploy(&[("Beta-2-1-0-1700000000", F), (ALPHA, "Alpha.esp")]); r
    }
    impl Pc2 {
        fn deploy(&self, v: &[(&str, &str)]) {
            let data = self.game.join("Data"); let mut l = vec![]; for (m, f) in v { let to = data.join(f); std::fs::create_dir_all(to.parent().unwrap()).unwrap(); let _ = std::fs::remove_file(&to); std::fs::hard_link(self.staging.join(m).join(f), &to).unwrap(); l.push(format!("{{\"relPath\":\"{}\",\"source\":\"{m}\",\"target\":\"\",\"time\":0}}", f.replace('/', "\\\\"))); }
            put(data.join(LIST), format!("{{\"stagingPath\":\"{}\",\"deploymentMethod\":\"hardlink_activator\",\"files\":[{}]}}", self.staging.to_string_lossy().replace('\\', "\\\\"), l.join(",")).as_bytes());
        }
        fn spot(&self) -> Spot { Spot::find(&self.game, &self.lists, &self.pc) }
    }
    /// A plugin of ours with one person in it, the way it lies on disk.
    fn ours() -> Vec<u8> {
        let sub = |t: &[u8], b: &[u8]| { let mut v = t.to_vec(); v.extend((b.len() as u16).to_le_bytes()); v.extend(b); v }; let rec = |t: &[u8], id: u32, b: &[u8]| { let mut v = t.to_vec(); v.extend((b.len() as u32).to_le_bytes()); v.extend(0u32.to_le_bytes()); v.extend(id.to_le_bytes()); v.extend([0; 8]); v.extend(b); v };
        let head = [sub(b"HEDR", &[0; 12]), sub(b"MAST", b"Skyrim.esm\0"), sub(b"DATA", &[0; 8])].concat(); let who = rec(b"NPC_", 0x13bab, &sub(b"EDID", b"Ysolda\0")); let mut g = b"GRUP".to_vec(); g.extend((who.len() as u32 + 24).to_le_bytes()); g.extend(b"NPC_"); g.extend([0; 12]); g.extend(who); [rec(b"TES4", 0, &head), g].concat()
    }
    #[test]
    fn empty_mod_in_vortex() {
        let r = rig("empty"); let mut s = r.spot(); assert_eq!((s.by, s.kind, s.ready()), (By::Vortex, Kind::Nowhere, false)); assert!(s.trouble.is_none());
        let m = r.staging.join("NPC Studio Output"); assert!(s.choose(Some(&m)).unwrap_err().contains("does not exist yet")); assert!(!m.exists()); assert!(s.choose(Some(&r.game.join("Data"))).unwrap_err().contains("Data folder")); assert!(!s.ready()); assert!(s.choose(Some(&r.staging.join("Alpha-1-1-0-1700000000"))).unwrap_err().contains("Another mod"));
        std::fs::create_dir(&m).unwrap(); s.choose(Some(&m)).unwrap();
        // the same at the next start, with nothing to warn about while it is empty
        for s in [s, r.spot()] { assert_eq!((s.kind, &s.dir, s.ready(), s.off, &s.warning), (Kind::Mod, &m, true, false, &None)); let st = s.store(); assert!(st.own_folder && !st.alone()); let v: Vec<String> = st.under(AT).iter().map(|d| st.label(d)).collect(); assert_eq!(v, ["Beta", "Alpha"], "both faces to choose from, the one in the game first"); }
        // saved, not deployed: now it is worth a word. Deployed: all good, and still both faces
        put(m.join(PLUGIN), &ours()); put(m.join(F), b"mine"); assert!(r.spot().off); r.deploy(&[("NPC Studio Output", F), ("NPC Studio Output", PLUGIN), (ALPHA, "Alpha.esp")]); let s = r.spot(); assert_eq!((s.kind, &s.dir, s.off, &s.warning), (Kind::Mod, &m, false, &None));
    }
    /// Started from MO2: nothing is made or picked for the user, and only a mod of its own will do.
    #[test]
    fn empty_mod_in_mo2() {
        let r = rig("mo2"); let i = r.root.join("mo2"); let mods = i.join("mods"); let prof = i.join("profiles/P"); let list = |t: &str| put(prof.join("modlist.txt"), t.as_bytes()); list("+Alpha\n-Old\n"); put(mods.join("Alpha").join(F), b"alpha"); std::fs::create_dir_all(i.join("overwrite")).unwrap();
        let m = Mo2 { ini: i.join("ModOrganizer.ini"), mods: mods.clone(), over: i.join("overwrite"), game: None, prof: prof.clone() }; let lists = Lists { dir: prof.clone(), ini: prof.join("skyrim.ini") }; let spot = || Spot::in_mo2(&r.game, &lists, &r.pc, &m, true); let mut s = spot();
        assert_eq!((s.by, s.kind, s.ready(), s.near()), (By::Mo2, Kind::Nowhere, false, mods.clone())); assert!(s.settle().is_err()); assert!(!mods.join("NPC Studio Output").exists(), "nothing is made by itself");
        let mut no = |p: PathBuf, t: &str| { let e = s.choose(Some(&p)).unwrap_err(); assert!(e.contains(t), "{}: {e}", p.display()); assert!(!s.ready()); }; no(r.game.join("Data"), "does not see"); no(i.join("overwrite"), "does not see"); no(r.root.join("else"), "does not see"); no(mods.clone(), "all your mods"); no(mods.join("Alpha"), "Another mod"); no(mods.join("Faces"), "does not exist yet"); assert!(!mods.join("Faces").exists());
        // an empty mod under any name, remembered, with the other mods to choose faces from, and backups inside it as before
        let f = mods.join("Faces"); put(f.join("meta.ini"), b"[General]"); let mut s = spot(); s.choose(Some(&f)).unwrap(); for mut s in [s, spot()] { assert_eq!(s.settle(), Ok(0)); assert_eq!((s.kind, &s.dir, s.ready(), &s.warning), (Kind::Folder, &f, true, &None)); let st = s.store(); assert_eq!((st.by, st.own_folder, st.below.clone(), st.side.as_os_str().is_empty()), (By::Mo2, true, vec![mods.join("Alpha")], true)); }
        // Vortex with the same game knows nothing of it
        assert_eq!(r.spot().kind, Kind::Nowhere);
        // the mod was deleted: it does not come back by itself
        std::fs::remove_dir_all(&f).unwrap(); let mut s = spot(); assert!(!s.ready() && s.trouble.as_ref().unwrap().contains("can't be found")); s.choose(None).unwrap(); assert_eq!(s.kind, Kind::Nowhere);
        // a mod with our faces from an older version stands in the field; with another one switched on it has to be cleared up first
        put(mods.join("Old").join(PLUGIN), &ours()); let s = spot(); assert_eq!((&s.dir, s.ready()), (&mods.join("Old"), true)); std::fs::create_dir_all(&f).unwrap(); list("+Alpha\n+Old\n+Faces\n"); let mut s = spot(); assert_eq!((&s.dir, s.ready()), (&mods.join("Old"), true)); assert!(s.choose(Some(&f)).unwrap_err().contains("switched on: Old")); assert!(s.ready());
    }
    /// Edits of 1.0.0 in Data: they go into the picked mod in one go, and the mod they came to lie over is whole again.
    #[test]
    fn old_edits_into_an_empty_mod() {
        let r = rig("old"); let data = r.game.join("Data"); let m = r.staging.join("NPC Studio Output"); std::fs::create_dir(&m).unwrap(); put(data.join("NPC Studio/originals").join(F), b"beta"); std::fs::remove_file(data.join(F)).unwrap(); put(data.join(F), b"mine"); put(data.join(PLUGIN), &ours());
        let mut s = r.spot(); assert_eq!(s.old, 1); s.choose(Some(&m)).unwrap(); assert_eq!(s.settle(), Ok(1)); let read = |p: PathBuf| std::fs::read(p).unwrap(); assert_eq!(read(m.join(F)), b"mine"); assert_eq!(read(m.join(PLUGIN)), ours()); assert_eq!(read(data.join(F)), b"beta"); assert_eq!(read(r.staging.join("Beta-2-1-0-1700000000").join(F)), b"beta"); assert!(!data.join(PLUGIN).exists() && !data.join("NPC Studio").exists()); assert_eq!(r.spot().settle(), Ok(0));
    }
    /// A new empty mod starts without the people of the last one; the same mod, emptied by Vortex, gets them back.
    #[test]
    fn clean_start_in_a_new_mod() {
        let r = rig("clean"); let [a, b] = ["NPC Studio Output", "NPC Studio Output 2"].map(|n| r.staging.join(n)); for m in [&a, &b] { std::fs::create_dir(m).unwrap(); }
        let people = |s: &Spot| { let st = s.store(); st.prepare(); assert_eq!(st.safe.trouble(), None); moving::people(&s.dir.join(PLUGIN)).unwrap_or(0) }; let mut s = r.spot(); s.choose(Some(&a)).unwrap(); assert_eq!(people(&s), 0);
        put(a.join(PLUGIN), &ours()); let old = s.store().own(); put(old.join("last good").join(PLUGIN), &ours()); put(old.join("originals").join(F), b"beta");
        s.choose(Some(&b)).unwrap(); let own = s.store().own(); assert_ne!(own, old); for s in [s, r.spot()] { assert_eq!((&s.dir, s.store().own(), people(&s)), (&b, own.clone(), 0)); }
        // back to the first one: everything of it is still there, also after Vortex emptied it
        let mut s = r.spot(); s.choose(Some(&a)).unwrap(); assert_eq!((s.store().own(), people(&s)), (old.clone(), 1)); std::fs::remove_file(a.join(PLUGIN)).unwrap(); let mut s = r.spot(); assert_eq!(s.kind, Kind::Nowhere); s.choose(Some(&a)).unwrap(); assert_eq!((s.store().own(), people(&s)), (old, 1)); std::fs::remove_file(a.join(PLUGIN)).unwrap(); assert_eq!(people(&r.spot()), 1);
        // and the second one has a last good copy of its own
        put(own.join("last good").join(PLUGIN), &ours()); s.choose(Some(&b)).unwrap(); assert_eq!((s.store().own(), people(&s)), (own, 1));
    }
    #[test]
    fn data_folder_is_warned_about() {
        let r = rig("data"); std::fs::remove_file(r.game.join("Data").join(LIST)).unwrap(); let mut s = r.spot(); assert_eq!((s.kind, s.ready()), (Kind::Data, true)); assert_eq!(s.warning.as_deref(), Some(DATA)); let d = r.root.join("faces"); s.choose(Some(&d)).unwrap(); assert_eq!((s.kind, &s.warning), (Kind::Folder, &None)); s.choose(Some(&r.game.join("Data"))).unwrap(); assert_eq!(s.warning.as_deref(), Some(DATA));
    }
}
