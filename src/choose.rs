//! All faces a person can have, side by side.
use super::*;
use npcstudio::{chosen::{News, Pick}, copy, faces, high, preset, save::tidy};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const LABEL: f32 = 44.0;
const GAP: f32 = 10.0;
/// One face as it was read in the background. `set` is what choosing it puts into effect; None: the older face an earlier edit was made on.
pub struct Read { name: String, hover: String, from: Vec<String>, set: Option<Pick>, top: bool, note: Option<&'static str>, head: Box<Head> }
type Loaded = (Vec<Read>, Files);
struct Face { r: Read, drawn: Drawn, target: Option<(Target, TextureId)>, state: Option<(Camera, Light, i32, i32, usize)> }
#[derive(Default)]
pub struct Choose { /// whose faces these are
    key: Option<Key>, faces: Vec<Face>, reading: Option<Key>, ahead: Option<(Key, Loaded)>, /// a mod's face for everyone: done so far, of how many
    many: Option<(Arc<AtomicUsize>, usize)>, said: Option<String> }
impl Choose { pub fn busy(&self) -> bool { self.key.is_none() || self.reading.is_some() || self.many.is_some() || self.faces.iter().any(|f| f.state.is_none()) } }
/// One person's choice before and after a step, for undoing.
pub(super) struct Step { pub key: Key, pub pick: Option<Pick>, pub look: Option<Npc>, pub after: Option<Npc>,
    /// What was edited on the face before, so that Undo can go on from there.
    pub past: Vec<Npc>, /// part of a change of many people at once
    pub all: Option<Crowd> }
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Crowd { Reset, High }
/// What is remembered about choices for as long as the program runs.
#[derive(Default)]
pub struct Faced { /// "Choose" was pressed
    pub open: bool, /// "Choose" was pressed for the presets
    pub shelf: bool, /// and for copying someone
    pub copy: bool, pub(super) undo: Vec<Vec<Step>>, pub(super) past: Option<(Key, Vec<Npc>)>, /// changes stay with the face they were made on
    pub(super) looks: HashMap<(Key, String), Npc>, /// every mod turned out to have the same face for them
    single: HashSet<Key>, /// read while a save was running
    late: Option<(String, Vec<(Key, Pick, Npc)>)> }
pub(super) fn place_of(p: &Option<Pick>, older: bool) -> String { match p { Some(p) if p.is_face() => p.from.clone(), Some(_) => String::new(), None => if older { "\u{1}older".into() } else { String::new() } } }
pub(super) fn older(c: &Core, k: Key) -> bool { c.store.outdated(k).is_some_and(|s| !s.on_new) }
fn in_words(g: &Game, from: &str, official: bool) -> String { if let Some(n) = copy::made(from) { n.into() } else if official && from != SKYRIM { origin(g, &format!("{from}.esl")) } else { from.into() } }

/// Other records of the open person that look the same without our edits, but not with them.
pub(super) fn twins(c: &Core, o: &Open) -> Vec<Key> {
    let pick = c.store.pick(o.key).filter(|p| p.is_face()); if same_look(&o.now, &o.orig.npc) && pick.is_none() || pick.as_ref().is_some_and(|p| npcstudio::copy::made(&p.from).is_some()) { return vec![]; } let base = |k: Key| scene::base_loc_plain(&c.game.db, &c.store, k).map(|l| npcstudio::face::npc_from(&c.game.db, k, l)).map(|mut n| { tidy(&mut n); n }); let mut mine = None;
    c.people.iter().filter(|p| p.key != o.key && p.unique && p.name == o.person.name).filter(|p| { if mine.is_none() { mine = base(o.key); } let (Some(a), Some(b)) = (&mine, base(p.key)) else { return false }; npcstudio::suggest::same_person(a, &b) && !same_look(&c.look(p.key).unwrap_or(b), &o.now) }).map(|p| p.key).collect()
}
/// Which face they have to start from now.
pub(super) fn face_in_use(c: &Core, k: Key) -> String { place_of(&c.store.pick(k), older(c, k)) }
/// Everything to show for one person.
fn read(c: &Core, k: Key) -> Loaded {
    use rayon::prelude::*; let (g, st) = (&c.game, &c.store); let had = st.pick_saved(k).filter(|p| p.is_face()); let mut v: Vec<(String, Vec<String>, Option<Pick>, bool, Option<&'static str>)> = vec![];
    for x in faces::versions(g, st, k) { let n = in_words(g, &x.from, x.official); let from: Vec<String> = std::iter::once(x.from.clone()).chain(x.also.clone()).collect(); let new = had.as_ref().is_some_and(|h| h.news == Some(News::Changed) && from.contains(&h.from)); let top = x.top; v.push((n, from, Some(if top { Pick::order() } else { Pick::new(&g.db, x) }), top, new.then_some("The mod's new version"))); }
    for p in st.pick(k).into_iter().chain(had.clone()).filter(|p| copy::made(&p.from).is_some()) { if !v.iter().any(|x| x.1.contains(&p.from)) { v.push((in_words(g, &p.from, false), vec![p.from.clone()], Some(p.clone()), false, Some(if high::name_of(&p.from).is_some() { "With the high poly head" } else if copy::name_of(&p.from).is_some() { "Copied from this person" } else { "RaceMenu preset" }))); } }
    if let Some(h) = had.filter(|h| copy::made(&h.from).is_none()) { if h.news.is_some() || !v.iter().any(|x| x.1.contains(&h.from)) { let t = if h.news == Some(News::Changed) { "As you saved it, before the mod changed" } else { "Saved here, the mod is switched off" }; v.push((h.from.clone(), vec![], Some(h), false, Some(t))); } }
    if older(c, k) { v.push(("Your earlier face".into(), vec![], None, false, Some("The one you made your changes on"))); }
    let faces: Vec<Read> = v.into_par_iter().filter_map(|(name, from, set, top, note)| { let mut head = scene::load_as(g, &c.cache, st, k, set.as_ref(), false)?; if !head.exported { return None; } if let Some((w, px)) = &head.skin { if *w > 2048 && w % 2 == 0 { head.skin = Some(half(*w, px)); } }
        let race = set.as_ref().and_then(|p| p.look()).is_some_and(|l| l.race != head.npc.race); let hidden = top && head.fix.is_some(); let hover = if from.len() > 1 { format!("{name}\nThe same face is in {}", from[1..].join(", ")) } else { name.clone() };
        Some(Read { hover, note: note.or(race.then_some("Made for another race")).or(hidden.then_some("partly hidden")), name, from, set, top, head: Box::new(head) }) }).collect();
    let mut files = Files::new(); for f in &faces { files.extend(read_files(&g.vfs, &f.head, |n| files.contains_key(n))); } (faces, files)
}
fn half(w: usize, px: &[u8]) -> (usize, Arc<Vec<u8>>) { let n = w / 2; (n, Arc::new((0..n * n).flat_map(|q| { let a = (q / n * 2 * w + q % n * 2) * 4; [0, 1, 2, 3].map(|k| ((px[a + k] as u32 + px[a + 4 + k] as u32 + px[a + w * 4 + k] as u32 + px[a + w * 4 + 4 + k] as u32) / 4) as u8) }).collect())) }
/// How to lay out n faces so that they are as large as possible: columns, and the size of one picture. When they would get too small the view scrolls instead.
fn layout(n: usize, area: Vec2) -> (usize, Vec2, bool) {
    let fit = |cols: usize| { let rows = n.div_ceil(cols) as f32; let w = (area.x - GAP * (cols - 1) as f32) / cols as f32; let h = (area.y - GAP * (rows - 1.0)) / rows - LABEL; vec2(w, h.min(w / 0.8)) };
    let size = |v: Vec2| v.y.min(v.x / 0.72); let best = (1..=n.max(1)).max_by(|a, b| size(fit(*a)).total_cmp(&size(fit(*b)))).unwrap_or(1); if size(fit(best)) >= 130.0 { return (best, fit(best), false); }
    let cols = ((area.x + GAP) / (150.0 + GAP)).floor().max(1.0) as usize; let w = (area.x - 10.0 - GAP * (cols - 1) as f32) / cols as f32; (cols, vec2(w, w / 0.8), true)
}
impl App {
    /// Do several mods have a face for this person?
    pub(super) fn has_choice(&self, k: Key) -> bool { self.core.as_ref().is_some_and(|c| (c.store.own_folder && c.faces.get(&k).is_some_and(|v| v.len() > 1) && !self.faced.single.contains(&k)) || c.store.pick_saved(k).is_some() || c.store.is_chosen(k)) }
    /// The mod their face is from now, and whether they can have another one.
    pub(super) fn face_from(&self, p: &Person) -> (Option<String>, bool) {
        let c = self.core.as_ref().unwrap(); let can = self.has_choice(p.key); let g = &c.game;
        let n = match c.store.pick(p.key).filter(|p| p.is_face()) { Some(p) if preset::name_of(high::plain(&p.from)).is_some() => Some("A RaceMenu preset".into()), Some(p) if copy::name_of(high::plain(&p.from)).is_some() => Some("Another person".into()), Some(p) => Some(in_words(g, &p.from, g.official(&p.plugin) && g.official(&format!("{}.esl", p.from)))), None if can => c.faces.get(&p.key).and_then(|v| v.first()).cloned(), None => p.face.as_deref().map(plain) }; (n, can)
    }
    pub(super) fn open_choose(&mut self, gl: &glow::Context) { if self.saving.is_some() { return; } self.close_picker(gl); self.close_shelf(gl); self.close_copying(); self.palette = None; self.choose = Some(Choose::default()); }
    fn close_choose(&mut self, gl: &glow::Context) { self.ctx.request_repaint(); if let Some(c) = self.choose.take() { for f in c.faces { self.drop_face(gl, f); } } self.whole_stale(gl); self.drawn_state = None; }
    fn drop_face(&self, gl: &glow::Context, f: Face) { self.r.free(gl, f.drawn); if let Some((t, _)) = f.target { self.r.free_target(gl, &t, true); } }
    /// Read a person's faces in the background; for `ahead` they wait until it is that person's turn.
    fn read_faces(&mut self, k: Key) {
        if let Some(c) = &mut self.choose { c.reading = Some(k); } self.push(Job::Task("faces", Box::new(move |c, _| { let l = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(c, k))).unwrap_or_default(); Box::new(move |a: &mut App, gl: &glow::Context, _: &mut eframe::Frame| { let want = a.target(); let Some(c) = &mut a.choose else { return }; if c.reading == Some(k) { c.reading = None; } if want == Some(k) && c.key != want { a.show_faces(gl, k, l); } else { c.ahead = Some((k, l)); } }) as Apply })));
    }
    fn show_faces(&mut self, gl: &glow::Context, k: Key, l: Loaded) {
        if l.0.len() < 2 { // nothing to choose after all: on to the next one, or back to editing
            self.faced.single.insert(k); let d = self.walk; if d != 0 && self.near(d).is_some() { self.step(d); return; } self.close_choose(gl); self.notices.retain(|n| n.kind != notices::Kind::Info); self.notices.push(notices::Notice::info("There is only one face for this person")); return; }
        self.r.add_files(gl, &l.1, false); let new: Vec<Face> = l.0.into_iter().map(|r| Face { drawn: self.r.upload(gl, &r.head), r, target: None, state: None }).collect();
        let Some(c) = &mut self.choose else { return }; c.key = Some(k); let old = std::mem::replace(&mut c.faces, new); for f in old { self.drop_face(gl, f); }
        // the next one is read ahead, so that going through a list does not wait
        let d = if self.walk < 0 { -1 } else { 1 }; if let Some(n) = self.near(d).filter(|n| *n != k) { self.read_faces(n); }
    }
    /// Keep the faces on screen those of the person who is open.
    fn follow_faces(&mut self, gl: &glow::Context) {
        let Some(k) = self.target() else { self.close_choose(gl); return }; let Some(c) = &mut self.choose else { return }; if c.key == Some(k) { return; } if !self.has_choice(k) { self.close_choose(gl); return; }
        let c = self.choose.as_mut().unwrap(); if c.reading == Some(k) { return; } c.said = None; match c.ahead.take() { Some((n, l)) if n == k => self.show_faces(gl, k, l), _ => self.read_faces(k) }
    }
    /// After a save the choices are part of the mod; undoing them would need files that are gone.
    pub(super) fn faces_saved(&mut self) { self.faced.undo.clear(); if let Some(c) = &mut self.choose { c.key = None; c.reading = None; c.ahead = None; c.said = None; } }
    pub(super) fn wait_for(&self, k: Key, n: Option<Npc>) { let mut p = self.core.as_ref().unwrap().pending.lock().unwrap(); match n { Some(n) => { p.insert(k, n); } None => { p.remove(&k); } } }
    /// Put another face on someone. `clean`: without the changes made on that face before. The change waits for Save like any other.
    pub(super) fn use_face(&mut self, k: Key, set: Option<Pick>, clean: bool) { let w = self.core.as_ref().and_then(|c| c.look(k)).and_then(|n| n.wear); self.face_and_clothes(k, set, clean, w); }
    /// Clothes that were picked don't go with the face: they are given here.
    fn face_and_clothes(&mut self, k: Key, set: Option<Pick>, clean: bool, wear: Option<Vec<Key>>) {
        let c = self.core.clone().unwrap(); if self.saving.is_some() { return; } let st = &c.store; let was = c.pending.lock().unwrap().get(&k).cloned(); let had = c.saved.lock().unwrap().get(&k).cloned();
        let here = (k, place_of(&st.pick(k), older(&c, k))); match was.clone().or(if st.pick_moved(k) { None } else { had.clone() }) { Some(n) => { self.faced.looks.insert(here, n); } None => { self.faced.looks.remove(&here); } }
        let old = match set { Some(p) => st.choose(k, p), None => st.put_pick(k, None) }; let to = (k, place_of(&st.pick(k), older(&c, k))); if clean { self.faced.looks.remove(&to); }
        let kept = self.faced.looks.get(&to).cloned(); let moved = st.pick_moved(k); let base = || scene::load(&c.game, &c.cache, st, k, false).map(|o| { let mut n = o.npc; tidy(&mut n); n });
        let next = if moved || (clean && had.is_some()) || had.as_ref().is_some_and(|h| h.wear != wear) { kept.or_else(base) } else { kept }.map(|n| Npc { wear: wear.clone(), ..n }).filter(|n| moved || had.as_ref().is_none_or(|h| !same_look(h, n)));
        let after = next.clone().or(had); self.wait_for(k, next); self.faced.past = None; let past = self.open.as_mut().filter(|o| o.key == k).map(|o| std::mem::take(&mut o.undo)).unwrap_or_default(); self.faced.undo.push(vec![Step { key: k, pick: old, look: was, after, past, all: None }]); self.misfits.retain(|x| *x != k || !st.is_chosen(k)); self.reopened(k); self.push(Job::Thumb(k));
    }
    /// The open person has another face to start from now.
    pub(super) fn reopened(&mut self, k: Key) { self.dirty = true; let (w, f) = (self.walk, self.follow); self.choose(k); self.walk = w; self.follow = f; }
    /// The face they have anyway, but parts of it are hidden by another plugin: choosing it puts it into our mod, as "Fix" does.
    fn unhide(&mut self, k: Key, i: usize) {
        let c = self.core.clone().unwrap(); let f = &self.choose.as_ref().unwrap().faces[i].r; if !f.top || f.head.fix.is_none() || c.look(k).is_some() || self.saving.is_some() { return; } let mut n = f.head.npc.clone(); tidy(&mut n);
        self.wait_for(k, Some(n.clone())); self.misfits.retain(|x| *x != k); self.dirty = true; self.faced.undo.push(vec![Step { key: k, pick: c.store.pick(k), look: None, after: Some(n), past: vec![], all: None }]);
    }
    /// Back to how the load order has them, clothes included.
    pub(super) fn to_plain(&mut self, k: Key) { self.face_and_clothes(k, Some(Pick::order()), true, None); }
    /// Back to the face the load order gives, without any changes.
    pub(super) fn to_order(&mut self, k: Key) { self.use_face(k, Some(Pick::order()), true); }
    fn undo_face(&mut self, gl: &glow::Context) {
        if self.saving.is_some() { return; } let Some(v) = self.faced.undo.pop() else { return }; let open = self.target(); let go = if v.len() == 1 { Some(v[0].key) } else { open.filter(|k| v.iter().any(|s| s.key == *k)) }; self.back(gl, v); if let Some(c) = &mut self.choose { c.said = None; } if let Some(k) = go { self.reopened(k); if open != go { self.follow = true; } }
    }
    pub(super) fn back(&mut self, gl: &glow::Context, v: Vec<Step>) { let st = self.core.as_ref().unwrap().store.clone(); let many = v.len() > 1; for s in v { st.put_pick(s.key, s.pick); self.wait_for(s.key, s.look); if many { self.forget(gl, s.key); } else { self.push(Job::Thumb(s.key)); self.faced.past = Some((s.key, s.past)); } } self.dirty = true; }
    /// Their picture is drawn again when it comes into view.
    pub(super) fn forget(&mut self, gl: &glow::Context, k: Key) { self.set_thumb(gl, k, Thumb::Waiting); self.thumbs.remove(&k); }
    /// Undo in the editing panel reaches the choice when nothing was edited on top of it.
    pub(super) fn can_unchoose(&self) -> bool { self.open.as_ref().is_some_and(|o| self.faced.undo.iter().rev().flatten().find(|s| s.key == o.key).is_some_and(|s| same_look(&o.now, s.after.as_ref().unwrap_or(&o.orig.npc)))) }
    pub(super) fn unchoose(&mut self, gl: &glow::Context) {
        let Some(k) = self.open.as_ref().map(|o| o.key) else { return }; let Some(i) = self.faced.undo.iter().rposition(|v| v.iter().any(|s| s.key == k)) else { return }; let v = &mut self.faced.undo[i]; let j = v.iter().position(|s| s.key == k).unwrap(); let s = v.remove(j); if v.is_empty() { self.faced.undo.remove(i); } self.back(gl, vec![s]); self.reopened(k);
    }
    /// The look of the open person for the other records of the same person.
    pub(super) fn same_for(&mut self, gl: &glow::Context, keys: Vec<Key>) {
        let (Some(c), Some(o)) = (self.core.clone(), &self.open) else { return }; if self.saving.is_some() { return; } let (db, look) = (&c.game.db, o.now.clone()); let from = c.store.pick(o.key).filter(|p| p.is_face()).map(|p| p.from);
        for k in keys { if let Some(f) = &from { if c.store.pick(k).is_none_or(|p| p.from != *f) { let Some(v) = faces::versions(&c.game, &c.store, k).into_iter().find(|v| v.from == *f || v.also.contains(f)) else { continue }; c.store.choose(k, Pick::new(db, v)); } } let Some(b) = scene::base_npc(db, &c.store, k) else { continue }; let mut n = npcstudio::chosen::graft(db, &b, &look); tidy(&mut n); self.wait_for(k, Some(n)); self.forget(gl, k); self.misfits.retain(|x| *x != k); } self.dirty = true;
    }
    // ---- one mod for many people ----
    /// Mods with a face for people in the list who do not wear it already, and who those are. People with changes of their own are left alone.
    fn mods_here(&self) -> Vec<(String, Vec<Key>)> {
        let c = self.core.as_ref().unwrap(); let (s, p) = (c.saved.lock().unwrap(), c.pending.lock().unwrap()); let mut m: std::collections::BTreeMap<&str, Vec<Key>> = Default::default();
        for k in self.list.iter().map(|i| c.people[*i].key).filter(|k| !s.contains_key(k) && !p.contains_key(k) && !self.faced.single.contains(k)) { for n in c.faces.get(&k).into_iter().flat_map(|v| v.iter().skip(1)) { m.entry(n).or_default().push(k); } }
        let mut v: Vec<(String, Vec<Key>)> = m.into_iter().map(|(a, b)| (a.to_string(), b)).collect(); v.sort_by_key(|x| (x.0 == SKYRIM, x.0.to_lowercase())); v
    }
    fn use_for_all(&mut self, from: String, keys: Vec<Key>) {
        let n = Arc::new(AtomicUsize::new(0)); let Some(c) = &mut self.choose else { return }; c.many = Some((n.clone(), keys.len())); c.said = None;
        self.push(Job::Task("one mod for many", Box::new(move |c, _| { use rayon::prelude::*; let (g, st) = (&c.game, &c.store);
            let v: Vec<(Key, Pick, Npc)> = keys.par_iter().filter_map(|k| { let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let v = faces::versions(g, st, *k).into_iter().find(|v| !v.top && (v.from == from || v.also.contains(&from) || (from == SKYRIM && v.official)))?; let p = Pick::new(&g.db, v); let mut look = npcstudio::chosen::untouched(&g.db, st, *k, &p)?; tidy(&mut look); Some((*k, p, look)) })); n.fetch_add(1, Relaxed); r.ok().flatten() }).collect();
            Box::new(move |a: &mut App, gl: &glow::Context, _: &mut eframe::Frame| { a.faced.late = Some((from, v)); a.late_faces(gl); }) as Apply })));
    }
    /// The answer of `use_for_all`; it waits while a save is running.
    pub(super) fn late_faces(&mut self, gl: &glow::Context) {
        if self.saving.is_some() { return; } if std::mem::take(&mut self.faced.open) { self.open_choose(gl); } if std::mem::take(&mut self.faced.shelf) { self.open_shelf(gl); } if std::mem::take(&mut self.faced.copy) { self.open_copying(gl); } let Some((from, v)) = self.faced.late.take() else { return }; let c = self.core.clone().unwrap(); let mut steps = vec![];
        for (k, p, look) in v { if c.pending.lock().unwrap().contains_key(&k) || c.saved.lock().unwrap().contains_key(&k) { continue; } let pick = c.store.choose(k, p); self.wait_for(k, Some(look.clone())); self.forget(gl, k); self.misfits.retain(|x| *x != k); steps.push(Step { key: k, pick, look: None, after: Some(look), past: vec![], all: None }); }
        let n = steps.len(); let open = self.target().filter(|k| steps.iter().any(|s| s.key == *k)); if n > 0 { self.faced.undo.push(steps); } self.dirty = true; if let Some(k) = open { self.reopened(k); }
        if let Some(c) = &mut self.choose { c.many = None; c.said = Some(match n { 0 => format!("{from} has no other face for anyone in this list."), 1 => format!("1 person has the face from {from} now."), n => format!("{n} people have their face from {from} now.") }); }
    }
    // ---- the window ----
    /// The face in use, going by what is in effect.
    fn used(&self, k: Key) -> Option<usize> {
        let (c, ch) = (self.core.as_ref()?, self.choose.as_ref()?); let f = &ch.faces; let now = c.store.pick(k); match &now { Some(p) if p.is_face() => { let kept = matches!(p.base, npcstudio::chosen::Base::Kept(_)); f.iter().position(|x| kept && x.r.from.is_empty() && x.r.set.as_ref().is_some_and(|s| s.from == p.from)).or_else(|| f.iter().position(|x| x.r.from.contains(&p.from))) } None if older(c, k) => f.iter().position(|x| x.r.set.is_none()), _ => f.iter().position(|x| x.r.top) }
    }
    /// The right panel.
    pub(super) fn choose_side(&mut self, ui: &mut Ui, gl: &glow::Context, _frame: &mut eframe::Frame) {
        self.follow_faces(gl); if self.choose.is_none() { return; } let c = self.core.clone().unwrap(); let idle = self.saving.is_none() && self.choose.as_ref().unwrap().many.is_none(); let (mut done, mut undo) = (false, false); let mut all = None;
        Panel::right("details").resizable(true).default_size(330.0).size_range(290.0..=460.0).frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(16, 6))).show(ui, |ui| {
            self.header(ui); let say = |ui: &mut Ui, t: &str| { ui.add(Label::new(RichText::new(t).size(13.0).color(MUTED)).wrap()); }; ui.add_space(6.0);
            ui.horizontal(|ui| { let last = self.faced.undo.last().map(|v| if v[0].all == Some(Crowd::Reset) { format!("Take back the reset of {}", finish::people(v.len())) } else if v[0].all.is_some() { format!("Take back the high poly heads of {}", finish::people(v.len())) } else if v.len() > 1 { format!("Take back the last choice, for {} people", v.len()) } else { format!("Take back the last choice, for {}", c.people.iter().find(|p| p.key == v[0].key).map(|p| p.name.as_str()).unwrap_or("one person")) });
                let b = ui.add_enabled(last.is_some() && idle, Button::new("Undo")); undo = match last { Some(t) => b.on_hover_text(t), None => b }.clicked(); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { done = ui.add(Button::new(RichText::new("Done").color(BG).strong()).fill(ICE)).on_hover_text("Back to editing (Esc)").clicked(); }); });
            ui.add_space(2.0); ui.label(RichText::new("Choose a face").font(bold(15.0))); say(ui, "Click the face you want. It is used whatever your load order says, and saved with the rest of your changes."); say(ui, "Your own changes stay with the face you made them on.");
            ui.add_space(6.0); let mods = self.mods_here(); let ch = self.choose.as_ref().unwrap();
            if let Some((n, of)) = &ch.many { say(ui, &format!("Reading faces, {} of {of}", n.load(Relaxed))); ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); } else { if let Some(t) = &ch.said { ui.add(Label::new(RichText::new(t).size(13.0).color(GOOD)).wrap()); }
                if !mods.is_empty() { section(ui, "Everyone in this list", false, true, |ui| { say(ui, "Give everyone in the list on the left their face from one mod, where it has one. People you already changed are left alone."); ui.add_space(4.0); ScrollArea::vertical().auto_shrink([false, true]).max_height((ui.available_height() - 60.0).max(60.0)).show(ui, |ui| { ui.set_max_width(ui.available_width() - 10.0); ui.spacing_mut().interact_size.y = 24.0; for (m, keys) in mods {
                    ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| { let t = format!("Use for {}", keys.len()); if link(ui, &t, idle).on_hover_text(format!("Use {} for {}", if m == SKYRIM { "the game's own face".into() } else { format!("the face from {m}") }, if keys.len() == 1 { "1 person".into() } else { format!("{} people", keys.len()) })).clicked() && idle { all = Some((m.clone(), keys)); } ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(&m).size(13.0)).truncate())); })); } }); }); } }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| { ui.add_space(6.0); ui.add(Label::new(RichText::new("Arrow keys choose, Page Down opens the next person.").size(12.0).color(MUTED)).wrap()); });
        });
        let keys = !ui.ctx().egui_wants_keyboard_input() && !self.closing; if keys && idle { undo |= ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key_::Z)); } if keys && self.saving.is_none() { done |= ui.input(|i| i.key_pressed(Key_::Escape)); }
        if let Some((m, k)) = all { self.use_for_all(m, k); } if undo { self.undo_face(gl); } if done { self.close_choose(gl); }
    }
    /// The middle.
    pub(super) fn choose_view(&mut self, ui: &mut Ui, gl: &glow::Context, frame: &mut eframe::Frame) {
        CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| { if self.choose.is_none() { self.preview(ui, frame, gl); return; } let all = ui.available_rect_before_wrap(); let k = self.choose.as_ref().unwrap().key; let ready = k.is_some() && k == self.target();
            let low = if all.width() < 340.0 { 130.0 } else if all.width() < 580.0 { 108.0 } else { 66.0 }; let area = Rect::from_min_max(all.min + vec2(14.0, 14.0), pos2(all.right() - 14.0, all.bottom() - low)); let n = self.choose.as_ref().unwrap().faces.len(); let mut pick = None;
            if n > 0 { let used = k.and_then(|k| self.used(k)); let (cols, cell, scroll) = layout(n, area.size()); let rows = n.div_ceil(cols); let tall = rows as f32 * (cell.y + LABEL) + (rows - 1) as f32 * GAP; let mut ui = ui.new_child(UiBuilder::new().max_rect(area)); let turn = ui.interact(area, Id::unique("faces"), Sense::click_and_drag()); if !scroll { self.steer(&ui, &turn, true); }
                let edited = self.open.as_ref().filter(|o| Some(o.key) == k && self.loading.is_none()).is_some_and(|o| !same_look(&o.now, &o.orig.npc)); self.glide(ui.ctx());
                let mut show = |a: &mut App, ui: &mut Ui, org: Pos2| for i in 0..n { let last = i / cols == rows - 1; let shift = if last { ((rows * cols - n) as f32 * (cell.x + GAP)) / 2.0 } else { 0.0 }; let at = org + vec2((i % cols) as f32 * (cell.x + GAP) + shift, (i / cols) as f32 * (cell.y + LABEL + GAP)); let pic = Rect::from_min_size(at, cell); if !ui.is_rect_visible(pic) { a.choose.as_mut().unwrap().faces[i].state.get_or_insert((a.cam, a.light, 0, 0, 0)); continue; }
                    let r = ui.interact(Rect::from_min_size(at, cell + vec2(0.0, LABEL)), Id::unique("face").with(i), Sense::click_and_drag()); a.steer(ui, &r, !scroll || ui.input(|i| i.modifiers.command)); a.one_face(ui, gl, frame, i, pic, used == Some(i), edited, r.hovered() && ready); let f = &a.choose.as_ref().unwrap().faces[i]; if r.on_hover_text(&f.r.hover).clicked() && ready { pick = Some(i); } };
                if scroll { ScrollArea::vertical().auto_shrink(false).scroll_source(scroll_area::ScrollSource { drag: scroll_area::DragScroll::Never, ..Default::default() }).show(&mut ui, |ui| { let (r, _) = ui.allocate_exact_size(vec2(area.width() - 10.0, tall), Sense::hover()); show(self, ui, r.min); if let Some(y) = ui.data_mut(|d| d.remove_temp::<usize>(Id::unique("face to show"))) { ui.scroll_to_rect(Rect::from_min_size(r.min + vec2(0.0, (y / cols) as f32 * (cell.y + LABEL + GAP)), cell + vec2(0.0, LABEL)), None); } }); } else { let wide = cols as f32 * (cell.x + GAP) - GAP; show(self, &mut ui, area.center() - vec2(wide, tall) / 2.0); }
                if ready && self.saving.is_none() && !self.closing && !ui.ctx().egui_wants_keyboard_input() { let d = ui.input(|i| i.key_pressed(Key_::ArrowRight) as i32 + i.key_pressed(Key_::ArrowDown) as i32 * cols as i32 - i.key_pressed(Key_::ArrowLeft) as i32 - i.key_pressed(Key_::ArrowUp) as i32 * cols as i32); if d != 0 { let to = used.map_or(0, |u| u as i32 + d); if (0..n as i32).contains(&to) { pick = Some(to as usize); } }
                    for (i, key) in [Key_::Num1, Key_::Num2, Key_::Num3, Key_::Num4, Key_::Num5, Key_::Num6, Key_::Num7, Key_::Num8, Key_::Num9].into_iter().enumerate().take(n) { if ui.input(|x| x.key_pressed(key)) { pick = Some(i); } } }
                if let Some(i) = pick.filter(|_| scroll) { ui.data_mut(|d| d.insert_temp(Id::unique("face to show"), i)); }
                if let (Some(i), Some(k)) = (pick.filter(|i| Some(*i) == used), k) { self.unhide(k, i); }
                if let (Some(i), Some(k)) = (pick.filter(|i| Some(*i) != used), k) { let s = self.choose.as_ref().unwrap().faces[i].r.set.clone(); self.use_face(k, s, false); } }
            if ui.ctx().animate_bool_with_time(Id::unique("slowfaces"), !ready, 0.25) >= 1.0 || (n == 0 && !ready) { let g = ui.painter().layout_no_wrap("Opening…".into(), bold(14.0), TEXT); let b = Rect::from_center_size(all.center_top() + vec2(0.0, 32.0), g.size() + vec2(20.0, 10.0)); ui.painter().rect_filled(b, 4.0, Color32::from_rgba_unmultiplied(20, 24, 28, 215)); ui.painter().galley(b.min + vec2(10.0, 5.0), g, TEXT); }
            self.view_bars(ui, all, false); });
    }
    /// One picture with the name of its mod.
    #[allow(clippy::too_many_arguments)]
    fn one_face(&mut self, ui: &Ui, gl: &glow::Context, frame: &mut eframe::Frame, i: usize, pic: Rect, on: bool, edited: bool, hot: bool) {
        let ppp = ui.ctx().pixels_per_point(); let (w, h) = (((pic.width() * ppp) as i32).max(16), ((pic.height() * ppp) as i32).max(16)); let c = self.core.clone().unwrap(); let ch = self.choose.as_mut().unwrap(); let key = ch.key; let f = &mut ch.faces[i];
        if f.target.as_ref().is_none_or(|t| t.0.w != w || t.0.h != h) { if let Some((t, _)) = f.target.take() { self.r.free_target(gl, &t, true); } let t = self.r.target(gl, w, h); let id = frame.register_native_glow_texture(t.tex); f.target = Some((t, id)); f.state = None; }
        // the one in use is shown with the changes made on it
        let mine = self.open.as_ref().filter(|o| on && edited && Some(o.key) == key); let st = (self.cam, self.light, w, h, mine.map_or(0, |o| Arc::as_ptr(&o.orig) as usize)); let (t, id) = f.target.as_ref().unwrap();
        if f.state != Some(st) { let (hd, d) = match mine { Some(o) => (&o.head, &o.drawn), None => (&*f.r.head, &f.drawn) }; self.r.draw(gl, hd, d, t, self.cam, self.light, false); f.state = Some(st); }
        let p = ui.painter(); p.add(epaint::RectShape::filled(pic, 6.0, Color32::WHITE).with_texture(*id, Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0))));
        if on { p.rect_stroke(pic, 6.0, Stroke::new(2.0, ICE), StrokeKind::Inside); } else if hot { p.rect_stroke(pic, 6.0, Stroke::new(1.0, MUTED), StrokeKind::Inside); }
        let line = |t: &str, f: FontId, col: Color32, y: f32| { let mut j = text::LayoutJob::simple_singleline(t.into(), f, col); j.wrap = text::TextWrapping::truncate_at_width(pic.width() - 4.0); let g = p.layout_job(j); p.galley(pos2(pic.center().x - g.size().x / 2.0, pic.bottom() + y), g, col); };
        line(&f.r.name, if on { bold(14.0) } else { FontId::proportional(14.0) }, if on { Color32::WHITE } else { TEXT }, 5.0);
        let chosen = on && key.is_some_and(|k| c.store.is_chosen(k)); let mut s: Vec<String> = vec![]; if chosen { s.push("Your choice".into()); } if f.r.top { s.push(if chosen { "in game by default too" } else { "In game by default" }.into()); } if let Some(n) = f.r.note.filter(|_| !(f.r.top && key.is_some_and(|k| c.look(k).is_some()))) { s.push(n.into()); } if on && edited { s.push(if s.is_empty() { "Edited" } else { "edited" }.into()); }
        for x in s.iter_mut().skip(1) { if let Some(t) = [("Saved here", "saved here"), ("As you", "as you"), ("Made for", "made for"), ("The ", "the ")].iter().find(|t| x.starts_with(t.0)) { *x = x.replacen(t.0, t.1, 1); } }
        line(&s.join(", "), FontId::proportional(12.0), MUTED, 24.0);
    }
}
/// A quiet way in, like the "Choose" of the rows below.
pub(super) fn link(ui: &mut Ui, t: &str, on: bool) -> Response { let g = ui.painter().layout_no_wrap(t.into(), FontId::proportional(13.0), ICE); let (r, q) = ui.allocate_exact_size(vec2(g.size().x, ui.spacing().interact_size.y), if on { Sense::click() } else { Sense::hover() }); ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, t, FontId::proportional(13.0), if !on { MUTED } else if q.hovered() { Color32::WHITE } else { ICE }); if on { q.on_hover_cursor(CursorIcon::PointingHand) } else { q } }
