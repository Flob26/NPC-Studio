//! Plugins: loads the record types the app needs and resolves the winning version of each.
use crate::{text, vfs::Vfs, Rd};
use memmap2::Mmap;
use std::{borrow::Cow, sync::Arc, collections::HashMap, fs::File, io::Read};

pub type Tag = [u8; 4];
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Key { pub plugin: u16, pub id: u32 }
pub const NONE: Key = Key { plugin: u16::MAX, id: 0 };
impl Key { pub fn is_some(self) -> bool { self != NONE && self.id != 0 } }

/// Plugins are mapped, except our own: Windows refuses to overwrite a mapped file.
pub enum Bytes { Map(Mmap), Mem(Vec<u8>) }
impl std::ops::Deref for Bytes { type Target = [u8]; fn deref(&self) -> &[u8] { match self { Bytes::Map(m) => m, Bytes::Mem(v) => v } } }
#[derive(Clone)]
pub struct Plugin { pub name: String, map: Arc<Bytes>, pub masters: Vec<u16>, pub missing: Vec<String>, pub localized: bool, pub esm: bool, pub light: bool }
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Loc { pub plugin: u16, off: usize }
#[derive(Clone)]
pub struct Db { pub plugins: Vec<Plugin>, pub recs: HashMap<Key, (Tag, Vec<Loc>)>, strings: HashMap<(u16, u32), String>, pub problems: Vec<String>, /// what mods add through RaceMenu
    pub tattoos: Arc<Vec<crate::face::TintMask>> }

pub const WANT: [&Tag; 15] = [b"FACT", b"NPC_", b"RACE", b"HDPT", b"CLFM", b"TXST", b"FLST", b"ARMO", b"ARMA", b"LVLN", b"VTYP", b"CLAS", b"OTFT", b"LVLI", b"QUST"];

pub fn subs(d: &[u8]) -> Vec<(Tag, &[u8])> {
    let mut r = Rd::new(d); let mut out = vec![]; let mut big = None;
    while let (Some(t), Some(l)) = (r.take(4), r.u16()) {
        let tag: Tag = t.try_into().unwrap();
        if &tag == b"XXXX" { big = r.u32(); continue; }
        let n = big.take().map(|b| b as usize).unwrap_or(l as usize);
        let Some(b) = r.take(n) else { break };
        out.push((tag, b));
    }
    out
}
/// More than any record holds unpacked; damaged ones can claim anything.
const MOST: u64 = 64 << 20;
pub fn u16le(b: &[u8]) -> u16 { b.get(..2).map(|x| u16::from_le_bytes([x[0], x[1]])).unwrap_or(0) }
pub fn u32le(b: &[u8]) -> u32 { b.get(..4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).unwrap_or(0) }

impl Plugin {
    fn header(d: &[u8]) -> Option<(u32, Vec<String>, usize)> {
        if d.len() < 24 || &d[..4] != b"TES4" { return None; }
        let n = u32le(&d[4..]) as usize;
        let m = subs(d.get(24..24 + n)?).into_iter().filter(|s| &s.0 == b"MAST").map(|s| text(s.1)).collect();
        Some((u32le(&d[8..]), m, 24 + n))
    }
}
impl Db {
    pub fn empty() -> Db { Db { plugins: vec![], recs: HashMap::new(), strings: HashMap::new(), problems: vec![], tattoos: Default::default() } }
    /// `order` = active plugins in load order.
    pub fn load(vfs: &Vfs, order: &[String], ours: &str) -> Db {
        let mut db = Db::empty();
        for name in order { let mem = if name.eq_ignore_ascii_case(ours) { vfs.pinned.get(&name.to_ascii_lowercase()).cloned().or_else(|| vfs.loose(name)).and_then(|p| std::fs::read(p).ok()) } else { None }; db.add(vfs, name, mem); }
        db
    }
    pub fn add(&mut self, vfs: &Vfs, name: &str, mem: Option<Vec<u8>>) {
        let map = match mem { Some(v) => Bytes::Mem(v), None => {
            let Some(p) = vfs.pinned.get(&name.to_ascii_lowercase()).cloned().or_else(|| vfs.loose(name)) else { self.problems.push(format!("{name}: file not found")); return };
            let Some(m) = File::open(&p).ok().and_then(|f| unsafe { Mmap::map(&f) }.ok()) else { self.problems.push(format!("{name}: cannot open")); return }; Bytes::Map(m) } };
        let Some((flags, mast, start)) = Plugin::header(&map) else { self.problems.push(format!("{name}: not a plugin")); return };
        let me = self.plugins.len() as u16; let mut missing = vec![];
        let masters = mast.iter().map(|m| self.plugin_index(m).unwrap_or_else(|| { missing.push(m.clone()); u16::MAX })).collect();
        if !missing.is_empty() { self.problems.push(format!("{name}: missing masters {}", missing.join(", "))); }
        let l = name.to_ascii_lowercase();
        self.plugins.push(Plugin { name: name.into(), map: Arc::new(map), masters, missing, localized: flags & 0x80 != 0, esm: flags & 1 != 0 || !l.ends_with(".esp"), light: flags & 0x200 != 0 || l.ends_with(".esl") });
        if !self.scan(me, start) { self.problems.push(format!("{name}: damaged, part of it could not be read")); } if flags & 0x80 != 0 { self.load_strings(vfs, me); }
    }
    /// A copy that no longer contains one plugin's records.
    pub fn without(&self, name: &str) -> Db { let mut d = self.clone(); if let Some(i) = d.plugin_index(name) { for r in d.recs.values_mut() { r.1.retain(|l| l.plugin != i); } } d }
    /// False when the file ends too early or holds something that is not a group of records.
    fn scan(&mut self, pi: u16, start: usize) -> bool {
        let p = self.plugins[pi as usize].clone(); let p = &p; let d: &[u8] = &p.map; let mut o = start;
        while o + 24 <= d.len() {
            if &d[o..o + 4] != b"GRUP" { return false; }
            let n = u32le(&d[o + 4..]) as usize;
            if n < 24 { return false; }
            let label: Tag = d[o + 8..o + 12].try_into().unwrap();
            if WANT.contains(&&label) {
                let (mut q, end) = (o + 24, (o + n).min(d.len()));
                while q + 24 <= end {
                    let sz = u32le(&d[q + 4..]) as usize;
                    let tag: Tag = d[q..q + 4].try_into().unwrap();
                    if &tag == b"GRUP" { q += sz.max(24); continue; }
                    let k = Self::resolve_in(p, pi, u32le(&d[q + 12..]));
                    // the same id for another kind of record is a mistake that would only confuse
                    if k != NONE { let e = self.recs.entry(k).or_insert((tag, vec![])); if e.0 == tag { e.1.push(Loc { plugin: pi, off: q }); } }
                    q += 24 + sz;
                }
            }
            o += n;
        }
        o == d.len()
    }
    /// People a plugin changes who come from a plugin that is not switched on: that plugin, and their id in it.
    pub fn lost(&self, name: &str) -> Vec<(String, u32)> {
        let Some(p) = self.plugin_index(name).map(|i| &self.plugins[i as usize]).filter(|p| !p.missing.is_empty()) else { return vec![] }; let d: &[u8] = &p.map; let Some((_, names, mut o)) = Plugin::header(d) else { return vec![] }; let mut v = vec![];
        while o + 24 <= d.len() && &d[o..o + 4] == b"GRUP" { let n = u32le(&d[o + 4..]) as usize; if n < 24 { break; } let end = (o + n).min(d.len()); let mut q = o + 24;
            if &d[o + 8..o + 12] == b"NPC_" { while q + 24 <= end { let raw = u32le(&d[q + 12..]); if let Some(m) = names.get((raw >> 24) as usize).filter(|_| p.masters[(raw >> 24) as usize] == u16::MAX) { v.push((m.clone(), raw & 0xff_ffff)); } q += 24 + u32le(&d[q + 4..]) as usize; } } o += n; }
        v
    }
    fn resolve_in(p: &Plugin, me: u16, raw: u32) -> Key {
        if raw == 0 { return NONE; }
        let i = (raw >> 24) as usize; let id = raw & 0xff_ffff;
        if i < p.masters.len() { if p.masters[i] == u16::MAX { NONE } else { Key { plugin: p.masters[i], id } } } else { Key { plugin: me, id } }
    }
    pub fn resolve(&self, plugin: u16, raw: u32) -> Key { Self::resolve_in(&self.plugins[plugin as usize], plugin, raw) }
    pub fn data(&self, l: Loc) -> Cow<'_, [u8]> {
        let d: &[u8] = &self.plugins[l.plugin as usize].map;
        let n = u32le(&d[l.off + 4..]) as usize; let b = d.get(l.off + 24..l.off + 24 + n).unwrap_or(&[]);
        if u32le(&d[l.off + 8..]) & 0x4_0000 != 0 && b.len() > 4 {
            // half a record would look like a whole one with things missing, so it is all or nothing
            let n = u32le(b) as usize; let mut v = Vec::with_capacity(n & 0xff_ffff); let ok = flate2::read::ZlibDecoder::new(&b[4..]).take(MOST).read_to_end(&mut v).is_ok(); if !ok { v.clear(); } Cow::Owned(v)
        } else { Cow::Borrowed(b) }
    }
    /// Record flags, and the version bytes that follow the FormID.
    pub fn raw_header(&self, l: Loc) -> (u32, [u8; 8]) { let d = &self.plugins[l.plugin as usize].map; let mut t = [0u8; 8]; t.copy_from_slice(&d[l.off + 16..l.off + 24]); (self.flags(l), t) }
    /// Whose record this is.
    pub fn at(&self, l: Loc) -> Key { let p = &self.plugins[l.plugin as usize]; Self::resolve_in(p, l.plugin, u32le(&p.map[l.off + 12..])) }
    pub fn flags(&self, l: Loc) -> u32 { u32le(&self.plugins[l.plugin as usize].map[l.off + 8..]) }
    pub fn masters(&self, name: &str) -> Vec<String> { self.plugin_index(name).map(|i| self.plugins[i as usize].masters.iter().filter_map(|m| self.plugins.get(*m as usize)).map(|p| p.name.clone()).collect()).unwrap_or_default() }
    pub fn plugin_index(&self, name: &str) -> Option<u16> { self.plugins.iter().position(|p| p.name.eq_ignore_ascii_case(name)).map(|i| i as u16) }
    pub fn winner(&self, k: Key) -> Option<(Tag, Loc)> { let (t, v) = self.recs.get(&k)?; Some((*t, *v.last()?)) }
    pub fn all(&self, t: &Tag) -> Vec<Key> { let mut v: Vec<Key> = self.recs.iter().filter(|(_, r)| &r.0 == t).map(|(k, _)| *k).collect(); v.sort(); v }
    pub fn edid(&self, k: Key) -> String { self.winner(k).map(|(_, l)| self.edid_at(l)).unwrap_or_default() }
    pub fn edid_at(&self, l: Loc) -> String { let d = self.data(l); subs(&d).iter().find(|s| &s.0 == b"EDID").map(|s| text(s.1)).unwrap_or_default() }
    pub fn find(&self, t: &Tag, edid: &str) -> Option<Key> { self.all(t).into_iter().find(|k| self.edid(*k).eq_ignore_ascii_case(edid)) }
    pub fn lstring(&self, plugin: u16, b: &[u8]) -> String { self.said(plugin, b).unwrap_or_default() }
    /// None when the plugin keeps its words in another file, and that file does not have this one.
    fn said(&self, plugin: u16, b: &[u8]) -> Option<String> { if self.plugins[plugin as usize].localized && b.len() == 4 { if u32le(b) == 0 { Some(String::new()) } else { self.strings.get(&(plugin, u32le(b))).cloned() } } else { Some(text(b)) } }
    /// A name in a record. When this plugin's words are missing, for example in the language of the game, an earlier plugin's name for the same thing is used.
    pub fn name(&self, k: Key, l: Loc, t: &Tag, b: &[u8]) -> String {
        if let Some(s) = self.said(l.plugin, b) { return s; } let Some((_, v)) = self.recs.get(&k) else { return String::new() }; let at = v.iter().position(|x| x.plugin == l.plugin && x.off == l.off).unwrap_or(v.len());
        v[..at].iter().rev().find_map(|x| { let d = self.data(*x); subs(&d).iter().find(|s| &s.0 == t).and_then(|s| self.said(x.plugin, s.1)) }).unwrap_or_default()
    }
    pub fn label(&self, k: Key) -> String { format!("{}|{:06X}", self.plugins.get(k.plugin as usize).map(|p| p.name.as_str()).unwrap_or("?"), k.id) }
    fn load_strings(&mut self, vfs: &Vfs, pi: u16) {
        let n = &self.plugins[pi as usize].name; let stem = n[..n.len() - 4].to_lowercase(); let any = || { let s = format!("strings\\{stem}_"); let mut v: Vec<String> = vfs.list("strings").into_iter().chain(vfs.archives.iter().flat_map(|a| a.files.keys().filter(|f| f.starts_with("strings\\")).cloned())).filter(|f| f.starts_with(&s) && f.ends_with(".strings") && !f[s.len()..].contains('_')).collect(); v.sort(); v.into_iter().next() };
        let Some((f, d)) = [vfs.tongue.as_str(), "english", "en"].iter().filter(|l| !l.is_empty()).map(|l| format!("strings\\{stem}_{l}.strings")).chain(std::iter::once(String::new())).find_map(|f| { let f = if f.is_empty() { any()? } else { f }; vfs.read(&f).map(|d| (f, d)) }) else { self.problems.push(format!("{n}: no strings file")); return };
        // the files of the western languages are in Windows-1252 whatever the PC uses; all others are UTF-8
        let old = ["english", "en", "french", "german", "italian", "spanish"].iter().any(|l| f.ends_with(&format!("_{l}.strings"))); let word = |b: &[u8]| { let b = b.split(|c| *c == 0).next().unwrap_or(&[]); if old && std::str::from_utf8(b).is_err() { crate::western(b) } else { text(b) } };
        let mut r = Rd::new(&d);
        (|| { let c = r.u32()? as usize; r.skip(4)?; let base = 8 + c * 8;
            for _ in 0..c { let id = r.u32()?; let o = r.u32()? as usize; if let Some(b) = d.get(base + o..) { self.strings.insert((pi, id), word(b)); } } Some(()) })();
    }
}
#[cfg(test)]
#[test]
fn damaged_plugins() {
    use std::io::Write; let sub = |t: &[u8; 4], b: &[u8]| { let mut v = t.to_vec(); v.extend((b.len() as u16).to_le_bytes()); v.extend(b); v }; let rec = |t: &[u8; 4], id: u32, fl: u32, b: Vec<u8>| { let mut v = t.to_vec(); v.extend((b.len() as u32).to_le_bytes()); v.extend(fl.to_le_bytes()); v.extend(id.to_le_bytes()); v.extend([0; 8]); v.extend(b); v };
    let plugin = |t: &[u8; 4], r: Vec<u8>| { let mut v = b"TES4".to_vec(); v.extend([0; 20]); v.extend(b"GRUP"); v.extend((r.len() as u32 + 24).to_le_bytes()); v.extend(t); v.extend([0; 12]); v.extend(r); v }; let vfs = Vfs::default(); let k = |id| Key { plugin: 0, id };
    let whole = [sub(b"EDID", b"Someone\0"), sub(b"NAM7", &1f32.to_le_bytes())].concat(); let mut z = flate2::write::ZlibEncoder::new((whole.len() as u32).to_le_bytes().to_vec(), flate2::Compression::fast()); z.write_all(&whole).unwrap(); let z = z.finish().unwrap(); let cut = z[..z.len() - 8].to_vec(); let mut sum = z.clone(); *sum.last_mut().unwrap() ^= 1;
    let long = [b"XXXX\x04\0".to_vec(), 70_000u32.to_le_bytes().to_vec(), b"VMAD\0\0".to_vec(), vec![7; 70_000], sub(b"EDID", b"Long\0")].concat();
    let good = plugin(b"NPC_", [rec(b"NPC_", 1, 0x4_0000, z), rec(b"NPC_", 2, 0x4_0000, cut), rec(b"NPC_", 3, 0x4_0000, sum), rec(b"NPC_", 4, 0, long)].concat());
    let mut db = Db::empty(); for (n, b) in [("A.esp", good.clone()), ("Cut.esp", good[..good.len() - 100].to_vec()), ("Empty.esp", vec![]), ("Short.esp", b"TES4\0\0".to_vec()), ("Text.esp", vec![b'x'; 500]), ("Tail.esp", [good, vec![0; 30]].concat())] { db.add(&vfs, n, Some(b)); }
    assert_eq!([1, 2, 3, 4].map(|i| db.edid(k(i))), ["Someone", "", "", "Long"]); assert_eq!(db.plugins.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["A.esp", "Cut.esp", "Tail.esp"]); assert_eq!(db.problems.len(), 5, "{:?}", db.problems);
    // another plugin that uses the id of a person for something else does not take the person away
    let mut other = plugin(b"HDPT", rec(b"HDPT", 1, 0, sub(b"EDID", b"Hair\0"))); let m = sub(b"MAST", b"A.esp\0"); other.splice(24..24, m.clone()); other[4..8].copy_from_slice(&(m.len() as u32).to_le_bytes()); db.add(&vfs, "Other.esp", Some(other)); assert_eq!(db.edid(k(1)), "Someone"); assert!(db.all(b"HDPT").is_empty());
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sub(t: &str, b: &[u8]) -> Vec<u8> { let mut v = t.as_bytes().to_vec(); v.extend((b.len() as u16).to_le_bytes()); v.extend(b); v }
    fn plugin(flags: u32, masters: &[&str], full: &[u8]) -> Vec<u8> {
        let mut h = sub("HEDR", &[0; 12]); for m in masters { h.extend(sub("MAST", &[m.as_bytes(), &[0]].concat())); } let r = [sub("EDID", b"Her\0"), sub("FULL", full)].concat();
        let mut v = b"TES4".to_vec(); v.extend((h.len() as u32).to_le_bytes()); v.extend(flags.to_le_bytes()); v.extend([0; 12]); v.extend(h); v.extend(b"GRUP"); v.extend((r.len() as u32 + 48).to_le_bytes()); v.extend(b"NPC_"); v.extend([0; 12]); v.extend(b"NPC_"); v.extend((r.len() as u32).to_le_bytes()); v.extend([0; 4]); v.extend(0x10u32.to_le_bytes()); v.extend([0; 8]); v.extend(r); v
    }
    fn strings(id: u32, s: &[u8]) -> Vec<u8> { let mut v = 1u32.to_le_bytes().to_vec(); v.extend((s.len() as u32 + 1).to_le_bytes()); v.extend(id.to_le_bytes()); v.extend([0; 4]); v.extend(s); v.push(0); v }
    /// Names in the language of the game, and someone else's name for the person when a plugin has none in any.
    #[test]
    fn languages() {
        let d = std::env::temp_dir().join(format!("nps-words-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(d.join("strings")).unwrap(); let put = |n: &str, b: &[u8]| std::fs::write(d.join(n), b).unwrap();
        put("a.esm", &plugin(0x81, &[], &7u32.to_le_bytes())); put("b.esp", &plugin(0x80, &["a.esm"], &9u32.to_le_bytes())); put("c.esp", &plugin(0, &["a.esm"], b"Bj\xf6rn\0")); put("strings/a_russian.strings", &strings(7, "Лидия".as_bytes())); put("strings/a_english.strings", &strings(7, b"Lydia\x92s"));
        let open = |tongue: &str, order: &[&str]| { let mut v = Vfs::new(vec![d.clone(), d.clone()]); v.tongue = tongue.into(); let db = Db::load(&v, &order.iter().map(|s| s.to_string()).collect::<Vec<_>>(), ""); let k = Key { plugin: 0, id: 0x10 }; let l = db.winner(k).unwrap().1; let n = crate::face::npc_from(&db, k, l).name; let f = crate::espw::fields(&db, l).unwrap().into_iter().find(|f| f.0 == "FULL").unwrap().1; (n, f) };
        assert_eq!(open("russian", &["a.esm"]), ("Лидия".into(), "Лидия\0".as_bytes().to_vec())); assert_eq!(open("english", &["a.esm"]).0, "Lydia’s"); assert_eq!(open("polish", &["a.esm"]).0, "Lydia’s");
        assert_eq!(open("russian", &["a.esm", "b.esp"]).0, "Лидия"); std::fs::remove_file(d.join("strings/a_english.strings")).unwrap(); assert_eq!(open("english", &["a.esm", "b.esp"]).0, "Лидия");
        assert_eq!(open("english", &["a.esm", "c.esp"]), ("Björn".into(), b"Bj\xf6rn\0".to_vec())); let _ = std::fs::remove_dir_all(&d);
    }
}
