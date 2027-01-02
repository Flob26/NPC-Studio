//! The hair everyone wears, for thousands of people at once. It goes by their records, so no face file has to be opened for it.
use crate::{esp::*, face::*, save::Store, scene::{self, Head}, setup::Game};
use std::collections::HashMap;

const HAIR: u32 = 3;
/// A face file that wears other hair than its record says: the parts of both records it can be asked with, and the hair that is seen.
pub struct Seen { pub parts: [Vec<Key>; 2], pub hair: Option<Key> }
/// What the untouched look of a person depends on: a chosen face, and an older one kept after a mod changed.
type Mark = (Option<String>, bool);
#[derive(Default)]
pub struct Hairs { /// every hair there is (true: a loose piece that only belongs to one)
    parts: HashMap<Key, bool>, /// what a race gives everyone who has none of their own: race and woman
    race: HashMap<(Key, bool), Key>, seen: HashMap<Key, Seen>, /// people without any changes
    base: HashMap<Key, (Mark, Option<Key>)> }
fn mark(st: &Store, k: Key) -> Mark { (st.pick(k).map(|p| p.from), st.outdated(k).is_some_and(|s| !s.on_new)) }
impl Hairs {
    /// `people`: who is in the list. Their untouched hair is looked up right away.
    pub fn new(g: &Game, st: &Store, people: &[Key]) -> Hairs {
        use rayon::prelude::*; let db = &g.db;
        let parts: HashMap<Key, bool> = db.all(b"HDPT").into_par_iter().filter_map(|k| head_part(db, k)).filter(|h| h.kind == HAIR).map(|h| (h.key, h.flags & 8 != 0)).collect();
        let race = db.all(b"RACE").into_par_iter().filter_map(|k| race(db, k)).flat_map_iter(|r| { let one = |w: usize| r.sex[w].parts.iter().map(|p| p.1).find(|k| parts.contains_key(k)).map(|h| ((r.key, w == 1), h)); [one(0), one(1)].into_iter().flatten().collect::<Vec<_>>() }).collect();
        let mut h = Hairs { parts, race, ..Default::default() }; h.base = people.par_iter().map(|k| (*k, (mark(st, *k), scene::base_npc(db, st, *k).and_then(|n| h.of(&n))))).collect(); h
    }
    /// The hair a look asks for: its own, or the one the race gives everyone. The real hair rather than a loose hairline.
    pub fn of(&self, n: &Npc) -> Option<Key> { let own = |loose: bool| n.parts.iter().copied().find(|k| self.parts.get(k) == Some(&loose)); own(false).or_else(|| own(true)).or_else(|| self.race.get(&(n.race, n.female)).copied()) }
    fn on(&self, k: Key, n: &Npc) -> Option<Key> { match self.seen.get(&k).filter(|s| s.parts.contains(&n.parts)) { Some(s) => s.hair, None => self.of(n) } }
    /// The hair somebody wears now. `look`: with changes, saved or not.
    pub fn now(&mut self, g: &Game, st: &Store, k: Key, look: Option<&Npc>) -> Option<Key> {
        if let Some(n) = look { return self.on(k, n); } let m = mark(st, k); if let Some(b) = self.base.get(&k).filter(|b| b.0 == m) { return b.1; }
        let h = scene::base_npc(&g.db, st, k).and_then(|n| self.on(k, &n)); self.base.insert(k, (m, h)); h
    }
    /// Every hair that somebody has without any changes.
    pub fn worn(&self) -> impl Iterator<Item = Key> + '_ { self.base.values().filter_map(|b| b.1) }
    /// Faces that turned out to be different from their records.
    pub fn learn(&mut self, v: Vec<(Key, Seen)>) { for (k, s) in v { self.base.remove(&k); self.seen.insert(k, s); } }
}
/// What the loaded face of a person wears, when that is not what their record says.
pub fn other(g: &Game, st: &Store, k: Key, h: &Head) -> Option<(Key, Seen)> {
    let db = &g.db; let base = scene::base_npc(db, st, k)?; let hair = on_head(db, h); let asks = asked(db, &base, &race(db, base.race)?);
    (hair != asks).then(|| (k, Seen { parts: [base.parts, h.npc.parts.clone()], hair }))
}
fn asked(db: &Db, n: &Npc, r: &Race) -> Option<Key> { let own = |loose: bool| n.parts.iter().copied().find(|k| head_part(db, *k).is_some_and(|p| p.kind == HAIR && (p.flags & 8 != 0) == loose)); own(false).or_else(|| own(true)).or_else(|| r.sex[n.female as usize].parts.iter().map(|p| p.1).find(|k| head_part(db, *k).is_some_and(|p| p.kind == HAIR))) }
/// The hair on an untouched head, named the way the panel on the right names it: what is seen goes before what the record says.
pub fn on_head(db: &Db, h: &Head) -> Option<Key> {
    let says = asked(db, &h.npc, &h.race); let v: Vec<Key> = h.pieces.iter().filter(|p| p.slot == HAIR).filter_map(|p| p.part.as_ref()).filter(|q| q.kind == HAIR && q.flags & 8 == 0).map(|q| q.key).collect();
    if says.is_some_and(|s| v.contains(&s)) { says } else { v.first().copied().or(says) }
}
/// How many shapes and triangles the hair on a head is made of, with its hairline and other extra parts. The collision helpers of physics hair are never drawn and don't count.
pub fn size(h: &Head) -> (usize, usize) { h.pieces.iter().filter(|p| p.slot == HAIR && p.shape.mat.is_some()).fold((0, 0), |n, p| (n.0 + 1, n.1 + p.shape.tris.len())) }
#[cfg(test)]
mod tests {
    use super::*;
    fn k(id: u32) -> Key { Key { plugin: 0, id } }
    fn hairs() -> Hairs { Hairs { parts: [(k(1), false), (k(2), false), (k(9), true)].into_iter().collect(), race: [((k(50), true), k(2))].into_iter().collect(), ..Default::default() } }
    fn npc(parts: &[u32], female: bool) -> Npc { Npc { key: k(100), race: k(50), female, parts: parts.iter().map(|i| k(*i)).collect(), ..Default::default() } }
    #[test] fn own_hair_first() { let h = hairs(); assert_eq!(h.of(&npc(&[7, 9, 1], true)), Some(k(1))); assert_eq!(h.of(&npc(&[7, 9], true)), Some(k(9))); assert_eq!(h.of(&npc(&[7], true)), Some(k(2))); assert_eq!(h.of(&npc(&[7], false)), None); }
    #[test] fn face_file_counts_until_it_is_changed() {
        let mut h = hairs(); h.learn(vec![(k(100), Seen { parts: [vec![k(7), k(1)], vec![k(1)]], hair: Some(k(2)) })]);
        for p in [&[7, 1][..], &[1]] { assert_eq!(h.on(k(100), &npc(p, true)), Some(k(2))); } assert_eq!(h.on(k(100), &npc(&[7, 1, 8], true)), Some(k(1))); assert_eq!(h.on(k(101), &npc(&[7, 1], true)), Some(k(1)));
    }
}
