//! Clothes that the user picked for someone. They are kept in our plugin as an outfit of that person alone, so an outfit that many people share is never changed.
use crate::{esp::*, face::{Npc, Race}, outfit::{armour, frame, items, title, ENTRIES, SHIELD, TORSO}, text};
use std::collections::HashSet;

/// How the editor names of our outfits start: that tells them from the outfits of other mods.
pub const MARK: &str = "NPCStudio_Outfit_";
/// The things in an outfit of ours, when it is one. `l`: the record of the person that names it.
pub fn read(db: &Db, l: Loc, k: Key) -> Option<Vec<Key>> {
    if k.plugin != l.plugin { return None; } let (t, v) = db.recs.get(&k)?; if t != b"OTFT" { return None; } let l = *v.iter().find(|x| x.plugin == l.plugin)?; let d = db.data(l); let s = subs(&d);
    if !s.iter().any(|x| &x.0 == b"EDID" && text(x.1).starts_with(MARK)) { return None; } Some(s.iter().filter(|x| &x.0 == b"INAM").flat_map(|x| x.1.chunks_exact(4)).map(|c| db.resolve(l.plugin, u32le(c))).collect())
}
/// They take their things from somebody else, so an outfit of their own would do nothing.
pub fn borrows(n: &Npc) -> bool { n.template_flags & 0x100 != 0 && n.template.is_some() }
/// Something that is worn, and the places on the body it takes.
pub type Worn = (Key, u32);
/// `new` over what is worn now. None: the body would be left without clothes.
pub fn put(now: &[Worn], new: Worn) -> Option<Vec<Key>> {
    let out = |w: &&Worn| w.1 & new.1 != 0; if now.iter().filter(out).any(|w| w.1 & TORSO != 0) && new.1 & TORSO == 0 { return None; }
    Some(now.iter().filter(|w| !out(w)).map(|w| w.0).chain([new.0]).collect())
}
/// The places on the body, each with a menu of its own.
pub const PLACES: [&str; 8] = ["Head", "Body", "Hands", "Feet", "Neck", "Ring", "Back", "Other"];
pub const BODY: u8 = 1;
/// Where something belongs, from the slots it takes: a robe with a hood is for the body.
pub fn place(slots: u32) -> u8 { let has = |v: &[u32]| v.iter().any(|b| slots & 1 << (b - 30) != 0); if has(&[32]) { BODY } else if has(&[30, 31, 41, 42, 43, 44]) { 0 } else if has(&[33, 34]) { 2 } else if has(&[37, 38]) { 3 } else if has(&[35]) { 4 } else if has(&[36]) { 5 } else if has(&[40, 46, 47]) { 6 } else { 7 } }
/// An outfit or a single piece that can be picked, and its own record.
pub struct Choice { pub name: String, pub key: Key, pub items: Vec<Worn> }
/// Everything a person of this race and sex can wear.
#[derive(Default)]
pub struct Stock { pub outfits: Vec<Choice>, pub pieces: Vec<Choice> }
impl Stock {
    pub fn new(db: &Db, r: &Race, female: bool) -> Stock {
        use rayon::prelude::*; let races = frame(db, r.key).0; let f = female as usize; let fits = |k: Key| { let (slots, v) = armour(db, k, &races); (slots != 0 && v.iter().any(|a| a.model[f].len() > "meshes\\".len())).then_some((k, slots)) };
        let mut outfits: Vec<Choice> = db.all(b"OTFT").into_par_iter().filter(|k| !db.edid(*k).starts_with(MARK)).filter_map(|k| {
            let (_, l) = db.winner(k)?; let d = db.data(l); let (mut list, mut left) = (vec![], ENTRIES); for i in subs(&d).iter().filter(|x| &x.0 == b"INAM").flat_map(|x| x.1.chunks_exact(4)) { items(db, db.resolve(l.plugin, u32le(i)), &mut vec![], &mut left, &mut list, &mut false); }
            let mut used = 0; let mut v: Vec<Worn> = vec![]; for w in list.into_iter().filter_map(fits) { if w.1 & used == 0 { used |= w.1; v.push(w); } } if !v.iter().any(|w| w.1 & TORSO != 0) { return None; }
            v.sort_by_key(|w| (w.1 & TORSO == 0, w.1 & SHIELD != 0)); let name = v.iter().map(|w| title(db, w.0)).collect::<Vec<_>>().join(", "); Some(Choice { name, key: k, items: v })
        }).collect();
        // many outfits hold the same things: the first one stands for all
        let mut seen = HashSet::new(); outfits.retain(|c| { let mut v: Vec<Key> = c.items.iter().map(|w| w.0).collect(); v.sort(); seen.insert(v) });
        let mut pieces: Vec<Choice> = db.all(b"ARMO").into_par_iter().filter_map(|k| {
            // enchanted copies look like the plain one
            let (_, l) = db.winner(k)?; if db.flags(l) & 4 != 0 { return None; } let d = db.data(l); let s = subs(&d); let t = s.iter().find(|x| &x.0 == b"TNAM").map(|x| db.resolve(l.plugin, u32le(x.1))); if t.is_some_and(|t| t.is_some()) { return None; }
            let name = s.iter().find(|x| &x.0 == b"FULL").map(|x| db.name(k, l, b"FULL", x.1)).filter(|n| !n.trim().is_empty())?; let w = fits(k).filter(|w| w.1 & SHIELD == 0)?; Some(Choice { name, key: k, items: vec![w] })
        }).collect();
        for v in [&mut outfits, &mut pieces] { v.sort_by_cached_key(|c| (c.name.to_lowercase(), c.items[0].0)); } Stock { outfits, pieces }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn places() { for (slots, p) in [(TORSO | 2, "Body"), (2, "Head"), (1 << 3 | 1 << 4, "Hands"), (1 << 7, "Feet"), (1 << 5, "Neck"), (1 << 6, "Ring"), (1 << 16, "Back"), (1 << 30, "Other"), (0, "Other")] { assert_eq!(PLACES[place(slots) as usize], p); } }
    /// Something new takes the place of whatever is there, but nobody is left without clothes.
    #[test] fn putting_on() {
        let k = |id| Key { plugin: 0, id }; let (robe, boots, hood) = ((k(1), TORSO | 2), (k(2), 1 << 7), (k(3), 2)); let now = [robe, boots]; assert_eq!(put(&now, (k(4), 1 << 7)), Some(vec![k(1), k(4)])); assert_eq!(put(&now, hood), None); assert_eq!(put(&now, (k(5), TORSO)), Some(vec![k(2), k(5)])); assert_eq!(put(&now, (k(6), 1 << 3)), Some(vec![k(1), k(2), k(6)]));
        assert_eq!(put(&[], hood), Some(vec![k(3)]));
    }
}
