//! One person's look on another: the finished face of someone else, as it is now, under the files of the person who gets it. A copy of that moment; later changes to the first person do not follow.
use crate::{bc7, chosen::Pick, esp::*, face::*, preset::{head_size, Blob, Made, Worn}, save::{tidy, Store}, scene::{self, base_loc_plain, base_npc, missing}, setup::Game};
use std::collections::{HashMap, HashSet};

/// What a copied face is remembered under: the name of the person it is from, and this.
pub const EXT: &str = ".copied";
/// The name of the person a face was copied from, when it is a copy.
pub fn name_of(from: &str) -> Option<&str> { from.len().checked_sub(EXT.len()).filter(|i| from.is_char_boundary(*i) && from[*i..].eq_ignore_ascii_case(EXT)).map(|i| &from[..i]) }
/// The name of a face that was made here, from a preset, a person or a finer head, rather than shipped by a mod.
pub fn made(from: &str) -> Option<&str> { let p = crate::high::plain(from); name_of(p).or_else(|| crate::preset::name_of(p)).or(crate::high::name_of(from)) }

fn grown(r: &Race) -> bool { r.flags & 2 != 0 && r.flags & 4 == 0 }
/// Everyone of `folk` whose face this person can wear: the same sex, a head of the same kind, and no children.
pub fn donors(g: &Game, c: &Cache, st: &Store, to: Key, folk: &[Key]) -> HashSet<Key> {
    use rayon::prelude::*; let db = &g.db; let Some(me) = base_npc(db, st, to) else { return HashSet::new() }; let size = |r: Key| race(db, r).filter(grown).and_then(|_| head_size(g, c, r, me.female)); let Some(mine) = size(me.race) else { return HashSet::new() };
    let all: Vec<(Key, Key)> = folk.par_iter().filter(|k| **k != to).filter_map(|k| base_npc(db, st, *k).filter(|n| n.female == me.female).map(|n| (*k, n.race))).collect(); let races: HashSet<Key> = all.iter().map(|x| x.1).collect(); let fit: HashMap<Key, bool> = races.into_iter().map(|r| (r, size(r) == Some(mine))).collect();
    all.into_iter().filter(|x| fit[&x.1]).map(|x| x.0).collect()
}
/// Make the face of `of` for `to`. `look`: how they look now, when they were edited here.
pub fn wear(g: &Game, c: &Cache, st: &Store, to: Key, of: Key, look: Option<Npc>) -> Result<Worn, String> {
    let db = &g.db; let loc = base_loc_plain(db, st, to).ok_or("This person could not be opened.")?; let now = npc_from(db, to, loc); if !donors(g, c, st, to, &[of]).contains(&of) { return Err("This face doesn't fit. It is for the other sex, or for a race with another head.".into()); }
    let o = scene::load(g, c, st, of, true).ok_or("The files of this face are missing or damaged.")?; let mut n = look.unwrap_or_else(|| o.npc.clone()); tidy(&mut n); let h = scene::dress(g, c, &o, &n, None);
    let lost = missing(g, &o, &h); if !lost.is_empty() { return Err(format!("The files for {} are missing from your load order.", lost.join(", "))); }
    let (skin, from) = (n.skin, n.race); let mut h = h; scene::settle(g, c, &now, &mut h);
    finish(g, c, st, &o, h, &n, to, of).map(|mut w| { /* the body goes with the face, as far as there is one like it for their race */ match crate::body::matching(db, skin, from, now.race, now.skin, now.female) { Ok(k) => w.look.skin = k, Err(()) => { w.look.skin = NONE; w.left.push("The body skin of this look is made for another race only, so the neck can have another color than the body.".into()); } } w })
}
/// The files and the look of `h` for `to`. `o`: the untouched face of `of` that it was made from.
pub(crate) fn finish(g: &Game, c: &Cache, st: &Store, o: &scene::Head, mut h: scene::Head, look: &Npc, to: Key, of: Key) -> Result<Worn, String> {
    // the mesh gets the name of the new owner, and points to their skin rather than to that of the first person
    let db = &g.db; let loc = base_loc_plain(db, st, to).ok_or("This person could not be opened.")?; let mut n = h.npc.clone(); n.wear = None; /* only the face is copied */ let ((mp, tp), theirs) = (facegen_paths(db, to), facegen_paths(db, of).1); h.npc.key = to; let mesh = crate::save::mesh(g, o, &h, Some(&tp))?;
    let same = o.exported && o.paint.is_some() && { let mut m = o.npc.clone(); m.tints = look.tints.clone(); crate::save::same_look(&m, &o.npc) };
    let file = || match st.pick(of) { Some(p) => st.chosen_file(g, &p, &theirs), None => st.original(g, of, &theirs).or_else(|| g.vfs.read(&theirs)) };
    let skin = same.then(file).flatten().unwrap_or_else(|| { let s = tint_size(g, c, look, &o.race).max(o.paint.as_ref().map_or(0, |p| p.w.max(p.h).min(2048))).next_power_of_two(); bc7::dds(s, &rgba(&scene::paint(g, c, o, look, s))) });
    n.key = to; let mut once = HashSet::new(); n.parts.retain(|k| once.insert(*k)); /* the body of someone whose skin was recolored and not saved yet has the new color too */ if n.qnam.is_none() || skin_color(look, &o.race) != skin_color(&o.npc, &o.race) { n.qnam = skin_color(look, &o.race).or(n.qnam); } Ok(Worn { look: n, loc, made: Made { file: mp, mesh: Blob::Here(mesh), skin: Blob::Here(skin) }, left: vec![] })
}
impl Pick { /// The face copied from the person of this name.
    pub fn copied(name: &str, w: Worn) -> Pick { let name: String = name.chars().map(|c| if c == '|' || c.is_control() { ' ' } else { c }).collect(); Pick::made(format!("{}{EXT}", name.trim()), w) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn names() { assert_eq!(name_of("Lydia.copied"), Some("Lydia")); assert_eq!((name_of("Lydia"), name_of("Vale.jslot"), name_of("é"), name_of("")), (None, None, None, None)); assert_eq!((made("Vale.jslot"), made("Lydia.copied"), made("Bijin NPCs SE")), (Some("Vale"), Some("Lydia"), None)); }
}
