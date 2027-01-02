//! Which mod each part of a head comes from, only to show it. Vortex has a list of whose file is in the game; with MO2 the folders of the switched-on mods are looked through, first the one that wins.
use crate::{outfit::{By, Source, Thing}, esp::Key, face::Cache, save::{self, Store}, scene::{Head, Kind, Piece}, setup::Game, vortex::{plain_name, Deployed}};
use std::{collections::HashMap, path::PathBuf, sync::{Arc, Mutex}};

const GAME: &str = "Skyrim";
const FACE: u32 = 1;
const HAIR: u32 = 3;
#[derive(Default)]
pub struct Whose { list: Option<Arc<Deployed>>, /// MO2's switched-on mods, highest priority first
    mods: Vec<PathBuf>, /// file -> its mod, once it was looked for
    known: Mutex<HashMap<String, Option<String>>> }
/// One thing on a head whose mod is wanted: 1 the skin of the face, 2 eyes, 3 hair, 4 beard, 5 scars, 6 brows.
#[derive(Clone, PartialEq, Debug)]
pub struct Ask { pub slot: u32, pub part: Key, pub model: String, /// how many points it has on this head
    pub points: usize, pub texture: String }
/// War paint, tattoos and dirt are asked about by their picture; the slot is this and the kind of the layer.
pub const PAINT: u32 = 100;
pub fn paint(kind: u16, file: &str) -> Ask { Ask { slot: PAINT + kind as u32, part: crate::esp::NONE, model: String::new(), points: 0, texture: file.into() } }
/// The mod something comes from, and the one its textures are from when that is another. Of hair that is only in the exported face, just its textures are known.
#[derive(Clone, PartialEq, Debug)]
pub struct Origin { pub slot: u32, pub of: Option<String>, pub textures: Option<String> }

/// What there is to ask about the head on screen. Of several pieces in one place it is the one that `scene::own` names, else the biggest: some hair is marked as an extra part, and some is only in the exported face, without a record.
pub fn asks(h: &Head) -> Vec<Ask> {
    let rank = |p: &Piece, slot: u32| match &p.part { Some(q) if q.kind == slot => (q.flags & 8 != 0) as usize, _ => 2 }; let at = |p: &Piece| p.part.as_ref().and_then(|q| h.npc.parts.iter().position(|k| *k == q.key)).unwrap_or(usize::MAX);
    [FACE, 2, HAIR, 4, 5, 6].into_iter().filter_map(|slot| { let p = if slot == FACE { h.pieces.iter().find(|p| p.kind == Kind::Face) } else { h.pieces.iter().filter(|p| p.slot == slot && (rank(p, slot) < 2 || !p.tex[0].is_empty()) && !p.part.as_ref().is_some_and(|q| q.no_scar())).min_by_key(|p| (rank(p, slot), at(p), std::cmp::Reverse(p.shape.pos.len()))) }?;
        let (part, model) = p.part.as_ref().map(|q| (q.key, q.model.clone())).unwrap_or((crate::esp::NONE, String::new())); Some(Ask { slot, part, model, points: p.shape.pos.len(), texture: p.tex[0].clone() }) }).collect()
}
impl Whose {
    /// `mods`: the folders of MO2's switched-on mods, highest priority first; empty without MO2.
    pub fn new(g: &Game, st: &Store, mods: Vec<PathBuf>) -> Whose { let list = if mods.is_empty() { st.deployed().or_else(|| Deployed::read(&g.vfs.folder()?).map(Arc::new)) } else { None }; Whose { list, mods, ..Default::default() } }
    /// The mod whose copy of this file the game uses. None: there is no such file, or nobody knows who put it there.
    pub fn file(&self, g: &Game, f: &str) -> Option<String> {
        let f = crate::norm(f); if f.is_empty() { return None; } if let Some(m) = self.known.lock().unwrap().get(&f) { return m.clone(); }
        let m = if g.vfs.loose(&f).is_some() { self.loose(&f) } else { (0..g.vfs.archives.len()).rev().find(|i| g.vfs.archives[*i].files.contains_key(&f)).and_then(|i| self.archive(g, &g.vfs.archives[i].path.file_name()?.to_string_lossy())) };
        self.known.lock().unwrap().insert(f, m.clone()); m
    }
    fn loose(&self, f: &str) -> Option<String> { use rayon::prelude::*; if let Some(l) = &self.list { return l.owner(f).map(plain_name); } self.mods.par_iter().find_first(|m| save::find(m, f).is_some())?.file_name().map(|n| n.to_string_lossy().into_owned()) }
    /// An archive is loaded by the plugin with its name. When nobody knows the mod, it is the game's own or that name has to do.
    fn archive(&self, g: &Game, f: &str) -> Option<String> { let n = f.to_ascii_lowercase(); let n = n.strip_suffix(".bsa")?; let n = n.strip_suffix(" - textures").unwrap_or(n); let p = g.db.plugins.iter().find(|p| p.name.rsplit_once('.').is_some_and(|x| x.0.eq_ignore_ascii_case(n))); self.file(g, f).or_else(|| if n.starts_with("skyrim - ") || p.is_some_and(|p| g.official(&p.name)) { Some(GAME.into()) } else { Some(p?.name.rsplit_once('.')?.0.into()) }) }
    /// The mod that adds this part.
    fn adds(&self, g: &Game, k: Key) -> Option<String> { self.plugin(g, k.plugin) }
    fn plugin(&self, g: &Game, i: u16) -> Option<String> { let p = &g.db.plugins.get(i as usize)?.name; if g.official(p) { Some(GAME.into()) } else { self.file(g, p) } }
    /// The mod of the shape of something that is worn, and that of its textures when it is another.
    pub fn thing(&self, g: &Game, t: &Thing) -> (Option<String>, Option<String>) { let of = self.file(g, &t.mesh); let tex = self.file(g, &t.texture).filter(|t| of.as_ref() != Some(t)); (of, tex) }
    /// Who gives someone their outfit, in words.
    pub fn giver(&self, g: &Game, by: &By) -> Option<String> {
        let from = match &by.from { Source::Plugin(p) => self.plugin(g, *p), Source::SkyPatcher(f) => Some(self.file(g, f).map_or("SkyPatcher".into(), |m| if m.to_ascii_lowercase().contains("skypatcher") { m } else { format!("{m} (SkyPatcher)") })) };
        match (from, by.changed.and_then(|p| self.plugin(g, p))) { (Some(a), Some(b)) if a != b => Some(format!("Outfit set by {a}, changed by {b}.")), (Some(a), _) => Some(format!("Outfit set by {a}.")), (None, b) => Some(format!("Outfit changed by {}.", b?)) }
    }
    /// Hair is the only thing whose shape people look for. An exported face has its own copy of that shape: the mod that has the hair now counts only when it is the same one, else the mod that adds it.
    pub fn find(&self, g: &Game, c: &Cache, asks: &[Ask]) -> Vec<Origin> {
        asks.iter().filter_map(|a| { let t = self.file(g, &a.texture); if a.slot != HAIR { return Some(Origin { slot: a.slot, of: Some(t?), textures: None }); }
            let same = c.nif(&g.vfs, &a.model).is_some_and(|n| n.shapes.iter().any(|s| s.pos.len() == a.points)); let of = if same { self.file(g, &a.model) } else { None }.or_else(|| self.adds(g, a.part)); let textures = t.filter(|t| of.as_ref() != Some(t)); (of.is_some() || textures.is_some()).then_some(Origin { slot: a.slot, of, textures }) }).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::vortex::Put;
    use std::path::Path;
    fn put(p: PathBuf, b: &[u8]) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b).unwrap(); }
    /// An archive with one empty file.
    fn bsa(dir: &str, f: &str) -> Vec<u8> { let mut v = b"BSA\0".to_vec(); for n in [105u32, 36, 3, 1, 1, 0, 0, 0] { v.extend(n.to_le_bytes()); } v.extend([0; 8]); v.extend(1u32.to_le_bytes()); v.extend([0; 12]); v.push(dir.len() as u8 + 1); v.extend(dir.as_bytes()); v.push(0); v.extend([0; 16]); v.extend(f.as_bytes()); v.push(0); v }
    /// A game with these plugins, and archives of the game, of Cool.esp and of Loner.esp in its Data folder.
    fn game(d: &Path) { let _ = std::fs::remove_dir_all(d); let mut p = b"TES4".to_vec(); p.extend([0; 20]); for n in ["Skyrim.esm", "Cool.esp", "Loner.esp"] { put(d.join("Data").join(n), &p); } put(d.join("lists/plugins.txt"), b"*Cool.esp\n*Loner.esp\n"); for (n, f) in [("Skyrim - Textures0.bsa", "game.dds"), ("Cool - Textures.bsa", "cool.dds"), ("Loner.bsa", "loner.dds")] { put(d.join("Data").join(n), &bsa("textures", f)); } }
    fn open(d: &Path, roots: Vec<PathBuf>) -> Game { crate::setup::open(d, &d.join("lists"), None, roots, &Store::default()) }
    fn ask(slot: u32, plugin: &str, g: &Game, texture: &str) -> Ask { Ask { slot, part: Key { plugin: g.db.plugin_index(plugin).unwrap(), id: 1 }, model: "meshes\\none.nif".into(), points: 9, texture: texture.into() } }
    fn from(slot: u32, of: &str, t: Option<&str>) -> Origin { Origin { slot, of: Some(of.into()).filter(|o: &String| !o.is_empty()), textures: t.map(|t| t.into()) } }

    #[test] fn with_vortex() {
        let d = std::env::temp_dir().join(format!("nps-whose-v-{}", std::process::id())); game(&d); for f in ["skin.dds", "hand.dds", "cool.dds"] { put(d.join("Data/textures").join(f), b"x"); } let g = open(&d, vec![d.join("Data")]);
        let files = [("textures\\skin.dds", "Soft Skin-123-1-0-1700000000"), ("cool.esp", "Cool Hair"), ("cool - textures.bsa", "Cool Hair"), ("textures\\cool.dds", "Recolor")].map(|(f, m)| (f.to_string(), Put { source: m.into(), time: 0 })).into(); let w = Whose { list: Some(Arc::new(Deployed { files, ..Default::default() })), ..Default::default() };
        for (f, m) in [("Textures/Skin.dds", Some("Soft Skin")), ("textures\\cool.dds", Some("Recolor")), ("textures\\game.dds", Some("Skyrim")), ("textures\\loner.dds", Some("Loner")), ("textures\\hand.dds", None), ("textures\\nothing.dds", None), ("", None)] { for _ in 0..2 { assert_eq!(w.file(&g, f).as_deref(), m, "{f}"); } }
        assert_eq!(w.find(&g, &Cache::default(), &[paint(7, "textures\\skin.dds"), paint(14, "textures\\game.dds"), paint(7, "textures\\nothing.dds")]), [from(PAINT + 7, "Soft Skin", None), from(PAINT + 14, "Skyrim", None)]);
        // an archive counts for the mod that has it, and a loose file wins
        std::fs::remove_file(d.join("Data/textures/cool.dds")).unwrap(); let w = Whose { list: w.list.clone(), ..Default::default() }; assert_eq!(w.file(&open(&d, vec![d.join("Data")]), "textures\\cool.dds").as_deref(), Some("Cool Hair"));
        // things that are worn, and who gives them
        let thing = |m: &str, t: &str| w.thing(&g, &Thing { name: String::new(), mesh: m.into(), texture: t.into() }); let s = |t: &str| Some(t.to_string()); assert_eq!(thing("textures\\cool.dds", "textures\\skin.dds"), (s("Cool Hair"), s("Soft Skin"))); assert_eq!(thing("textures\\skin.dds", "textures\\skin.dds"), (s("Soft Skin"), None)); assert_eq!(thing("textures\\hand.dds", "textures\\game.dds"), (None, s("Skyrim")));
        let by = |from: Source, changed: Option<&str>| w.giver(&g, &By { from, changed: changed.map(|p| g.db.plugin_index(p).unwrap()) }); let p = |n: &str| Source::Plugin(g.db.plugin_index(n).unwrap());
        for (from, changed, t) in [(p("Skyrim.esm"), None, "Outfit set by Skyrim."), (p("Skyrim.esm"), Some("Cool.esp"), "Outfit set by Skyrim, changed by Cool Hair."), (p("Cool.esp"), Some("Cool.esp"), "Outfit set by Cool Hair."), (p("Loner.esp"), Some("Cool.esp"), "Outfit changed by Cool Hair."), (Source::SkyPatcher("textures\\skin.dds".into()), None, "Outfit set by Soft Skin (SkyPatcher)."), (Source::SkyPatcher("none.ini".into()), None, "Outfit set by SkyPatcher.")] { assert_eq!(by(from, changed).as_deref(), Some(t)); } assert_eq!(by(p("Loner.esp"), None), None);
        // hair without a mesh of the same shape is from the mod that adds it
        let c = Cache::default(); let v = [ask(1, "Skyrim.esm", &g, "textures\\skin.dds"), ask(HAIR, "Cool.esp", &g, "textures\\skin.dds"), ask(6, "Cool.esp", &g, "textures\\game.dds"), ask(2, "Skyrim.esm", &g, "textures\\nothing.dds")]; assert_eq!(w.find(&g, &c, &v), [from(1, "Soft Skin", None), from(HAIR, "Cool Hair", Some("Soft Skin")), from(6, "Skyrim", None)]);
        assert_eq!(w.find(&g, &c, &[ask(HAIR, "Skyrim.esm", &g, "textures\\game.dds")]), [from(HAIR, "Skyrim", None)]); assert_eq!(w.find(&g, &c, &[ask(HAIR, "Loner.esp", &g, "textures\\skin.dds")]), [from(HAIR, "", Some("Soft Skin"))]);
        // hair that is only in the exported face: the mod of its textures is all there is to know
        let bare = |t: &str| Ask { slot: HAIR, part: crate::esp::NONE, model: String::new(), points: 9, texture: t.into() }; assert_eq!(w.find(&g, &c, &[bare("textures\\skin.dds"), bare("textures\\hand.dds")]), [from(HAIR, "", Some("Soft Skin"))]);
        // a mod can bring its own copy of an archive of the game
        let files = [("skyrim - textures0.bsa".to_string(), Put { source: "Small Textures".into(), time: 0 })].into(); let w = Whose { list: Some(Arc::new(Deployed { files, ..Default::default() })), ..Default::default() }; assert_eq!(w.file(&g, "textures\\game.dds").as_deref(), Some("Small Textures")); drop(g); let _ = std::fs::remove_dir_all(&d);
    }
    /// The piece that is asked about is the one the window names.
    #[test] fn pieces() {
        let k = |id| Key { plugin: 0, id }; let p = |slot: u32, part: Option<(u32, u32, u8, &str)>, points: usize, t: &str| { let mut shape = crate::nif::Shape::bare(); shape.pos = vec![[0.0; 3]; points]; let part = part.map(|(id, kind, flags, e)| crate::face::HeadPart { key: k(id), kind, flags, edid: e.into(), ..Default::default() }); Piece { shape, part, kind: if slot == FACE { Kind::Face } else { Kind::Plain }, tex: [t.into(), String::new(), String::new(), String::new(), String::new()], tint: [1.0; 3], new: false, slot, over: vec![] } };
        let seen = |parts: &[u32], pieces: Vec<Piece>| { let npc = crate::face::Npc { parts: parts.iter().map(|i| k(*i)).collect(), ..Default::default() }; let h = Head { npc, race: Default::default(), race_morph: String::new(), exported: true, pieces, skin: None, notes: vec![], morphable: false, weighable: false, match_rms: None, mesh: None, paint: None, skin_ok: true, fix: None, slots: vec![], keep: vec![] }; asks(&h).into_iter().map(|a| (a.slot, a.texture)).collect::<Vec<_>>() }; let is = |v: &[(u32, &str)]| v.iter().map(|x| (x.0, x.1.to_string())).collect::<Vec<_>>();
        // the hair itself before its hairline; without one, the extra part that is listed first
        assert_eq!(seen(&[], vec![p(FACE, None, 5, "skin"), p(HAIR, Some((1, 3, 8, "Line")), 9, "line"), p(HAIR, Some((2, 3, 0, "Hair")), 4, "hair"), p(0, None, 9, "lash")]), is(&[(FACE, "skin"), (HAIR, "hair")]));
        assert_eq!(seen(&[2], vec![p(HAIR, Some((1, 3, 8, "Line")), 9, "line"), p(HAIR, Some((2, 3, 8, "Hair")), 4, "hair")]), is(&[(HAIR, "hair")]));
        // only loose parts: the one that is listed first, however small it is
        assert_eq!(seen(&[2, 1], vec![p(HAIR, Some((1, 0, 8, "Line")), 9, "line"), p(HAIR, Some((2, 0, 8, "Horns")), 4, "horns"), p(HAIR, None, 20, "loose")]), is(&[(HAIR, "horns")]));
        // without a record the biggest one with a texture; no scar is nothing to ask about
        assert_eq!(seen(&[], vec![p(HAIR, None, 1, "line"), p(HAIR, None, 4, "hair"), p(HAIR, None, 9, ""), p(4, None, 2, "beard"), p(5, Some((3, 5, 0, "MarksNoScar")), 3, "none")]), is(&[(HAIR, "hair"), (4, "beard")]));
    }
    #[test] fn with_mo2() {
        let d = std::env::temp_dir().join(format!("nps-whose-m-{}", std::process::id())); game(&d); let (mods, over) = (d.join("mods"), d.join("overwrite")); put(d.join("lists/modlist.txt"), b"# made by MO2\r\n+High\r\n-Off\r\n-Hair_separator\r\n+Low\r\n*DLC: Dawnguard\r\n");
        for (m, f) in [("High", "both.dds"), ("Low", "both.dds"), ("Low", "low.dds"), ("Off", "both.dds"), ("Off", "off.dds")] { put(mods.join(m).join("textures").join(f), b"x"); } put(over.join("textures/made.dds"), b"x"); let _ = std::fs::rename(d.join("Data/Skyrim - Textures0.bsa"), mods.join("High/Skyrim - Textures0.bsa")); put(d.join("Data/textures/hand.dds"), b"x"); let _ = std::fs::rename(d.join("Data/Cool - Textures.bsa"), mods.join("Low/Cool - Textures.bsa"));
        let on = crate::setup::mods_on(&d.join("lists"), &mods, &over); assert_eq!(on, [over.clone(), mods.join("High"), mods.join("Low")]); let g = open(&d, std::iter::once(d.join("Data")).chain(on.iter().rev().cloned()).collect()); let w = Whose { mods: on, ..Default::default() };
        for (f, m) in [("both", Some("High")), ("low", Some("Low")), ("made", Some("overwrite")), ("cool", Some("Low")), ("game", Some("High")), ("loner", Some("Loner")), ("hand", None), ("off", None)] { assert_eq!(w.file(&g, &format!("textures\\{f}.dds")).as_deref(), m, "{f}"); } drop(g); let _ = std::fs::remove_dir_all(&d);
    }
}
