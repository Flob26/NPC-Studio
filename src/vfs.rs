//! What the game sees: loose files over archives, last loaded archive first.
//! Inside MO2 there is one root (the virtual Data folder); outside MO2 the profile's mod folders are stacked here.
use crate::{bsa::Bsa, norm};
use std::{collections::HashMap, path::{Path, PathBuf}};

#[derive(Default)]
pub struct Vfs { roots: Vec<PathBuf>, loose: Option<HashMap<String, PathBuf>>, pub archives: Vec<Bsa>, pub problems: Vec<String>, pub pinned: HashMap<String, PathBuf>, /// looked at before anything else, for files that will be others after the next deploy; empty with MO2
    pub over: HashMap<String, Over>, /// a file can be missing where it belongs and have a note there that says where it is
    pub notes: bool, /// the language of the game
    pub tongue: String }

/// Where a file is instead: the first of these that is there. `only`: when none is, there is no loose file, whatever the folders below say.
pub struct Over { pub at: Vec<PathBuf>, pub only: bool }

const FOLDERS: [&str; 5] = ["meshes", "textures", "strings", "skse", "scripts"];

pub(crate) fn walk(dir: &Path, rel: &str, out: &mut HashMap<String, PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        let r = if rel.is_empty() { n } else { format!("{rel}\\{n}") };
        match e.file_type() { Ok(t) if t.is_dir() => walk(&e.path(), &r, out), Ok(_) => { out.insert(r, e.path()); } _ => {} }
    }
}
/// Every loose file of one folder that the game can use.
pub(crate) fn scan(r: &Path) -> HashMap<String, PathBuf> {
    let mut m = HashMap::new();
    if let Ok(rd) = std::fs::read_dir(r) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            let dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if dir && FOLDERS.contains(&n.as_str()) { walk(&e.path(), &n, &mut m) } else if !dir { m.insert(n, e.path()); }
        }
    }
    m
}
/// Would `scan` list this one?
pub(crate) fn seen(f: &str) -> bool { f.split_once('\\').is_none_or(|x| FOLDERS.contains(&x.0)) }
impl Vfs {
    /// `roots` lowest priority first.
    pub fn new(roots: Vec<PathBuf>) -> Vfs {
        let index = roots.len() > 1 || !cfg!(windows);
        let loose = index.then(|| {
            use rayon::prelude::*;
            let maps: Vec<HashMap<String, PathBuf>> = roots.par_iter().map(|r| scan(r)).collect();
            let mut all = HashMap::new();
            for m in maps { all.extend(m); }
            all
        });
        Vfs { roots, loose, ..Default::default() }
    }
    pub fn loose(&self, p: &str) -> Option<PathBuf> {
        let k = norm(p); if let Some(r) = self.laid(&k) { return r; } self.base(&k)
    }
    /// The game's own folder, when nothing is stacked on it.
    pub fn folder(&self) -> Option<PathBuf> { self.roots.first().cloned() }
    /// The file as it lies in the folders, without what is laid over them.
    pub(crate) fn base(&self, k: &str) -> Option<PathBuf> {
        if let Some(m) = &self.loose { return m.get(k).cloned(); }
        self.roots.iter().rev().map(|r| r.join(k)).find(|f| f.is_file())
    }
    /// None: nothing is laid over this file.
    fn laid(&self, k: &str) -> Option<Option<PathBuf>> { let o = self.over.get(k)?; match o.at.iter().find_map(|p| crate::vortex::real(p, self.notes)) { None if !o.only => None, r => Some(r) } }
    fn lay(&self, dir: &str, m: &mut HashMap<String, PathBuf>) { let s = format!("{dir}\\"); for f in self.over.keys().filter(|f| f.starts_with(&s)) { match self.laid(f) { Some(Some(p)) => { m.insert(f.clone(), p); } Some(None) => { m.remove(f); } None => {} } } }
    /// Loose files under a folder, by name.
    pub fn list(&self, dir: &str) -> Vec<String> {
        if !self.over.is_empty() { return self.files(dir).into_iter().map(|f| f.0).collect(); } let k = norm(dir); let mut v: Vec<String> = match &self.loose { Some(m) => { let s = format!("{k}\\"); m.keys().filter(|f| f.starts_with(&s)).cloned().collect() }
            None => { let mut m = HashMap::new(); for r in &self.roots { walk(&r.join(&k), &k, &mut m); } m.into_keys().collect() } }; v.sort(); v
    }
    /// Loose files under a folder with the path they really have, whose capital letters are kept.
    pub fn files(&self, dir: &str) -> Vec<(String, PathBuf)> {
        let k = norm(dir); let mut v: Vec<(String, PathBuf)> = match &self.loose { Some(m) => { let s = format!("{k}\\"); m.iter().filter(|f| f.0.starts_with(&s)).map(|(a, b)| (a.clone(), b.clone())).collect() }
            None => { let mut m = HashMap::new(); for r in &self.roots { walk(&r.join(&k), &k, &mut m); } m.into_iter().collect() } }; if !self.over.is_empty() { let mut m = v.into_iter().collect(); self.lay(&k, &mut m); v = m.into_iter().collect(); } v.sort(); v
    }
    /// Archives must be added in load order.
    pub fn add_archive(&mut self, name: &str) {
        if let Some(p) = self.loose(name) { match Bsa::open(&p) { Ok(b) => self.archives.push(b), Err(e) => self.problems.push(e) } }
    }
    pub fn read(&self, p: &str) -> Option<Vec<u8>> {
        let k = norm(p);
        if let Some(f) = self.loose(&k) { if let Ok(b) = std::fs::read(f) { return Some(b); } }
        self.archives.iter().rev().find_map(|a| a.read(&k))
    }
    /// Where the winning copy comes from, for showing to the user.
    pub fn source(&self, p: &str) -> Option<PathBuf> {
        let k = norm(p);
        self.loose(&k).or_else(|| self.archives.iter().rev().find(|a| a.files.contains_key(&k)).map(|a| a.path.clone()))
    }
}
