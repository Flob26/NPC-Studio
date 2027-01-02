//! Writes the plugin: one ESL-flagged override per edited NPC. Only the look changes; every other field is carried over from the winning record.
use crate::{esp::*, face::Npc, text};
use std::collections::BTreeSet;

/// Where the FormIDs are inside each NPC_ field. A field that is not listed anywhere stops the save instead of guessing.
fn ids(t: &Tag, b: &[u8]) -> Result<Vec<usize>, String> {
    let every = |step: usize, at: usize| Ok((0..b.len() / step).map(|i| i * step + at).collect());
    match t {
        b"VMAD" => script_ids(b),
        b"SNAM" | b"INAM" | b"VTCK" | b"TPLT" | b"RNAM" | b"SPLO" | b"WNAM" | b"ANAM" | b"ATKR" | b"SPOR" | b"OCOR" | b"GWOR" | b"ECOR" | b"PRKR" | b"CNTO" | b"PKID" | b"CNAM" | b"PNAM" | b"HCLF" | b"ZNAM" | b"GNAM" | b"CSDI" | b"CSCR" | b"DOFT" | b"SOFT" | b"DPLT" | b"CRIF" | b"FTST" => Ok(if b.len() >= 4 { vec![0] } else { vec![] }),
        b"KWDA" => every(4, 0),
        b"COED" => Ok(vec![0]), // owner; the second value is a rank or a global, handled by the caller
        b"ATKD" => Ok(if b.len() >= 32 { vec![8, 28] } else { vec![] }), // the spell, and the kind of attack
        b"DSTD" => Ok(if b.len() >= 16 { vec![8, 12] } else { vec![] }),
        b"MODS" | b"DMDS" => { let n = u32le(b) as usize; let mut o = 4; let mut v = vec![]; for _ in 0..n { let l = u32le(b.get(o..).unwrap_or(&[])) as usize; o += 4 + l; v.push(o); o += 8; } if o == b.len() { Ok(v) } else { Err("unusual texture list".into()) } }
        b"EDID" | b"OBND" | b"ACBS" | b"SPCT" | b"DEST" | b"DSTF" | b"DMDL" | b"DMDT" | b"ATKE" | b"PRKZ" | b"COCT" | b"AIDT" | b"KSIZ" | b"FULL" | b"SHRT" | b"DATA" | b"DNAM" | b"NAM5" | b"NAM6" | b"NAM7" | b"NAM8" | b"CSDT" | b"CSDC" | b"QNAM" | b"NAM9" | b"NAMA" | b"TINI" | b"TINC" | b"TINV" | b"TIAS" => Ok(vec![]),
        _ => Err(format!("unknown field {}", text(t))),
    }
}
fn script_ids(b: &[u8]) -> Result<Vec<usize>, String> {
    let mut r = crate::Rd::new(b); let mut v = vec![];
    (|| { let ver = r.u16()?; let fmt = r.u16()?; let n = r.u16()?;
        let st = |r: &mut crate::Rd| -> Option<()> { let l = r.u16()? as usize; r.skip(l) };
        for _ in 0..n { st(&mut r)?; if ver >= 4 { r.skip(1)?; } let np = r.u16()?;
            for _ in 0..np { st(&mut r)?; let t = r.u8()?; if ver >= 4 { r.skip(1)?; }
                let mut one = |r: &mut crate::Rd, t: u8| -> Option<()> { match t { 1 => { if fmt == 2 { r.skip(4)?; v.push(r.p); r.skip(4) } else { v.push(r.p); r.skip(8) } } 2 => st(r), 3 | 4 => r.skip(4), 5 => r.skip(1), _ => None } };
                match t { 0 => {} 1..=5 => one(&mut r, t)?, 11..=15 => { let c = r.u32()?; for _ in 0..c { one(&mut r, t - 10)?; } } _ => return None } } }
        (r.p == b.len()).then_some(()) })().ok_or("scripts in an unusual format")?;
    Ok(v)
}
/// A record on its way into the new plugin: FormIDs are kept as keys until the master list is known.
#[derive(Clone, PartialEq, Debug)]
pub struct Rec { pub key: Key, flags: u32, tail: [u8; 8], subs: Vec<(Tag, Vec<u8>, Vec<(usize, Key)>)>, /// an outfit of their own in our plugin: its number, and what is in it
    wear: Option<(u32, Vec<Key>)> }
/// Mods that our plugin needs but that are not switched on: their names, and the plugin they came after in our list. Keys count them from `LOST` up.
#[derive(Clone, Default, Debug)]
pub struct Lost(Vec<(String, Option<u16>)>);
const LOST: u16 = 0xF000;
/// What our own plugin adds, before its place in the load order is known.
const OURS: u16 = LOST - 1;
/// Our plugin is a light one, and those have only these numbers for what they add.
const NUMBERS: std::ops::Range<u32> = 0x800..0x1000;
/// Different mods one plugin can use: the first byte of an id counts them, and the last values of it are taken.
pub const MOST: usize = 253;
impl Lost { pub fn name(&self, k: Key) -> Option<&str> { (k != NONE && k.plugin >= LOST).then(|| self.0.get((k.plugin - LOST) as usize).map(|x| x.0.as_str())).flatten() }
    fn key(&mut self, name: &str, after: Option<u16>) -> u16 { let i = self.0.iter().position(|x| x.0.eq_ignore_ascii_case(name)).unwrap_or_else(|| { self.0.push((name.into(), after)); self.0.len() - 1 }); LOST + i as u16 } }
/// The people in a plugin of ours, straight from the file: also those whose mods are not switched on.
pub struct Old { pub masters: Vec<String>, people: Vec<(u32, u32, [u8; 8], Vec<u8>)>, /// the outfits it adds, and the raw ids of what is in them
    outfits: std::collections::HashMap<u32, Vec<u32>> }
impl Old { pub fn is_empty(&self) -> bool { self.people.is_empty() } }
/// The fields of a record, or None when they do not fill it exactly.
fn split(d: &[u8]) -> Option<Vec<(Tag, &[u8])>> {
    let mut r = crate::Rd::new(d); let mut v = vec![]; let mut big = None;
    while r.p < d.len() { let t: Tag = r.take(4)?.try_into().ok()?; let l = r.u16()?; if &t == b"XXXX" { if l != 4 { return None; } big = Some(r.u32()? as usize); continue; } v.push((t, r.take(big.take().unwrap_or(l as usize))?)); } big.is_none().then_some(v)
}
/// Takes our plugin apart. None when anything in it is damaged or cut off.
pub fn read(d: &[u8]) -> Option<Old> {
    let mut r = crate::Rd::new(d); if r.take(4)? != b"TES4" { return None; } let n = r.u32()? as usize; r.skip(16)?; let head = split(r.take(n)?)?; if head.first()?.0 != *b"HEDR" { return None; }
    let masters = head.iter().filter(|s| &s.0 == b"MAST").map(|s| text(s.1)).collect(); let (mut people, mut outfits) = (vec![], std::collections::HashMap::new());
    while r.p < d.len() { if r.take(4)? != b"GRUP" { return None; } let n = (r.u32()? as usize).checked_sub(24)?; let kind = r.take(4)?; r.skip(12)?; let mut g = crate::Rd::new(r.take(n)?); if kind != b"NPC_" && kind != b"OTFT" { continue; }
        while g.p < n { if g.take(4)? != kind { return None; } let (l, flags, id) = (g.u32()? as usize, g.u32()?, g.u32()?); let tail = g.take(8)?.try_into().ok()?; let b = g.take(l)?;
            let b = if flags & 0x4_0000 != 0 { use std::io::Read; let mut v = vec![]; flate2::read::ZlibDecoder::new(b.get(4..)?).read_to_end(&mut v).ok()?; v } else { b.to_vec() }; let s = split(&b)?; if kind == b"OTFT" { outfits.insert(id & 0xff_ffff, s.iter().filter(|x| &x.0 == b"INAM").flat_map(|x| x.1.chunks_exact(4)).map(u32le).collect()); continue; } people.push((flags & !0x4_0000, id, tail, b)); } }
    Some(Old { masters, people, outfits })
}
impl Old {
    /// The plugin that has them, and their number there.
    pub fn who(&self) -> Vec<(String, u32)> { self.people.iter().filter_map(|p| Some((self.masters.get((p.1 >> 24) as usize)?.clone(), p.1 & 0xff_ffff))).collect() }
    /// Everyone's record as it is, for the load order that is there now.
    pub fn recs(&self, db: &Db, lost: &mut Lost) -> Vec<Rec> {
        let mut m = vec![]; let mut last = None; for n in &self.masters { m.push(match db.plugin_index(n) { Some(i) => { last = Some(i); i } None => lost.key(n, last) }); }
        let key = |raw: u32| m.get((raw >> 24) as usize).copied().or(self.outfits.contains_key(&(raw & 0xff_ffff)).then_some(OURS)).map(|plugin| Key { plugin, id: raw & 0xff_ffff }).unwrap_or(NONE);
        self.people.iter().filter_map(|(flags, id, tail, d)| { let mut r = Rec { wear: None, key: Some(key(*id)).filter(|k| *k != NONE && k.plugin != OURS)?, flags: *flags, tail: *tail, subs: taken(d, &key, &|k, v| is_person(db, k) || (k.plugin >= LOST && v > 0xffff), &|_, b| b.to_vec()).ok()? }; r.wear = r.outfit().and_then(|i| Some((i, self.outfits.get(&i)?.iter().map(|k| key(*k)).filter(|k| *k != NONE).collect()))); Some(r) }).collect()
    }
}
/// The fields of a record with the ids in them as keys.
fn taken(d: &[u8], key: &dyn Fn(u32) -> Key, person: &dyn Fn(Key, u32) -> bool, words: &dyn Fn(&Tag, &[u8]) -> Vec<u8>) -> Result<Vec<(Tag, Vec<u8>, Vec<(usize, Key)>)>, String> {
    let mut out = vec![];
    for (t, b) in split(d).ok_or("the record is damaged")? {
        let mut at = ids(&t, b)?; if &t == b"COED" && b.len() >= 8 { if person(key(u32le(b)), u32le(&b[4..])) { at.push(4); } } // a person's things can depend on a global, a faction's on a rank
        let mut k = vec![]; for o in at { let raw = u32le(b.get(o..).unwrap_or(&[])); if raw == 0 || raw == u32::MAX { continue; } let key = key(raw); if key == NONE { return Err(format!("{} points at a missing master", text(&t))); } k.push((o, key)); }
        let mut b = words(&t, b); for (o, _) in &k { b[*o..*o + 4].fill(0); } out.push((t, b, k)); }
    Ok(out)
}

fn is_person(db: &Db, owner: Key) -> bool { db.winner(owner).is_some_and(|w| &w.0 == b"NPC_") }
pub fn carry(db: &Db, key: Key, l: Loc) -> Result<Rec, String> {
    let d = db.data(l); let p = l.plugin; let raw = db.raw_header(l);
    let words = |t: &Tag, b: &[u8]| if (t == b"FULL" || t == b"SHRT") && db.plugins[p as usize].localized { let mut b = db.name(db.at(l), l, t, b).into_bytes(); b.push(0); b } else { b.to_vec() };
    Ok(Rec { wear: None, key, flags: raw.0 & !0x4_0000, tail: raw.1, subs: taken(&d, &|raw| db.resolve(p, raw), &|k, _| is_person(db, k), &words)? })
}
impl Rec {
    #[cfg(test)] pub fn bare(key: Key) -> Rec { Rec { key, flags: 0, tail: [0; 8], subs: vec![], wear: None } }
    /// The number of the outfit that we made for them.
    pub fn outfit(&self) -> Option<u32> { self.subs.iter().find(|s| &s.0 == b"DOFT").and_then(|s| s.2.first()).filter(|k| k.1.plugin == OURS).map(|k| k.1.id) }
    /// Every mod this record needs.
    pub fn needs(&self) -> BTreeSet<u16> { self.subs.iter().flat_map(|s| s.2.iter().map(|k| k.1.plugin)).chain(self.wear.iter().flat_map(|w| w.1.iter().map(|k| k.plugin))).chain([self.key.plugin]).filter(|p| *p != OURS).collect() }
    /// Clothes, hair, other parts or a hair color of a switched-off mod: these are ours, and only this record still knows them.
    pub fn off_look(&self) -> bool { self.subs.iter().any(|s| [b"PNAM", b"HCLF"].contains(&&s.0) && s.2.iter().any(|k| k.1.plugin >= LOST)) || self.wear.iter().flat_map(|w| &w.1).any(|k| k.plugin >= LOST) }
    /// The switched-off mods it needs.
    pub fn off<'a>(&self, lost: &'a Lost) -> Vec<&'a str> { self.needs().into_iter().filter_map(|p| lost.name(Key { plugin: p, id: 1 })).collect() }
    /// Replace only the look fields that differ from `base`; the others keep their original bytes.
    pub fn restyle(&mut self, n: &Npc, base: &Npc) {
        let g = |v: Option<&f32>| v.copied().filter(|v| v.is_finite() && v.abs() < 1e6).unwrap_or(0.0); let fl = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let pre = |n: &Npc, i: usize| n.presets.map(|p| p[i]).filter(|v| *v != u32::MAX).unwrap_or(0);
        if n.parts != base.parts { let at = self.take(&[b"PNAM"]); let v = n.parts.iter().map(|k| (*b"PNAM", vec![0; 4], vec![(0, *k)])).collect::<Vec<_>>(); let at = at.unwrap_or_else(|| self.after(&[b"DNAM", b"DATA", b"SHRT", b"FULL", b"CNAM"])); self.subs.splice(at..at, v); }
        if n.hair_color != base.hair_color { self.take(&[b"HCLF"]); if n.hair_color.is_some() { let at = self.after(&[b"PNAM", b"DNAM", b"DATA", b"SHRT", b"FULL", b"CNAM"]); self.subs.insert(at, (*b"HCLF", vec![0; 4], vec![(0, n.hair_color)])); } }
        if (n.weight - base.weight).abs() > 1e-4 { if let Some(s) = self.subs.iter_mut().find(|s| &s.0 == b"NAM7") { s.1 = n.weight.to_le_bytes().to_vec(); } }
        // an outfit of their own; it gets its number when everyone is known
        if n.wear != base.wear { if let Some(w) = &n.wear { let at = self.take(&[b"DOFT"]).unwrap_or_else(|| self.subs.iter().position(|s| [b"SOFT", b"DPLT", b"CRIF", b"FTST", b"QNAM", b"NAM9", b"NAMA", b"TINI", b"TINC", b"TINV", b"TIAS"].contains(&&s.0)).unwrap_or(self.subs.len())); self.subs.insert(at, (*b"DOFT", vec![0; 4], vec![(0, Key { plugin: OURS, id: 0 })])); self.wear = Some((0, w.clone())); } }
        // the skin of the body
        if n.skin != base.skin { self.take(&[b"WNAM"]); if n.skin.is_some() { let at = self.subs.iter().position(|s| [b"ANAM", b"ATKR", b"ATKD", b"SPOR", b"OCOR", b"GWOR", b"ECOR", b"PRKZ", b"COCT", b"AIDT"].contains(&&s.0)).unwrap_or_else(|| self.after(&[b"RNAM", b"ACBS"])); self.subs.insert(at, (*b"WNAM", vec![0; 4], vec![(0, n.skin)])); } }
        // the rest sits at the end of the record, always in this order
        let keep = |s: &mut Self, t: &[&Tag]| -> Vec<(Tag, Vec<u8>, Vec<(usize, Key)>)> { let v = s.subs.iter().filter(|x| t.contains(&&x.0)).cloned().collect(); s.take(t); v };
        let (mut ft, mut q, mut nine, mut pr, mut ti) = (keep(self, &[b"FTST"]), keep(self, &[b"QNAM"]), keep(self, &[b"NAM9"]), keep(self, &[b"NAMA"]), keep(self, &[b"TINI", b"TINC", b"TINV", b"TIAS"]));
        if n.face_tex != base.face_tex { ft = if n.face_tex.is_some() { vec![(*b"FTST", vec![0; 4], vec![(0, n.face_tex)])] } else { vec![] }; }
        if n.qnam != base.qnam { q = n.qnam.iter().map(|c| (*b"QNAM", fl(c), vec![])).collect(); }
        if (0..18).any(|i| (g(n.sliders.get(i)) - g(base.sliders.get(i))).abs() > 1e-4) { let mut s: Vec<f32> = (0..19).map(|i| g(n.sliders.get(i))).collect(); s[18] = f32::MAX; nine = vec![(*b"NAM9", fl(&s), vec![])]; }
        if [0, 2, 3].iter().any(|i| pre(n, *i) != pre(base, *i)) || (pr.is_empty() && !nine.is_empty()) { let p = [pre(n, 0), u32::MAX, pre(n, 2), pre(n, 3)]; pr = vec![(*b"NAMA", p.iter().flat_map(|v| v.to_le_bytes()).collect(), vec![])]; }
        if nine.is_empty() && !pr.is_empty() { let mut s = [0.0f32; 19]; s[18] = f32::MAX; nine = vec![(*b"NAM9", fl(&s), vec![])]; }
        // tattoos from RaceMenu are only in the picture: a plugin can't name them
        let tints: Vec<_> = n.tints.iter().filter(|t| !crate::tattoos::added(t.index)).cloned().collect(); if tints != base.tints { ti = tints.iter().flat_map(|t| [(*b"TINI", t.index.to_le_bytes().to_vec(), vec![]), (*b"TINC", t.color.to_vec(), vec![]), (*b"TINV", ((t.value * 100.0).round() as u32).to_le_bytes().to_vec(), vec![]), (*b"TIAS", t.preset.to_le_bytes().to_vec(), vec![])]).collect(); }
        for v in [ft, q, nine, pr, ti] { self.subs.extend(v); }
    }
    fn set_number(&mut self, n: u32) { if let Some(w) = &mut self.wear { w.0 = n; } for k in self.subs.iter_mut().filter(|s| &s.0 == b"DOFT").flat_map(|s| &mut s.2).filter(|k| k.1.plugin == OURS) { k.1.id = n; } }
    fn take(&mut self, t: &[&Tag]) -> Option<usize> { let at = self.subs.iter().position(|s| t.contains(&&s.0)); self.subs.retain(|s| !t.contains(&&s.0)); at }
    /// Position right after the last field of the first kind that is present.
    fn after(&self, t: &[&Tag]) -> usize { t.iter().find_map(|t| self.subs.iter().rposition(|s| &s.0 == *t)).map(|i| i + 1).unwrap_or(self.subs.len()) }
}
/// Give every outfit of ours its number: the one it `had` in the saved plugin, or a free one.
pub fn number(recs: &mut [Rec], had: &std::collections::HashMap<Key, u32>) -> Result<(), String> {
    let mut used: BTreeSet<u32> = BTreeSet::new(); let mut wait = vec![];
    for (i, r) in recs.iter_mut().enumerate().filter(|r| r.1.wear.is_some()) { match had.get(&r.key).copied().filter(|n| NUMBERS.contains(n) && used.insert(*n)) { Some(n) => r.set_number(n), None => wait.push(i) } }
    let mut free = NUMBERS.filter(|n| !used.contains(n)); wait.sort_by_key(|i| recs[*i].key); for i in wait { recs[i].set_number(free.next().ok_or(format!("One plugin can hold the outfits of {} people at most, and yours is at that limit", NUMBERS.len()))?); } Ok(())
}
pub fn plugin(db: &Db, lost: &Lost, recs: &[Rec], author: &str, about: &str) -> Result<Vec<u8>, String> {
    let m: BTreeSet<u16> = recs.iter().flat_map(|r| r.needs()).collect(); let mut m: Vec<u16> = m.into_iter().collect(); if m.len() > MOST { return Err("too many different mods for one plugin".into()); }
    // in load order; a mod that is off keeps the place it had
    m.sort_by_key(|p| if *p < LOST { (*p as i32, 0) } else { (lost.0[(*p - LOST) as usize].1.map_or(-1, |a| a as i32), *p) }); let at: std::collections::HashMap<u16, u32> = m.iter().enumerate().map(|(i, p)| (*p, i as u32)).collect(); let id = |k: Key| -> u32 { if k.plugin == OURS { (m.len() as u32) << 24 | k.id } else { at[&k.plugin] << 24 | k.id } };
    let sub = |o: &mut Vec<u8>, t: &Tag, b: &[u8]| { let n = u16::try_from(b.len()).unwrap_or_else(|_| { o.extend(b"XXXX\x04\0"); o.extend((b.len() as u32).to_le_bytes()); 0 }); o.extend(t); o.extend(n.to_le_bytes()); o.extend(b); }; // a field too big for its own size gets it in front
    let mut body = vec![]; let mut order: Vec<&Rec> = recs.iter().collect(); order.sort_by_key(|r| id(r.key));
    for r in &order { let mut d = vec![]; for (t, b, k) in &r.subs { let mut b = b.clone(); for (o, k) in k { b[*o..*o + 4].copy_from_slice(&id(*k).to_le_bytes()); } sub(&mut d, t, &b); }
        body.extend(b"NPC_"); body.extend((d.len() as u32).to_le_bytes()); body.extend(r.flags.to_le_bytes()); body.extend(id(r.key).to_le_bytes()); body.extend(r.tail); body.extend(d); }
    let mut worn: Vec<&(u32, Vec<Key>)> = recs.iter().filter_map(|r| r.wear.as_ref()).collect(); worn.sort_by_key(|w| w.0); let mut robes = vec![];
    for (n, v) in &worn { let mut d = vec![]; sub(&mut d, b"EDID", format!("{}{n:X}\0", crate::wear::MARK).as_bytes()); if !v.is_empty() { sub(&mut d, b"INAM", &v.iter().flat_map(|k| id(*k).to_le_bytes()).collect::<Vec<u8>>()); }
        robes.extend(b"OTFT"); robes.extend((d.len() as u32).to_le_bytes()); robes.extend([0; 4]); robes.extend(id(Key { plugin: OURS, id: *n }).to_le_bytes()); robes.extend([0; 4]); robes.extend(44u16.to_le_bytes()); robes.extend([0; 2]); robes.extend(d); }
    let count = recs.len() + 1 + worn.len() + !worn.is_empty() as usize; let next = worn.last().map_or(NUMBERS.start, |w| w.0 + 1);
    let mut h = vec![]; let mut hd = 1.7f32.to_le_bytes().to_vec(); hd.extend((count as u32).to_le_bytes()); hd.extend(next.to_le_bytes()); sub(&mut h, b"HEDR", &hd);
    let z = |s: &str| { let mut v: Vec<u8> = s.bytes().collect(); v.push(0); v }; sub(&mut h, b"CNAM", &z(author)); sub(&mut h, b"SNAM", &z(about));
    for i in &m { let n = lost.name(Key { plugin: *i, id: 1 }).unwrap_or_else(|| &db.plugins[*i as usize].name); let mut b = crate::to_ansi(n).ok_or_else(|| format!("{n} has letters in its name that the game can't read from another plugin. Rename that file, then save again"))?; b.push(0); sub(&mut h, b"MAST", &b); sub(&mut h, b"DATA", &[0; 8]); }
    let mut o = b"TES4".to_vec(); o.extend((h.len() as u32).to_le_bytes()); o.extend(0x200u32.to_le_bytes()); o.extend(0u32.to_le_bytes()); o.extend(0u32.to_le_bytes()); o.extend(44u16.to_le_bytes()); o.extend(0u16.to_le_bytes()); o.extend(h);
    for (t, b) in [(b"NPC_", body), (b"OTFT", robes)] { if t == b"OTFT" && b.is_empty() { continue; } o.extend(b"GRUP"); o.extend((b.len() as u32 + 24).to_le_bytes()); o.extend(t); o.extend(0u32.to_le_bytes()); o.extend(0u64.to_le_bytes()); o.extend(b); } Ok(o)
}
/// Every field of a record with FormIDs turned into plugin names, for comparing records across plugins.
pub fn fields(db: &Db, l: Loc) -> Result<Vec<(String, Vec<u8>, Vec<Key>)>, String> { let r = carry(db, NONE, l)?; Ok(r.subs.into_iter().map(|(t, b, k)| (text(&t), b, k.into_iter().map(|k| k.1).collect())).collect()) }
