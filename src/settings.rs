//! What the program remembers between starts, for each copy of the game: `settings.txt` in its own folder, made to be read by a person. A missing or damaged file only means that nothing is remembered.
use std::{io::Write, path::{Path, PathBuf}};

/// The folder the user picked for the saved faces.
pub const PICKED: &str = "saves to";
/// Vortex's folder of mods, and the name of our mod's folder in it, as last seen.
pub const STAGING: &str = "vortex staging";
pub const OURS: &str = "vortex mod";
const GAME: &str = "game";
const HEAD: &str = "# What NPC Studio remembers, for each copy of the game. Without this file it starts over: nothing you saved is lost.";

/// Two ways of writing the same folder: capitals, slashes and links do not count.
pub fn same(a: &Path, b: &Path) -> bool { flat(a) == flat(b) || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b) }
fn flat(p: &Path) -> String { let s = p.to_string_lossy(); if cfg!(windows) { let s = s.replace('/', "\\").to_lowercase(); s.strip_prefix("\\\\?\\").unwrap_or(&s).trim_end_matches('\\').into() } else { s.trim_end_matches('/').into() } }
/// Below this folder, or the folder itself. Folders that do not exist yet are compared by the nearest one that does.
pub fn inside(p: &Path, d: &Path) -> bool { real(p).starts_with(real(d)) }
pub fn real(p: &Path) -> PathBuf {
    let mut rest = vec![]; let mut at = p; loop {
        if let Ok(r) = std::fs::canonicalize(at) { let mut r = if rest.is_empty() { r } else { rest.iter().rev().fold(r, |r, n| r.join(n)) }; if cfg!(windows) { r = PathBuf::from(r.to_string_lossy().to_lowercase()); } return r; }
        match (at.parent(), at.file_name()) { (Some(u), Some(n)) => { rest.push(n.to_os_string()); at = u; } _ => return if cfg!(windows) { flat(p).into() } else { p.into() } }
    }
}
/// A few letters that stand for a folder, the same at every start.
pub fn short(p: &Path) -> String { let n = real(p).to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)); format!("{:08x}", (n >> 32) as u32 ^ n as u32) }

#[derive(Default, Debug)]
pub struct Settings { /// the lines before the first game, then each game with its lines
    games: Vec<(String, Vec<(String, String)>)> }
fn file(local: &Path) -> PathBuf { local.join(crate::save::ROOM).join("settings.txt") }
impl Settings {
    pub fn read(local: &Path) -> Settings { std::fs::read(file(local)).map(|b| Self::parse(&String::from_utf8_lossy(&b))).unwrap_or_default() }
    /// Lines that make no sense are left out.
    fn parse(s: &str) -> Settings {
        let mut games: Vec<(String, Vec<(String, String)>)> = vec![(String::new(), vec![])]; let mut lost = false;
        for l in s.trim_start_matches('\u{feff}').lines().map(|l| l.trim()) {
            if l.is_empty() || l.starts_with('#') { continue; } let bad = l.chars().any(|c| c.is_control() || c == '\u{fffd}');
            // what follows a game that can't be read must not end up with the one before it
            if l.starts_with('[') { lost = bad || !l.ends_with(']') || l.len() < 3; if !lost { games.push((l[1..l.len() - 1].into(), vec![])); } continue; }
            if bad || lost { continue; } if let Some((k, v)) = l.split_once('=') { let (k, v) = (k.trim().to_lowercase(), v.trim()); if !k.is_empty() && !v.is_empty() { games.last_mut().unwrap().1.push((k, v.into())); } }
        }
        Settings { games }
    }
    fn write(&self) -> String { let mut s = format!("{HEAD}\r\n"); for (g, v) in &self.games { if v.is_empty() { continue; } if !g.is_empty() { s += &format!("\r\n[{g}]\r\n"); } for (k, v) in v { s += &format!("{k} = {v}\r\n"); } } s }
    fn of(&self, game: &Path) -> Option<&Vec<(String, String)>> { self.games.iter().find(|g| !g.0.is_empty() && same(Path::new(&g.0), game)).map(|g| &g.1) }
    pub fn get(&self, game: &Path, k: &str) -> Option<String> { self.of(game)?.iter().rev().find(|x| x.0 == k).map(|x| x.1.clone()) }
    /// A folder; anything that is not a whole path was not written by us.
    pub fn folder(&self, game: &Path, k: &str) -> Option<PathBuf> { self.get(game, k).map(PathBuf::from).filter(|p| p.is_absolute()) }
    /// The game the user pointed at, when the program found another one.
    pub fn game(&self) -> Option<PathBuf> { self.games.first()?.1.iter().rev().find(|x| x.0 == GAME).map(|x| PathBuf::from(&x.1)).filter(|p| p.is_absolute()) }
    fn put(&mut self, at: usize, k: &str, v: Option<&str>) { let l = &mut self.games[at].1; l.retain(|x| x.0 != k); if let Some(v) = v { l.push((k.into(), v.into())); } }
}
/// Change what is remembered for this game. The rest of the file stays as another NPC Studio may have written it meanwhile.
pub fn remember(local: &Path, game: &Path, what: &[(&str, Option<&str>)]) -> std::io::Result<()> {
    let mut s = Settings::read(local); if what.iter().all(|(k, v)| s.get(game, k).as_deref() == *v) { return Ok(()); } if s.games.is_empty() { s.games.push(Default::default()); }
    let at = match s.games.iter().position(|g| !g.0.is_empty() && same(Path::new(&g.0), game)) { Some(i) => i, None => { s.games.push((game.to_string_lossy().into_owned(), vec![])); s.games.len() - 1 } };
    for (k, v) in what { s.put(at, k, *v); } store(local, &s)
}
pub fn remember_game(local: &Path, game: Option<&Path>) -> std::io::Result<()> { let mut s = Settings::read(local); if s.game().as_deref() == game { return Ok(()); } if s.games.is_empty() { s.games.push(Default::default()); } s.put(0, GAME, game.map(|g| g.to_string_lossy()).as_deref()); store(local, &s) }
/// The new file takes the place of the old one only when it is complete.
fn store(local: &Path, s: &Settings) -> std::io::Result<()> {
    let p = file(local); std::fs::create_dir_all(p.parent().unwrap())?; let new = p.with_file_name(format!("settings {}.new", std::process::id()));
    let r = std::fs::File::create(&new).and_then(|mut f| { f.write_all(s.write().as_bytes())?; f.sync_all() }).and_then(|_| std::fs::rename(&new, &p)); if r.is_err() { let _ = std::fs::remove_file(&new); } r
}
#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("nps-settings-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d }
    #[test]
    fn two_games() {
        let d = dir("two"); let (faces, mods) = if cfg!(windows) { ("C:\\x\\my = faces [1]", "C:\\s\\größe 100% Моды") } else { ("/x/my = faces [1]", "/s/größe 100% Моды") }; let (a, b) = (d.join("one/Skyrim"), d.join("two/Skyrim")); for p in [&a, &b] { std::fs::create_dir_all(p).unwrap(); }
        remember(&d, &a, &[(PICKED, Some(faces))]).unwrap(); remember(&d, &b, &[(STAGING, Some(mods)), (OURS, Some("NPC Studio Output"))]).unwrap(); remember_game(&d, Some(&b)).unwrap(); let s = Settings::read(&d);
        assert_eq!(s.folder(&a, PICKED), Some(faces.into())); assert_eq!((s.get(&a, OURS), s.get(&b, PICKED)), (None, None)); assert_eq!(s.folder(&b, STAGING), Some(mods.into())); assert_eq!(s.game(), Some(b.clone()));
        // the same folder in other words
        assert_eq!(s.get(&a.join("../Skyrim"), PICKED), s.get(&a, PICKED)); assert_ne!(short(&a), short(&b)); assert_eq!(short(&a), short(&a.join("../Skyrim")));
        remember(&d, &a.join("../Skyrim"), &[(PICKED, None)]).unwrap(); remember_game(&d, None).unwrap(); let s = Settings::read(&d); assert_eq!((s.get(&a, PICKED), s.game()), (None, None)); assert_eq!(s.get(&b, OURS).as_deref(), Some("NPC Studio Output")); assert_eq!(std::fs::read_dir(d.join("NPC Studio")).unwrap().count(), 1); let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn damaged() {
        let d = dir("bad"); let g = d.join("Skyrim"); std::fs::create_dir_all(&g).unwrap(); remember(&d, &g, &[(PICKED, Some("/a/b")), (OURS, Some("M"))]).unwrap(); remember(&d, &d, &[(PICKED, Some("/other"))]).unwrap(); let p = file(&d); let whole = std::fs::read(&p).unwrap();
        // cut anywhere: what is read is right or missing, never something else's
        for n in 0..whole.len() { std::fs::write(&p, &whole[..n]).unwrap(); let s = Settings::read(&d); assert!(s.get(&g, OURS).is_none_or(|v| v == "M")); assert!(s.get(&g, PICKED).is_none_or(|v| "/a/b".starts_with(&v)), "{n}"); }
        for b in [vec![0u8; 900], b"[".to_vec(), b"[]\nsaves to = /x".to_vec(), vec![0xff; 50]] { std::fs::write(&p, &b).unwrap(); assert_eq!(Settings::read(&d).get(&g, PICKED), None); remember(&d, &g, &[(PICKED, Some("/a/b"))]).unwrap(); assert_eq!(Settings::read(&d).get(&g, PICKED).as_deref(), Some("/a/b")); }
        // the name of a game that can't be read: its lines belong to nobody
        let s = Settings::parse(&format!("[{}]\nsaves to = /mine\n[/bro\u{fffd}ken]\nsaves to = /theirs\n", g.display())); assert_eq!(s.get(&g, PICKED).as_deref(), Some("/mine")); std::fs::remove_file(&p).unwrap(); assert_eq!(Settings::read(&d).get(&g, PICKED), None); let _ = std::fs::remove_dir_all(&d);
    }
}
