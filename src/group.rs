//! Restyling a whole group: suggestions for everyone, which the user keeps or changes.
use super::*;
use npcstudio::suggest::{self, same_person, Idea, Stock, Wish};
use std::{sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, OnceLock}, time::{Duration, Instant}};

/// The largest group, and how many people keep their pictures in video memory (two of 0.3 MB each).
const MOST: usize = 300;
const PICTURED: usize = 90;
const ON: Color32 = Color32::from_rgb(52, 84, 102);
/// Worked out once per session, and what was chosen on this screen the last time.
static STOCK: Mutex<Option<Arc<Stock>>> = Mutex::new(None);
static LAST: Mutex<Option<Options>> = Mutex::new(None);
static CHILD: OnceLock<Mutex<HashMap<Key, bool>>> = OnceLock::new();

#[derive(Clone, PartialEq)]
struct Options { hair: bool, beard: bool, brows: bool, face: bool, physics: bool, /// as the mod list of the part menus names them; empty: all
    /// mods for hair, beard and brows; none picked: all
    mods: [HashSet<String>; 3], stars: bool, /// leave out people who are already changed
    leave: bool }
impl Default for Options { fn default() -> Self { Options { hair: true, beard: true, brows: true, face: true, physics: false, mods: Default::default(), stars: false, leave: true } } }
fn last() -> Options { LAST.lock().unwrap().clone().unwrap_or_default() }

/// Something running in the background: how far it is, and a way to stop it.
#[derive(Default)]
struct Work { stop: AtomicBool, at: Mutex<(String, f32)> }
struct Stopped;
impl Work {
    fn tick(&self, ctx: &Context, a: usize, b: usize, words: impl Fn(usize, usize) -> (String, f32)) {
        if self.stop.load(Relaxed) { std::panic::resume_unwind(Box::new(Stopped)); } *self.at.lock().unwrap() = words(a, b); ctx.request_repaint(); }
}
type Pic = (TextureId, glow::Texture);
struct Row { key: Key, person: usize, /// untouched, on them now, and suggested
    base: Npc, now: Npc, look: Option<Npc>, none: Option<String>, /// the face these belong to, as `face_in_use` calls it
    face: String, /// already changed before this screen was opened
    mine: bool, /// there is a look, and it is not what they wear anyway
    new: bool, skip: bool, keep: bool, hand: bool, turn: u32, /// looks this person was shown already
    shown: Vec<Npc>, /// the latest request for a look
    run: u32, waiting: bool, /// goes up with every new look; which one is on the picture and which was asked for
    ver: u32, have: Option<u32>, asked: Option<u32>, seen: u64, pics: [Option<Pic>; 2], /// what is new, in a few words
    news: String }
impl Row {
    fn locked(&self) -> bool { self.keep || self.hand }
    /// Gets a new look when the user is done here.
    fn used(&self) -> bool { !self.skip && self.new }
    /// They were changed outside of this screen, or got another face: that is how they look now, and nothing of it is up to this screen any more.
    fn outside(&mut self, c: &Core, gl: &glow::Context, seen: Npc) {
        let face = choose::face_in_use(c, self.key); if face != self.face { if let Some(o) = scene::load(&c.game, &c.cache, &c.store, self.key, false) { self.base = o.npc; save::tidy(&mut self.base); } self.face = face; } self.now = seen.clone(); self.set(Some(seen), None, &c.game.db); self.ver += 1; self.hand = true; self.skip = false; self.shown.clear(); self.asked = None; if let Some((_, t)) = self.pics[0].take() { unsafe { use glow::HasContext; gl.delete_texture(t) } }
    }
    fn set(&mut self, look: Option<Npc>, none: Option<String>, db: &npcstudio::esp::Db) { let same = match (&self.look, &look) { (Some(a), Some(b)) => same_look(a, b), (None, None) => true, _ => false }; if !same { self.ver += 1; } self.new = none.is_none() && look.as_ref().is_some_and(|l| !same_look(l, &self.now)); self.news = look.as_ref().map(|l| news(db, &self.now, l)).unwrap_or_default(); self.look = look; self.none = none; }
}
/// What Undo brings back.
#[derive(Clone)]
struct Was { key: Key, look: Option<Npc>, none: Option<String>, skip: bool, keep: bool, hand: bool, turn: u32 }
struct Step { rows: Vec<Was>, seed: u64, opts: Options }
/// Both heads of the selected person, large.
struct Big { key: Key, ver: u32, heads: [Head; 2], drawn: [Drawn; 2] }
type Pair = (Option<(Box<Head>, Files)>, Option<(Box<Head>, Files)>);
#[derive(Clone, Copy, PartialEq)]
enum Mode { Grid, /// one person is in the normal editor
    Editor(Key), /// the looks were taken over; kept for Undo
    Used }
pub struct Group { id: u64, title: String, mode: Mode, rows: Vec<Row>, opts: Options, seed: u64, sel: usize, children: usize, faceless: usize, mods: Vec<(String, [usize; 3], Vec<u16>)>, /// mods whose hair all moves, as far as looked at
    moving: HashMap<String, bool>, /// the most room the facts about someone took: it is kept, so that nothing moves away under the mouse
    facts: f32,
    /// what runs for everyone, and what ran into trouble
    work: Option<Arc<Work>>, failed: bool, opened: bool, changed: Option<Instant>, wanted: Arc<Mutex<HashSet<Key>>>, ready: Vec<(Key, u32, Pair)>, undo: Vec<Step>, frame: u64, scroll: f32, follow: bool,
    big: Option<Big>, big_asked: Option<(Key, u32)>, /// loaded once the selection rests for a moment
    big_soon: Option<((Key, u32), Instant)>, aim: Arc<AtomicU64>, targets: [Option<(Target, TextureId)>; 2], drawn: Option<(Camera, Light, i32, i32, Key, u32)>, cam: Camera, cam_to: Camera,
    /// waiting changes from before, of the person in the editor or of everyone who got a new look
    before: Vec<(Key, Option<Npc>)>, asking: bool, /// the window was to be closed
    quit: bool, /// a list was open when this frame began, so the keys are for that
    popup: bool }
impl Group {
    pub fn busy(&self) -> bool { self.mode == Mode::Grid && (self.work.is_some() || self.changed.is_some() || self.big_soon.is_some() || !self.ready.is_empty() || self.rows.iter().any(|r| r.waiting || (r.asked.is_some() && r.asked != r.have)) || self.big_asked != self.big.as_ref().map(|b| (b.key, b.ver))) }
    /// It takes up the window now.
    /// This person and their other records that are on the same suggestion.
    fn alike(&self, k: Key) -> Vec<Key> { let Some(a) = self.rows.iter().find(|r| r.key == k) else { return vec![] }; self.rows.iter().filter(|r| r.key == k || !r.locked() && !r.skip && r.turn == a.turn && same_person(&r.now, &a.now)).map(|r| r.key).collect() }
    pub fn grid(&self) -> bool { self.mode == Mode::Grid }
    pub fn editing(&self) -> bool { matches!(self.mode, Mode::Editor(_)) }
    /// Everyone on the screen, as places in `rows`.
    fn shown(&self) -> Vec<usize> { (0..self.rows.len()).filter(|i| !(self.opts.leave && self.rows[*i].mine)).collect() }
    fn row(&mut self, k: Key) -> Option<&mut Row> { self.rows.iter_mut().find(|r| r.key == k) }
    fn remember(&mut self) { let rows = self.rows.iter().map(|r| Was { key: r.key, look: r.look.clone(), none: r.none.clone(), skip: r.skip, keep: r.keep, hand: r.hand, turn: r.turn }).collect(); self.undo.push(Step { rows, seed: self.seed, opts: self.opts.clone() }); if self.undo.len() > 40 { self.undo.remove(0); } }
    /// People the user picked something for by hand.
    pub(super) fn ask_to_quit(&mut self) { self.asking = true; self.quit = true; }
    pub(super) fn picked(&self) -> usize { self.rows.iter().filter(|r| !matches!(self.mode, Mode::Editor(k) if k == r.key)).filter(|r| (r.hand && r.new) || r.keep || r.skip || r.turn > 0).count() } // who is open in the editor is an edit like any other
    fn stop(&mut self) { if let Some(w) = self.work.take() { w.stop.store(true, Relaxed); } }
}
fn people(n: usize) -> String { if n == 1 { "1 person".into() } else { format!("{n} people") } }
/// 1442 -> 1,442
fn number(n: usize) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(','); } o.push(c); } o }
fn list(v: &[&str]) -> String { match v { [] => String::new(), [a] => a.to_string(), [a @ .., b] => format!("{} and {b}", a.join(", ")) } }
fn part_of(a: usize, b: usize) -> f32 { a as f32 / b.max(1) as f32 }
fn child(c: &Core, k: Key) -> bool { *CHILD.get_or_init(Default::default).lock().unwrap().entry(k).or_insert_with(|| scene::base_npc(&c.game.db, &c.store, k).and_then(|n| race(&c.game.db, n.race)).is_some_and(|r| r.flags & 4 != 0)) }
fn cut(p: &Painter, t: &str, f: FontId, col: Color32, w: f32) -> Arc<Galley> { let mut j = text::LayoutJob::simple_singleline(t.into(), f, col); j.wrap = text::TextWrapping::truncate_at_width(w.max(0.0)); p.layout_job(j) }
fn main_button(t: String) -> Button<'static> { Button::new(RichText::new(t).color(BG).strong()).fill(ICE) }
/// The part of one kind that a look names, without loose pieces.
fn part(db: &npcstudio::esp::Db, n: &Npc, kind: u32) -> Option<HeadPart> { n.parts.iter().filter_map(|k| head_part(db, *k)).find(|h| h.kind == kind && h.flags & 8 == 0) }
fn new_face(a: &Npc, b: &Npc) -> bool { let mut a = a.clone(); a.parts = b.parts.clone(); a.hair_color = b.hair_color; !same_look(&a, b) }
/// What a suggestion changes: the name of the hair says most, the rest is only named when the hair stays.
fn news(db: &npcstudio::esp::Db, now: &Npc, look: &Npc) -> String {
    let new = |k: u32| part(db, look, k).map(|h| h.key) != part(db, now, k).map(|h| h.key); if new(3) { return part(db, look, 3).map(|h| part_name(&h)).unwrap_or("No hair".into()); }
    let mut v = vec![]; if new(4) { v.push(if part(db, look, 4).is_none() { "no beard" } else { "beard" }); } if new(6) { v.push("brows"); } if new_face(now, look) { v.push("face"); } if v.is_empty() { return if same_look(now, look) { "No change".into() } else { "New hair color".into() }; } if v == ["no beard"] { "No beard".into() } else { format!("New {}", list(&v)) }
}
/// A quiet word that can be clicked, right-aligned at `at`. Returns its left end.
pub(super) fn word(ui: &Ui, id: Id, at: Pos2, t: &str, size: f32, hint: &str) -> (f32, bool) {
    let g = ui.painter().layout_no_wrap(t.into(), FontId::proportional(size), Color32::PLACEHOLDER); let r = Rect::from_min_max(pos2(at.x - g.size().x, at.y - g.size().y / 2.0), pos2(at.x, at.y + g.size().y / 2.0));
    let q = ui.interact(r.expand2(vec2(5.0, 4.0)), id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand); ui.painter().galley(r.min, g, if q.hovered() { Color32::WHITE } else { ICE }); let c = q.clicked(); if !hint.is_empty() { q.on_hover_text(hint); } (r.left(), c)
}
/// The round tick in the corner of a picture: on for looks that will be used.
fn tick(ui: &Ui, id: Id, at: Rect, on: bool) -> bool {
    let b = Rect::from_center_size(at.right_top() + vec2(-15.0, 15.0), vec2(28.0, 28.0)); let q = ui.interact(b, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand); let (p, c, hot) = (ui.painter(), b.center(), q.hovered());
    p.circle_filled(c, 10.0, if on { ICE } else { Color32::from_rgba_unmultiplied(20, 24, 28, 215) }); if !on || hot { p.circle_stroke(c, 10.0, Stroke::new(1.4, if hot { Color32::WHITE } else { MUTED })); }
    if on || hot { p.line(vec![c + vec2(-4.5, 0.3), c + vec2(-1.3, 3.5), c + vec2(4.7, -3.4)], Stroke::new(2.0, if on { BG } else { TEXT })); }
    let c = q.clicked(); q.on_hover_text(if on { "Skip this person" } else { "Use this look" }); c
}
/// A line that is on or off.
fn option(ui: &mut Ui, on: &mut bool, can: bool, t: &str, hint: &str) {
    let (r, q) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), if can || *on { Sense::click() } else { Sense::hover() }); let b = Rect::from_center_size(pos2(r.left() + 9.0, r.center().y), vec2(18.0, 18.0)); let live = can || *on; let hot = live && q.hovered(); let p = ui.painter();
    p.rect_filled(b, 4.0, if *on { ICE } else { RAISED }); if !*on { p.rect_stroke(b, 4.0, Stroke::new(1.0, if hot { MUTED } else { Color32::from_rgb(74, 84, 92) }), StrokeKind::Inside); } else { let c = b.center(); p.line(vec![c + vec2(-4.2, 0.3), c + vec2(-1.2, 3.3), c + vec2(4.4, -3.2)], Stroke::new(2.0, BG)); }
    p.text(pos2(r.left() + 27.0, r.center().y), Align2::LEFT_CENTER, t, FontId::proportional(14.0), if !live { Color32::from_rgb(96, 104, 110) } else if hot { Color32::WHITE } else { TEXT }); if q.clicked() { *on = !*on; } let q = if live { q.on_hover_cursor(CursorIcon::PointingHand) } else { q }; q.on_hover_text(hint);
}
/// Half of a pair of pictures.
fn half(p: &Painter, r: Rect, right: bool, t: Option<TextureId>, dim: bool) {
    let c = if right { CornerRadius { nw: 0, sw: 0, ne: 6, se: 6 } } else { CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 } }; p.rect_filled(r, c, Color32::from_rgb(33, 38, 43));
    if let Some(t) = t { let a = r.width() / r.height() / 0.8; let (u, v) = (a.min(1.0) * 0.5, (1.0 / a).min(1.0) * 0.5); p.add(epaint::RectShape::filled(r, c, if dim { Color32::from_white_alpha(80) } else { Color32::WHITE }).with_texture(t, Rect::from_min_max(pos2(0.5 - u, 0.5 + v), pos2(0.5 + u, 0.5 - v)))); }
}

/// What can come from its own mods: the kind of part, and its name.
const KINDS: [(u32, &str); 3] = [(3, "Hair"), (4, "Beard"), (6, "Brows")];
/// The mods that one kind of part may come from: any number of them, or all.
fn mod_list(ui: &mut Ui, name: &str, i: usize, on: &mut HashSet<String>, mods: &[(String, [usize; 3], Vec<u16>)]) {
    let v: Vec<&(String, [usize; 3], Vec<u16>)> = mods.iter().filter(|m| m.1[i] > 0).collect(); let t = if on.is_empty() { "All mods".to_string() } else { v.iter().filter(|m| on.contains(&m.0)).map(|m| m.0.as_str()).collect::<Vec<_>>().join(", ") };
    let r = ComboBox::from_id_salt(("group mods", i)).width(ui.available_width()).height(420.0).truncate().selected_text(&t).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| { let mut all = on.is_empty(); option(ui, &mut all, true, "All mods", ""); if all { on.clear(); }
        for (m, n, _) in v { let mut x = on.contains(m); let was = x; option(ui, &mut x, true, &format!("{m}   {}", n[i]), ""); if x != was { if x { on.insert(m.clone()); } else { on.remove(m); } } } }).response;
    r.on_hover_text(if on.is_empty() { format!("Pick the mods that {} may come from", name.to_lowercase()) } else { t });
}
/// Three of the mod's hairs are looked at: mods with moving hair usually have nothing else.
fn all_move(c: &Core, mods: &[(String, [usize; 3], Vec<u16>)], m: &str) -> bool {
    let Some(m) = mods.iter().find(|x| x.0 == m) else { return false }; let seen: Vec<bool> = c.parts.iter().filter(|h| h.kind == 3 && m.2.contains(&h.key.plugin) && c.game.vfs.source(&h.model).is_some()).take(12).filter_map(|h| suggest::moves(&c.game, h)).take(3).collect(); !seen.is_empty() && seen.iter().all(|x| *x)
}

impl App {
    /// The number of people on the left, and the way in here at the right end of the line.
    pub(super) fn group_line(&mut self, ui: &mut Ui) {
        let c = self.core.clone().unwrap(); let n = self.list.len(); let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover()); ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, people(n), FontId::proportional(12.0), MUTED); let used = self.crowd_line(ui, rect); let rect = Rect::from_min_max(rect.min, pos2(rect.right() - used, rect.bottom()));
        if n < 2 || self.group.as_ref().is_some_and(|g| g.editing()) { return; } let keys: Vec<Key> = if n > MOST * 2 { vec![] } else { self.list.iter().map(|i| c.people[*i].key).filter(|k| !child(&c, *k) && !self.faceless.contains(k) && !matches!(self.thumbs.get(k), Some(Thumb::None))).collect() };
        let all = keys.len(); let open = if last().leave { let (s, p) = (c.saved.lock().unwrap().keys().copied().collect::<HashSet<Key>>(), c.pending.lock().unwrap().keys().copied().collect::<HashSet<Key>>()); keys.iter().filter(|k| !((s.contains(k) || p.contains(k)) && !self.fixed.contains(k))).count() } else { all };
        if n > MOST * 2 || all > MOST { let r = ui.interact(Rect::from_min_max(pos2(rect.right() - 90.0, rect.top()), rect.max), Id::unique("restyle many"), Sense::hover()); ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, "Restyle a group", FontId::proportional(12.0), Color32::from_rgb(96, 104, 110)); r.on_hover_text(format!("Pick a mod, a location or a hairstyle above first. This works for up to {MOST} people at once.")); return; }
        if all < 2 { return; } let say = if open == 0 { "Restyle these people".into() } else if open == n { format!("Restyle these {n} people") } else { format!("Restyle {open} of them") };
        let mut why = "Get a new look suggested for everyone in this list. Nothing changes until you say so.".to_string(); if all < n || open < all { let mut v = vec![]; if open < all { v.push(format!("{} you already changed", all - open)); } if all < n { v.push(format!("{} who are children or have no face to show", n - all)); } why += &format!("\nLeft out: {}.", v.join(", ")); }
        if word(ui, Id::unique("restyle"), rect.right_center(), &say, 12.0, &why).1 && self.saving.is_none() { self.group_start(); }
    }
    /// Runs `run` in the background and gives the answer to `then`, unless the group was closed or something newer runs instead.
    fn behind<T: Send + 'static>(&self, name: &'static str, w: &Arc<Work>, run: impl FnOnce(&Arc<Core>, &Queue, &Work, &Context) -> T + Send + 'static, then: impl FnOnce(&mut App, &glow::Context, &mut eframe::Frame, T) + Send + 'static) {
        let (w, ctx, id) = (w.clone(), self.ctx.clone(), self.group.as_ref().map(|g| g.id));
        self.push(Job::Task(name, Box::new(move |c, q| { let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(c, q, &w, &ctx))); Box::new(move |a: &mut App, gl: &glow::Context, f: &mut eframe::Frame| { if w.stop.load(Relaxed) || a.group.as_ref().map(|g| g.id) != id { return; }
            match r { Ok(v) => then(a, gl, f, v), Err(_) => { log(&format!("restyling: {name} failed")); if let Some(g) = &mut a.group { g.stop(); g.failed = true; for r in &mut g.rows { r.waiting = false; } } } } }) })));
    }
    fn group_start(&mut self) {
        let c = self.core.clone().unwrap(); static ID: AtomicU64 = AtomicU64::new(1); let list: Vec<usize> = self.list.iter().copied().filter(|i| !self.faceless.contains(&c.people[*i].key)).collect(); let (small, list): (Vec<usize>, Vec<usize>) = list.into_iter().partition(|i| child(&c, c.people[*i].key));
        let title = match (&self.home, self.search.trim()) { (Some(h), "") => self.menu.name(h, true), (Some(h), s) => format!("“{s}” in {}", self.menu.name(h, true)), (None, "") => match self.who { Who::Edited => "Edited people".into(), Who::Fixed => "Fixed people".into(), _ => "Everyone".into() }, (None, s) => format!("“{s}”") };
        let mine: HashSet<Key> = c.saved.lock().unwrap().keys().chain(c.pending.lock().unwrap().keys()).filter(|k| !self.fixed.contains(k)).copied().collect();
        let mut opts = last(); if !list.iter().any(|i| !mine.contains(&c.people[*i].key)) { opts.leave = false; }
        let mut mods: HashMap<String, ([usize; 3], HashSet<u16>)> = HashMap::new(); for h in c.parts.iter().filter(|h| [3, 4, 6].contains(&h.kind)) { let p = &c.game.db.plugins[h.key.plugin as usize].name; let m = mods.entry(if c.game.official(p) { SKYRIM.into() } else { origin(&c.game, p) }).or_default(); m.0[KINDS.iter().position(|k| k.0 == h.kind).unwrap()] += 1; m.1.insert(h.key.plugin); }
        let mut mods: Vec<(String, [usize; 3], Vec<u16>)> = mods.into_iter().map(|(n, (a, b))| (n, a, b.into_iter().collect())).collect(); mods.sort_by_key(|m| (m.0 != SKYRIM, m.0.to_lowercase())); for (i, o) in opts.mods.iter_mut().enumerate() { o.retain(|m| mods.iter().any(|x| x.0 == *m && x.1[i] > 0)); }
        let work = Arc::new(Work::default()); *work.at.lock().unwrap() = ("Looking at everyone".into(), 0.0); let faceless = self.list.len() - small.len() - list.len(); let seed = self.start.elapsed().as_nanos() as u64 | 1;
        self.group = Some(Group { id: ID.fetch_add(1, Relaxed), title, mode: Mode::Grid, rows: vec![], opts, seed, sel: 0, children: small.len(), faceless, mods, moving: HashMap::new(), facts: 66.0, work: Some(work.clone()), failed: false, opened: false, changed: None, wanted: Default::default(), ready: vec![], undo: vec![], frame: 0, scroll: 0.0, follow: false, big: None, big_asked: None, big_soon: None, aim: Default::default(), targets: [None, None], drawn: None, cam: CARD_CAM, cam_to: CARD_CAM, before: vec![], asking: false, quit: false, popup: false });
        self.behind("opening the group", &work, move |c, _, w, ctx| { use rayon::prelude::*; let (g, all, done) = (&c.game, list.len(), std::sync::atomic::AtomicUsize::new(0));
            list.par_iter().map(|i| { let k = c.people[*i].key; let o = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scene::load(g, &c.cache, &c.store, k, false))).unwrap_or(None); w.tick(ctx, done.fetch_add(1, Relaxed) + 1, all, |a, b| (format!("Looking at everyone, {a} of {b}"), part_of(a, b)));
                let o = o.filter(|o| o.pieces.iter().any(|p| p.kind == scene::Kind::Face))?; let mut base = o.npc; save::tidy(&mut base); let mut now = c.look(k).unwrap_or_else(|| base.clone()); save::tidy(&mut now); Some((*i, k, base, now)) }).collect::<Vec<_>>()
        }, move |a, _, _, v| { let g = a.group.as_mut().unwrap(); g.faceless += v.iter().filter(|x| x.is_none()).count(); g.rows = v.into_iter().flatten().map(|(person, key, base, now)| Row { key, person, base, face: choose::face_in_use(a.core.as_ref().unwrap(), key), mine: mine.contains(&key), now, look: None, none: None, new: false, skip: false, keep: false, hand: false, turn: 0, shown: vec![], run: 0, waiting: false, ver: 0, have: None, asked: None, seen: 0, pics: [None, None], news: String::new() }).collect(); g.work = None; g.opened = true; g.sel = g.shown().first().copied().unwrap_or(0); a.group_find(None); });
    }
    /// New looks: for one person, or for everyone who has none that has to stay.
    fn group_find(&mut self, one: Option<Key>) {
        let only = if last().stars || self.group.as_ref().is_some_and(|g| g.opts.stars) { self.fav.parts() } else { HashSet::new() }; let Some(g) = &mut self.group else { return }; let o = g.opts.clone(); *LAST.lock().unwrap() = Some(o.clone()); g.failed = false;
        let wish = Wish { hair: o.hair, beard: o.beard, brows: o.brows, face: o.face, physics: o.physics, from: KINDS.iter().zip(&o.mods).filter(|(_, o)| !o.is_empty()).map(|(k, o)| (k.0, g.mods.iter().filter(|m| o.contains(&m.0)).flat_map(|m| m.2.iter().copied()).collect())).collect(), only: if o.stars { only } else { HashSet::new() }, seed: g.seed };
        let shown: HashSet<usize> = g.shown().into_iter().collect(); if one.is_none() { g.stop(); } let like = one.map_or(vec![], |k| g.alike(k)); let mut who = vec![]; for (i, r) in g.rows.iter_mut().enumerate() { if match one { Some(_) => like.contains(&r.key), None => shown.contains(&i) && !r.locked() } { r.run += 1; r.waiting = true; who.push((r.key, r.run)); } } if who.is_empty() { return; }
        // the others count with the look they are about to get, so that nobody gets the same one
        let ask: HashSet<Key> = who.iter().map(|w| w.0).collect(); let now: HashMap<Key, Npc> = g.rows.iter().map(|r| (r.key, if !ask.contains(&r.key) && r.used() { r.look.clone().unwrap() } else { r.now.clone() })).collect(); let turn: HashMap<Key, u32> = g.rows.iter().map(|r| (r.key, r.turn)).collect();
        let work = Arc::new(Work::default()); *work.at.lock().unwrap() = ("Finding looks".into(), 0.0); if one.is_none() { g.work = Some(work.clone()); }
        let shown = one.and_then(|k| g.rows.iter().find(|r| r.key == k)).map(|r| r.shown.clone()).unwrap_or_default();
        self.behind("finding looks", &work, move |c, _, w, ctx| {
            let stock = { let mut s = STOCK.lock().unwrap_or_else(|e| e.into_inner()); match &*s { Some(s) => s.clone(), None => { let new = Arc::new(Stock::new(&c.game, &c.cache, &c.store, &c.parts, &|a, b| w.tick(ctx, a, b, |a, b| if b > 9 { (format!("Looking through {} hairs", number(b)), part_of(a, b)) } else { ("Looking at your hairs".into(), 0.0) }))); *s = Some(new.clone()); new } } };
            let keys: Vec<Key> = who.iter().map(|w| w.0).collect(); let n = keys.len(); let mut turn = turn;
            // first everyone, then the parts that were not looked at before, then everyone again
            let words = |a: usize, b: usize| { let parts = b.saturating_sub(n * 2); if n == 1 || b < n { ("Finding looks".into(), 0.0) } else if b < n * 2 { (format!("Finding looks, {a} of {b}"), part_of(a, b)) } else if a <= n { (format!("Looking at their hair, {a} of {n}"), part_of(a, n)) } else if a <= n + parts { (format!("Looking through {} hairs and beards", number(parts)), part_of(a - n, parts)) } else { let a = a - n - parts; (format!("Finding looks, {a} of {n}"), part_of(a, n)) } };
            let mut ideas = vec![]; for _ in 0..12 { ideas = stock.ideas(&c.game, &c.cache, &c.store, &keys, &now, &wish, &turn, &|a, b| w.tick(ctx, a, b, words)); if one.is_none() { break }; if !ideas.iter().any(|i| i.none.is_none() && shown.iter().any(|s| same_look(s, &i.look))) { break; } for k in &like { *turn.entry(*k).or_default() += 1; } } // another one has to be one that was not there yet
            (who, ideas, turn)
        }, move |a, _, _, (who, ideas, turn): (Vec<(Key, u32)>, Vec<Idea>, HashMap<Key, u32>)| { let db = &a.core.as_ref().unwrap().game.db; let g = a.group.as_mut().unwrap(); if one.is_none() { g.work = None; } let mut ideas: HashMap<Key, Idea> = ideas.into_iter().map(|i| (i.key, i)).collect();
            for (k, run) in who { let Some(r) = g.row(k).filter(|r| r.run == run) else { continue }; r.waiting = false; let i = ideas.remove(&k).unwrap_or_else(|| Idea { key: k, look: r.now.clone(), none: Some("Nothing fitting found".into()) }); let mut look = i.look; save::tidy(&mut look);
                r.turn = turn.get(&k).copied().unwrap_or(r.turn); if r.shown.len() > 60 { r.shown.clear(); } r.shown.push(look.clone()); r.set(Some(look), i.none, db); } });
    }
    fn group_another(&mut self, k: Key) { let Some(g) = &mut self.group else { return }; if g.work.is_some() { return; } g.remember(); for k in g.alike(k) { if let Some(r) = g.row(k) { r.turn += 1; r.skip = false; r.keep = false; r.hand = false; } } self.group_find(Some(k)); }
    fn group_back_a_step(&mut self) {
        let db = &self.core.as_ref().unwrap().game.db; let Some(g) = &mut self.group else { return }; let Some(s) = g.undo.pop() else { return }; g.stop(); g.seed = s.seed; g.opts = s.opts; *LAST.lock().unwrap() = Some(g.opts.clone()); g.changed = None;
        for w in s.rows { let Some(r) = g.rows.iter_mut().find(|r| r.key == w.key) else { continue }; r.set(w.look, w.none, db); r.skip = w.skip; r.keep = w.keep; r.hand = w.hand; r.turn = w.turn; r.run += 1; r.waiting = false; }
        self.group_missing();
    }
    /// People who came on the screen without a look yet.
    fn group_missing(&mut self) { let Some(g) = &mut self.group else { return }; let v = g.shown(); if !v.contains(&g.sel) { g.sel = v.first().copied().unwrap_or(0); g.follow = true; } if g.work.is_none() && v.iter().any(|i| g.rows[*i].look.is_none() && !g.rows[*i].waiting) { let lock: Vec<usize> = v.iter().copied().filter(|i| g.rows[*i].look.is_some() && !g.rows[*i].keep).collect(); for i in &lock { g.rows[*i].keep = true; } self.group_find(None); let g = self.group.as_mut().unwrap(); for i in lock { g.rows[i].keep = false; } } }
    /// Free everything on the graphics card.
    fn group_free(&mut self, gl: &glow::Context, g: &mut Group) {
        use glow::HasContext; g.stop(); g.aim.fetch_add(1, Relaxed); g.wanted.lock().unwrap().clear(); g.ready.clear(); for r in &mut g.rows { for p in &mut r.pics { if let Some((_, t)) = p.take() { unsafe { gl.delete_texture(t) } } } r.have = None; r.asked = None; r.waiting = false; }
        if let Some(b) = g.big.take() { for d in b.drawn { self.r.free(gl, d); } } g.big_asked = None; g.drawn = None; for t in &mut g.targets { if let Some((t, _)) = t.take() { self.r.free_target(gl, &t, true); } }
    }
    /// Someone's picture in the list is no longer right.
    fn group_stale(&mut self, gl: &glow::Context, k: Key) { if let Some(Thumb::Ready(_, t)) = self.thumbs.remove(&k) { unsafe { use glow::HasContext; gl.delete_texture(t) } } }
    /// The person in the big preview: opened again when the look changed, else only their textures, which may have made room for others.
    fn group_leave(&mut self, gl: &glow::Context, changed: &HashSet<Key>) {
        let Some(k) = self.open.as_ref().map(|o| o.key) else { return }; if changed.contains(&k) { self.choose(k); return; }
        let c = self.core.clone().unwrap(); let o = self.open.as_ref().unwrap(); let r = &self.r; let mut f = read_files(&c.game.vfs, &o.head, |f| r.has(f, false)); f.extend(read_files(&c.game.vfs, &o.orig, |f| r.has(f, false))); self.r.add_files(gl, &f, false); self.whole_stale(gl); self.drawn_state = None;
    }
    fn group_close(&mut self, gl: &glow::Context) { if let Some(mut g) = self.group.take() { self.group_free(gl, &mut g); } self.group_leave(gl, &HashSet::new()); }
    /// Everyone's new look becomes a waiting change, like an edit made by hand.
    fn group_use(&mut self, gl: &glow::Context) {
        let c = self.core.clone().unwrap(); let Some(mut g) = self.group.take() else { return }; let who: Vec<usize> = g.shown().into_iter().filter(|i| g.rows[*i].used()).collect(); let mut keys = HashSet::new(); g.before.clear();
        { let s = c.saved.lock().unwrap(); let mut p = c.pending.lock().unwrap(); for i in &who { let r = &g.rows[*i]; let l = r.look.clone().unwrap(); g.before.push((r.key, p.get(&r.key).cloned())); keys.insert(r.key); if same_look(s.get(&r.key).unwrap_or(&r.base), &l) && !c.store.pick_moved(r.key) { p.remove(&r.key); } else { p.insert(r.key, l); } } }
        for i in who { let r = &mut g.rows[i]; self.group_stale(gl, r.key); if r.have == Some(r.ver) { if let Some((id, t)) = r.pics[1].take() { self.thumbs.insert(r.key, Thumb::Ready(id, t)); } } } // the picture is made already
        self.group_free(gl, &mut g); g.mode = Mode::Used; self.group = Some(g); self.dirty = true; self.message = None; self.group_leave(gl, &keys);
    }
    /// In the bar right after the looks were taken over, until they are saved. True when it was pressed.
    pub(super) fn group_undo(&mut self, ui: &mut Ui) -> bool {
        let Some(g) = self.group.as_ref().filter(|g| g.mode == Mode::Used) else { return false }; if self.saving.is_some() { return false; } let any = { let c = self.core.as_ref().unwrap(); let p = c.pending.lock().unwrap(); g.before.iter().any(|b| p.contains_key(&b.0)) }; if !any { self.group = None; return false; }
        ui.add(Button::new("Undo new looks").min_size(vec2(0.0, 32.0))).on_hover_text(format!("Takes back the new looks of {} and shows them again, so you can pick others", people(g.before.len()))).clicked()
    }
    /// Back to the moment before the looks were taken over.
    pub(super) fn group_revert(&mut self, gl: &glow::Context) {
        let c = self.core.clone().unwrap(); let Some(mut g) = self.group.take() else { return }; let before = std::mem::take(&mut g.before);
        { let mut p = c.pending.lock().unwrap(); for (k, b) in &before { let ours = g.rows.iter().find(|r| r.key == *k).and_then(|r| r.look.as_ref()); if p.get(k).zip(ours).is_some_and(|(a, b)| same_look(a, b)) { match b { Some(b) => { p.insert(*k, b.clone()); } None => { p.remove(k); } } } } }
        let mut moved = vec![]; for r in &mut g.rows { let mut seen = c.look(r.key).unwrap_or_else(|| r.base.clone()); save::tidy(&mut seen); let face = choose::face_in_use(&c, r.key) != r.face; if face { moved.push(r.key); } if face || !same_look(&seen, &r.now) { r.outside(&c, gl, seen); } } for s in &mut g.undo { s.rows.retain(|w| !moved.contains(&w.key)); } // changed again since then
        for (k, _) in &before { self.group_stale(gl, *k); } self.close_picker(gl); self.loading = None; if let Some(o) = self.open.take_if(|o| before.iter().any(|b| b.0 == o.key)) { self.r.free(gl, o.drawn); self.r.free(gl, o.orig_drawn); } g.mode = Mode::Grid; g.follow = true; self.group = Some(g); self.dirty = true;
    }
    /// The selected person in the normal editor, wearing the look from here.
    fn group_edit(&mut self, gl: &glow::Context) {
        let c = self.core.clone().unwrap(); let Some(mut g) = self.group.take() else { return }; let Some(r) = g.rows.get(g.sel) else { self.group = Some(g); return }; let (k, look) = (r.key, r.look.clone().filter(|_| r.none.is_none()).unwrap_or_else(|| r.now.clone()));
        { let mut p = c.pending.lock().unwrap(); g.before = vec![(k, p.get(&k).cloned())]; if same_look(&look, &r.now) { /* nothing to try on */ } else { p.insert(k, look); } }
        self.group_stale(gl, k); self.group_free(gl, &mut g); g.mode = Mode::Editor(k); self.group = Some(g); self.dirty = true; self.tab = Tab::Look; self.choose(k);
    }
    /// The way back, above the person in the editor.
    pub(super) fn group_return(&mut self, ui: &mut Ui, gl: &glow::Context, frame: &mut eframe::Frame) {
        if !self.group.as_ref().is_some_and(|g| g.editing()) { return; } self.group_quit(ui.ctx()); self.group_asks(ui.ctx(), None); ui.add_space(8.0); let w = ui.available_width(); let back = ui.add_enabled_ui(self.saving.is_none() && self.loading.is_none(), |ui| ui.add_sized([w, 32.0], main_button("Back to the group".into()))).inner.on_hover_text("Everything there is as you left it. What you change here is kept.").clicked(); if !back { return; }
        let c = self.core.clone().unwrap(); if let Some(b) = self.open.as_mut().and_then(|o| o.before.take()) { let o = self.open.as_mut().unwrap(); commit(o, b); self.keep(gl, frame); } self.close_picker(gl);
        let mut g = self.group.take().unwrap(); let Mode::Editor(k) = g.mode else { return }; let before = g.before.pop().and_then(|b| b.1); let db = &c.game.db; g.remember(); let mut changed = false; let mut moved = vec![];
        for r in &mut g.rows { let mut seen = c.look(r.key).unwrap_or_else(|| r.base.clone()); save::tidy(&mut seen);
            if choose::face_in_use(&c, r.key) != r.face { r.outside(&c, gl, seen); changed = true; moved.push(r.key); } // the choice of face is made, with what was changed on it
            else if r.key == k { let saved = c.saved.lock().unwrap().get(&k).is_some_and(|s| same_look(s, &seen)) && !c.pending.lock().unwrap().contains_key(&k) && !same_look(&seen, &r.now); // saved from the editor: that stays
                if !saved { let mut p = c.pending.lock().unwrap(); match &before { Some(b) => { p.insert(k, b.clone()); } None => { p.remove(&k); } } }
                if r.look.as_ref().is_none_or(|l| !same_look(l, &seen)) && !(r.none.is_some() && same_look(&seen, &r.now)) { changed = true; r.hand = true; r.skip = false; r.set(Some(seen), None, db); }
            } else if !same_look(&seen, &r.now) { r.outside(&c, gl, seen); changed = true; } } // someone else was changed there as well
        for s in &mut g.undo { s.rows.retain(|w| !moved.contains(&w.key)); } // older looks were for the other face
        if !changed { g.undo.pop(); } self.group_stale(gl, k); g.mode = Mode::Grid; g.follow = true; self.group = Some(g); self.dirty = true; if self.open.as_ref().is_some_and(|o| o.key == k) { let o = self.open.take().unwrap(); self.r.free(gl, o.drawn); self.r.free(gl, o.orig_drawn); }
    }
    // ---- pictures ----
    fn group_pictures(&mut self, gl: &glow::Context, frame: &mut eframe::Frame, visible: &[usize]) {
        let Some(g) = &mut self.group else { return }; g.frame += 1; let now = g.frame; for i in visible { g.rows[*i].seen = now; } *g.wanted.lock().unwrap() = visible.iter().map(|i| g.rows[*i].key).collect();
        // out of sight for the longest time: make room
        let mut have: Vec<(u64, usize)> = g.rows.iter().enumerate().filter(|(_, r)| r.pics.iter().any(|p| p.is_some())).map(|(i, r)| (r.seen, i)).collect(); if have.len() > PICTURED { have.sort(); let n = have.len() - PICTURED; for (s, i) in have.into_iter().take(n) { if s == now || i == g.sel { continue; } let r = &mut g.rows[i]; for p in &mut r.pics { if let Some((_, t)) = p.take() { unsafe { use glow::HasContext; gl.delete_texture(t) } } } r.have = None; r.asked = None; } }
        let mut jobs = vec![]; for i in visible.iter().rev() { let r = &mut g.rows[*i]; if r.asked == Some(r.ver) { continue; } r.asked = Some(r.ver); jobs.push((r.key, r.ver, r.pics[0].is_none().then(|| r.now.clone()), r.look.clone(), r.base.tints.clone())); }
        let wanted = g.wanted.clone(); let free = Arc::new(Work::default());
        for (k, ver, before, after, tints) in jobs { let wanted = wanted.clone();
            self.behind("group picture", &free, move |c, q, _, _| -> Option<Pair> { if !wanted.lock().unwrap().contains(&k) { return None; } let (g, a, st) = (&c.game, &c.cache, &c.store);
                Some(guard(|| { let deep = before.iter().chain(&after).any(|n| n.tints != tints); let o = scene::load(g, a, st, k, deep)?; let make = |n: Npc| { let h = scene::dress(g, a, &o, &n, None); let have = q.have.lock().unwrap().clone(); let mut f = read_files(&g.vfs, &h, |f| have.contains(&(f.to_string(), true))); shrink(&mut f); (Box::new(h), f) }; Some((before.map(make), after.map(make))) }).unwrap_or((None, None)))
            }, move |a, _, _, p| { let g = a.group.as_mut().unwrap(); match p { Some(p) => g.ready.push((k, ver, p)), None => if let Some(r) = g.row(k) { if r.asked == Some(ver) { r.asked = r.have; } } } }); }
        let t = Instant::now(); while t.elapsed().as_millis() < 9 { let Some((k, ver, (a, b))) = self.group.as_mut().and_then(|g| (!g.ready.is_empty()).then(|| g.ready.remove(0))) else { break }; if self.group.as_mut().unwrap().row(k).is_none_or(|r| r.ver < ver || r.have.is_some_and(|h| h >= ver) || (r.ver != ver && a.is_none())) { continue; }
            // one picture at a time, so that scrolling does not have to wait for both
            let (n, x, rest) = if a.is_some() { (0, a, b) } else { (1, b, None) }; let whole = rest.is_none(); if let Some((h, f)) = x { let t = self.little(gl, &h, &f, CARD_CAM, false); let id = frame.register_native_glow_texture(t); let r = self.group.as_mut().unwrap().row(k).unwrap(); if let Some((_, old)) = r.pics[n].replace((id, t)) { unsafe { use glow::HasContext; gl.delete_texture(old) } } }
            let g = self.group.as_mut().unwrap(); if whole { g.row(k).unwrap().have = Some(ver); } else { g.ready.insert(0, (k, ver, (None, rest))); } }
        if self.group.as_ref().is_some_and(|g| !g.ready.is_empty()) { self.ctx.request_repaint(); }
    }
    /// Load both heads of the selected person.
    fn group_big(&mut self) {
        let Some(g) = &mut self.group else { return }; let Some(r) = g.rows.get(g.sel) else { return }; let want = (r.key, r.ver); if g.big_asked == Some(want) || r.waiting { g.big_soon = None; return; } match g.big_soon { Some((k, t)) if k == want => if t.elapsed() < Duration::from_millis(140) { self.ctx.request_repaint_after(Duration::from_millis(40)); return; }, _ => { g.big_soon = Some((want, Instant::now())); self.ctx.request_repaint_after(Duration::from_millis(40)); return; } } g.big_soon = None; g.big_asked = Some(want); let (k, ver, now, look) = (r.key, r.ver, r.now.clone(), r.look.clone().unwrap_or_else(|| r.now.clone()));
        let (aim, mine) = (g.aim.clone(), g.aim.fetch_add(1, Relaxed) + 1); let free = Arc::new(Work::default());
        self.behind("large picture", &free, move |c, _, _, _| { if aim.load(Relaxed) != mine { return None; } let (g, a, st) = (&c.game, &c.cache, &c.store);
            guard(|| { let o = scene::load(g, a, st, k, true)?; let make = |n: &Npc| { let mut h = scene::dress(g, a, &o, n, None); scene::sharpen(g, a, &o, &mut h); h }; let (x, y) = (make(&now), make(&look)); let mut f = read_files(&g.vfs, &x, |_| false); let more = read_files(&g.vfs, &y, |n| f.contains_key(n)); f.extend(more); Some((x, y, f)) })
        }, move |a, gl, _, v| { let Some((x, y, f)) = v else { return }; if a.group.as_ref().unwrap().big_asked != Some((k, ver)) { return; } a.r.add_files(gl, &f, false); a.r.trim(gl, false, 160); let drawn = [a.r.upload(gl, &x), a.r.upload(gl, &y)]; let g = a.group.as_mut().unwrap(); g.drawn = None; if let Some(old) = g.big.replace(Big { key: k, ver, heads: [x, y], drawn }) { for d in old.drawn { a.r.free(gl, d); } } });
    }
    /// Before and after, large. Both turn together.
    fn group_pair(&mut self, ui: &mut Ui, gl: &glow::Context, frame: &mut eframe::Frame, height: f32) {
        let w = ui.available_width(); let (rect, r) = ui.allocate_exact_size(vec2(w, ((w - 2.0) / 2.0 / 0.8).min(height)), Sense::click_and_drag()); let hw = (rect.width() - 2.0) / 2.0; let light = self.light; let (rr, g) = (&mut self.r, self.group.as_mut().unwrap()); let Some(row) = g.rows.get(g.sel) else { return };
        if r.dragged() { let d = r.drag_delta(); g.cam_to.yaw -= d.x * 0.012; g.cam_to.pitch = (g.cam_to.pitch + d.y * 0.008).clamp(-1.2, 1.2); } if r.double_clicked() { g.cam_to = CARD_CAM; } if r.hovered() { let s = ui.input(|i| i.smooth_scroll_delta().y); if s != 0.0 { g.cam_to.dist = (g.cam_to.dist * (1.0 - s * 0.0015)).clamp(18.0, 90.0); } }
        let m = |a: f32, b: f32| if (a - b).abs() < 1e-3 { b } else { a + (b - a) * 0.3 }; let t = g.cam_to; g.cam = Camera { yaw: m(g.cam.yaw, t.yaw), pitch: m(g.cam.pitch, t.pitch), dist: m(g.cam.dist, t.dist), pan: t.pan }; if g.cam != t { ui.ctx().request_repaint(); }
        let ppp = ui.ctx().pixels_per_point(); let (pw, ph) = (((hw * ppp) as i32).max(16), ((rect.height() * ppp) as i32).max(16)); let dim = row.skip || !row.new;
        let halves = [Rect::from_min_size(rect.min, vec2(hw, rect.height())), Rect::from_min_max(pos2(rect.right() - hw, rect.top()), rect.max)];
        if let Some(b) = g.big.as_ref().filter(|b| b.key == row.key) {
            for t in &mut g.targets { if t.as_ref().is_none_or(|t| t.0.w != pw || t.0.h != ph) { if let Some((t, _)) = t.take() { rr.free_target(gl, &t, true); } let n = rr.target(gl, pw, ph); let id = frame.register_native_glow_texture(n.tex); *t = Some((n, id)); g.drawn = None; } }
            let st = (g.cam, light, pw, ph, b.key, b.ver); if g.drawn != Some(st) { for i in 0..2 { rr.draw(gl, &b.heads[i], &b.drawn[i], &g.targets[i].as_ref().unwrap().0, g.cam, light, false); } g.drawn = Some(st); }
            for i in 0..2 { let c = if i == 1 { CornerRadius { nw: 0, sw: 0, ne: 6, se: 6 } } else { CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 } }; ui.painter().add(epaint::RectShape::filled(halves[i], c, if i == 1 && dim { Color32::from_white_alpha(80) } else { Color32::WHITE }).with_texture(g.targets[i].as_ref().unwrap().1, Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0)))); }
        } else { for i in 0..2 { half(ui.painter(), halves[i], i == 1, row.pics[i].as_ref().map(|p| p.0).or_else(|| match self.thumbs.get(&row.key) { Some(Thumb::Ready(t, _)) if i == 0 => Some(*t), _ => None }), i == 1 && dim); } } // the small pictures until it is loaded
        for (i, t) in ["Before", "After"].iter().enumerate() { ui.painter().text(halves[i].left_top() + vec2(9.0, 8.0), Align2::LEFT_TOP, t, FontId::proportional(12.0), TEXT); }
        r.on_hover_cursor(CursorIcon::Grab);
    }
    /// The right panel.
    pub(super) fn group_side(&mut self, ui: &mut Ui, gl: &glow::Context, frame: &mut eframe::Frame) {
        self.tend_favorites(ui.ctx()); if let Some(g) = &mut self.group { g.popup = Popup::is_any_open(ui.ctx()); } let c = self.core.clone().unwrap(); let (mut take, mut cancel, mut another, mut edit) = (false, false, false, false); let old = self.group.as_ref().unwrap().opts.clone(); let stars = self.fav.parts().len();
        Panel::right("group").resizable(true).default_size((ui.ctx().content_rect().width() * 0.28).clamp(332.0, 440.0)).size_range(320.0..=620.0).frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(16, 6))).show(ui, |ui| {
            let n = { let g = self.group.as_ref().unwrap(); g.shown().iter().filter(|i| g.rows[**i].used()).count() }; let idle = self.saving.is_none();
            Panel::bottom("group end").resizable(false).show_separator_line(false).frame(Frame::new().inner_margin(Margin { left: 0, right: 0, top: 10, bottom: 8 })).show(ui, |ui| ui.horizontal(|ui| { cancel = ui.add(Button::new("Cancel").min_size(vec2(0.0, 36.0))).on_hover_text("Leaves everyone as they were").clicked();
                let busy = self.group.as_ref().unwrap().work.is_some(); take = ui.add_enabled(n > 0 && idle && !busy, main_button(format!("Use these looks ({n})")).min_size(vec2(ui.available_width(), 36.0))).on_hover_text("Puts the new looks on. Nothing is saved until you press Save.").clicked(); }));
            CentralPanel::default().frame(Frame::new()).show(ui, |ui| { let tall = ui.available_height();
                let g = self.group.as_ref().unwrap(); if let Some(r) = g.rows.get(g.sel).filter(|_| !g.shown().is_empty()) { let p = &c.people[r.person]; ui.add_space(8.0); ui.add(Label::new(RichText::new(&p.name).font(display(24.0)).color(Color32::WHITE)).truncate()); ui.label(RichText::new(format!("{} {}", p.race, if p.female { "woman" } else { "man" })).color(MUTED)); ui.add_space(2.0);
                    self.group_pair(ui, gl, frame, tall * 0.42); let g = self.group.as_mut().unwrap(); let i = g.sel; let free = g.work.is_none(); let (skip, keep, new, waiting) = { let r = &g.rows[i]; (r.skip, r.locked(), r.new, r.waiting) };
                    let tight = ui.available_width() < 340.0; ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(if tight { 4.0 } else { 6.0 }, 6.0); ui.spacing_mut().button_padding.x = if tight { 6.0 } else { 11.0 }; let on = |b: Button<'static>, x: bool| if x { b.fill(ON) } else { b };
                        if ui.add_enabled(new && !waiting, on(Button::new("Skip"), skip)).on_hover_text("This person stays as they are (Space)").clicked() { g.remember(); g.rows[i].skip = !skip; }
                        if ui.add_enabled(free && !waiting, Button::new("Another one")).on_hover_text("Another suggestion for this person (A)").clicked() { another = true; }
                        if ui.add_enabled(new && !waiting, on(Button::new("Keep"), keep)).on_hover_text("This look stays when you ask for new suggestions for everyone (K)").clicked() { g.remember(); let r = &mut g.rows[i]; r.keep = !keep; r.hand &= !keep; }
                        edit = ui.add_enabled(free && !waiting && idle, Button::new("Edit by hand")).on_hover_text("Opens this look in the editor. You come back here when you are done (E)").clicked(); });
                    let below = ui.cursor().top(); let r = &g.rows[i]; let db = &c.game.db; if let Some(w) = &r.none { ui.add(Label::new(RichText::new(format!("{}.", w.trim_end_matches('.'))).size(13.0).color(MUTED)).wrap()); } else if let Some(l) = &r.look { Grid::new("group facts").num_columns(2).min_row_height(18.0).spacing([14.0, 4.0]).show(ui, |ui| { ui.spacing_mut().interact_size.y = 18.0; let mut row = |a: &str, b: String| { ui.label(RichText::new(a).size(12.5).color(MUTED)); ui.add(Label::new(RichText::new(b).size(12.5)).truncate()); ui.end_row(); };
                        for (k, t) in [(3, "Hair"), (4, "Beard"), (6, "Brows")] { let (a, b) = (part(db, &r.now, k), part(db, l, k)); if a.as_ref().map(|h| h.key) != b.as_ref().map(|h| h.key) { row(t, b.map(|h| { let m = origin(&c.game, &db.plugins[h.key.plugin as usize].name); format!("{} from {m}", part_name(&h)) }).unwrap_or("None".into())); } } if r.now.hair_color != l.hair_color { row("Hair color", "Changed".into()); } if new_face(&r.now, l) { row("Face", "New shape and skin".into()); } }); }
                    let used = ui.cursor().top() - below; let g = self.group.as_mut().unwrap(); g.facts = g.facts.max(used); ui.add_space(g.facts - used + 6.0); } // the options below stay put from one person to the next
                let g = self.group.as_mut().unwrap(); ScrollArea::vertical().id_salt("group options").auto_shrink(false).show(ui, |ui| { ui.set_max_width(ui.available_width() - 10.0); let o = &mut g.opts;
                    section(ui, "What may change", false, true, |ui| { ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(4.0, 4.0); for (v, t, h) in [(&mut o.hair, "Hair", ""), (&mut o.beard, "Beard", ""), (&mut o.brows, "Brows", ""), (&mut o.face, "Face", "Face shape and skin, only for people whose face no mod has changed yet")] { ui.scope(|ui| if chip(ui, *v, t) { *v = !*v; }).response.on_hover_text_if(h); } }); });
                    section(ui, "Where it comes from", false, true, |ui| { let used = [o.hair, o.beard, o.brows]; let had = o.mods[0].clone();
                        for (i, (_, name)) in KINDS.iter().enumerate() { ui.horizontal(|ui| { let (l, _) = ui.allocate_exact_size(vec2(44.0, 30.0), Sense::hover()); ui.painter().text(l.left_center(), Align2::LEFT_CENTER, *name, FontId::proportional(14.0), if used[i] { TEXT } else { Color32::from_rgb(96, 104, 110) }); ui.add_enabled_ui(used[i], |ui| mod_list(ui, name, i, &mut o.mods[i], &g.mods)); }); }
                        // ticking a mod that has nothing but moving hair says that moving hair is wanted
                        for m in o.mods[0].difference(&had) { if *g.moving.entry(m.clone()).or_insert_with(|| all_move(&c, &g.mods, m)) { o.physics = true; } } ui.add_space(4.0);
                        option(ui, &mut o.stars, stars > 0, "Only my favorites", if stars > 0 { "Only what you starred in the menus" } else { "Nothing starred yet. Star hairs, beards and brows in their menus." });
                        option(ui, &mut o.physics, true, "Hair that moves", "Needs a physics mod such as FSMP. A town full of it can slow the game down."); });
                    section(ui, "Who", false, true, |ui| { option(ui, &mut o.leave, true, "Leave out people I already changed", "Also those whose changes are not saved yet"); }); });
            });
        });
        let g = self.group.as_mut().unwrap(); if g.opts != old && g.opened { let new = std::mem::replace(&mut g.opts, old.clone()); if g.changed.is_none() { g.remember(); } g.opts = new.clone(); if new.leave != old.leave && (Options { leave: old.leave, ..new.clone() }) == old { *LAST.lock().unwrap() = Some(new); self.group_missing(); } else { g.changed = Some(Instant::now()); } }
        if another { let k = self.group.as_ref().map(|g| g.rows[g.sel].key).unwrap(); self.group_another(k); } if edit { self.group_edit(gl); } else if take { self.group_use(gl); } else if cancel { self.group_cancel(gl); }
    }
    fn group_cancel(&mut self, gl: &glow::Context) { let Some(g) = &mut self.group else { return }; if g.picked() > 0 { g.asking = true; } else { self.group_close(gl); } }
    /// The middle.
    pub(super) fn group_view(&mut self, ui: &mut Ui, gl: &glow::Context, frame: &mut eframe::Frame) {
        if !self.group.as_ref().is_some_and(|g| g.grid()) { return; } let c = self.core.clone().unwrap(); let mut visible = vec![]; let (mut again, mut undo, mut retry) = (false, false, false); let mut another = None; let mut toggle = None;
        if let Some(t) = self.group.as_ref().and_then(|g| g.changed) { if t.elapsed() >= Duration::from_millis(500) { self.group.as_mut().unwrap().changed = None; self.group_find(None); } else { ui.ctx().request_repaint_after(Duration::from_millis(100)); } }
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin { left: 16, right: 10, top: 6, bottom: 0 })).show(ui, |ui| {
            let thumbs = &self.thumbs; let g = self.group.as_mut().unwrap(); let shown = g.shown(); let n = shown.iter().filter(|i| g.rows[**i].used()).count(); ui.add_space(8.0);
            ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.add_space(6.0); let idle = g.opened && g.work.is_none();
                again = ui.add_enabled(idle && !shown.is_empty(), Button::new("New suggestions for everyone")).on_hover_text("Looks you kept or changed by hand stay").clicked(); undo = ui.add_enabled(!g.undo.is_empty(), Button::new("Undo")).on_hover_text("One step back (Ctrl+Z)").clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(&g.title).font(display(22.0)).color(Color32::WHITE)).truncate())); }));
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 24.0), Sense::hover()); let p = ui.painter();
            if let Some(w) = &g.work { let (t, part) = w.at.lock().unwrap().clone(); let x = p.text(rect.left_center(), Align2::LEFT_CENTER, t, FontId::proportional(13.0), TEXT).right(); let (l, y) = (rect.left().max(x + 14.0).max(rect.left() + 260.0), rect.center().y); if rect.right() > l { p.line_segment([pos2(l, y), pos2(rect.right(), y)], Stroke::new(3.0, LINE)); if part > 0.0 { p.line_segment([pos2(l, y), pos2(l + (rect.right() - l) * part.clamp(0.01, 1.0), y)], Stroke::new(3.0, ICE)); } } ui.ctx().request_repaint_after(Duration::from_millis(100)); }
            else if g.failed { p.text(rect.left_center(), Align2::LEFT_CENTER, "Something went wrong. Details are in NPC Studio log.txt.", FontId::proportional(13.0), WARN); retry = word(ui, Id::unique("group retry"), rect.right_center(), "Try again", 13.0, "").1; }
            else { let mut out = vec![]; let m = if g.opts.leave { g.rows.iter().filter(|r| r.mine).count() } else { 0 }; if m > 0 { out.push(format!("{m} you already changed")); } if g.children > 0 { out.push(if g.children == 1 { "1 child".into() } else { format!("{} children", g.children) }); } if g.faceless > 0 { out.push(format!("{} without a face", g.faceless)); }
                let t = if shown.is_empty() { String::new() } else if n == shown.len() { format!("{} with a new look", people(n)) } else { format!("{n} of {} people get a new look", shown.len()) }; let t = if out.is_empty() { t } else { format!("{t}{}Left out: {}", if t.is_empty() { "" } else { "     " }, out.join(", ")) }; let gl = cut(p, &t, FontId::proportional(13.0), MUTED, rect.width()); p.galley(pos2(rect.left(), rect.center().y - gl.size().y / 2.0), gl, MUTED); }
            ui.add_space(4.0); if g.opened && shown.is_empty() { ui.add_space(20.0); ui.label(if g.rows.is_empty() { "Nobody here has a face to show." } else { "You already changed everyone here. To give them new looks anyway, clear “Leave out people I already changed” on the right." }); return; } if shown.is_empty() { return; }
            // two pictures and two lines for each person
            let gap = vec2(14.0, 12.0); ui.spacing_mut().item_spacing = gap; let room = ui.available_width() - 14.0; let cols = ((room + gap.x) / (240.0 + gap.x)).floor().max(1.0) as usize; let w = (room - gap.x * (cols - 1) as f32) / cols as f32; let ph = (((w - 2.0) / 2.0) / 0.8).round().min(280.0); let cell = vec2(w, ph + 42.0); let rows = shown.len().div_ceil(cols); let page = (ui.available_height() / (cell.y + gap.y)).floor().max(1.0) as i32;
            let mut at = shown.iter().position(|i| *i == g.sel).unwrap_or(0); let free = self.saving.is_none() && !g.asking && !self.closing && !ui.ctx().egui_wants_keyboard_input() && !g.popup;
            if free { let step = ui.input_mut(|i| { let mut k = |k: Key_| i.count_and_consume_key(Modifiers::NONE, k) as i32; k(Key_::ArrowRight) - k(Key_::ArrowLeft) + cols as i32 * (k(Key_::ArrowDown) - k(Key_::ArrowUp) + page * (k(Key_::PageDown) - k(Key_::PageUp))) + 9999 * (k(Key_::End) - k(Key_::Home)) }); if step != 0 { let to = (at as i32 + step).clamp(0, shown.len() as i32 - 1); at = to as usize; g.sel = shown[at]; g.follow = true; } }
            let mut area = ScrollArea::vertical().auto_shrink(false).id_salt("group grid"); if std::mem::take(&mut g.follow) { let top = (at / cols) as f32 * (cell.y + gap.y); let y = g.scroll.min(top).max(top + cell.y - ui.available_height()).max(0.0); if y != g.scroll { area = area.vertical_scroll_offset(y); } }
            let out = area.show_rows(ui, cell.y, rows, |ui, range| for y in range { ui.horizontal(|ui| for j in y * cols..((y + 1) * cols).min(shown.len()) { let i = shown[j]; let r = &g.rows[i]; let (rect, q) = ui.allocate_exact_size(cell, Sense::click()); if ui.is_rect_visible(rect) { visible.push(i); } let pr = Rect::from_min_size(rect.min, vec2(w, ph)); let hw = (w - 2.0) / 2.0; let after = Rect::from_min_max(pos2(pr.right() - hw, pr.top()), pr.max); let p = ui.painter(); let on = g.sel == i;
                half(p, Rect::from_min_size(pr.min, vec2(hw, ph)), false, r.pics[0].as_ref().map(|t| t.0).or_else(|| match thumbs.get(&r.key) { Some(Thumb::Ready(t, _)) => Some(*t), _ => None }), false); half(p, after, true, r.pics[1].as_ref().map(|t| t.0), r.skip || r.waiting || !r.new);
                let hot = ui.rect_contains_pointer(rect); if on { p.rect_stroke(pr, 6.0, Stroke::new(2.0, ICE), StrokeKind::Inside); } else if hot { p.rect_stroke(pr, 6.0, Stroke::new(1.0, MUTED), StrokeKind::Inside); }
                let can = r.new && !r.waiting; if can && tick(ui, q.id.with("tick"), after, !r.skip) { toggle = Some(i); }
                let col = if r.skip { MUTED } else if on { Color32::WHITE } else { TEXT }; let t = cut(p, &c.people[r.person].name, if on { bold(13.0) } else { FontId::proportional(13.0) }, col, w - 4.0); p.galley(pos2(rect.left() + 2.0, pr.bottom() + 4.0), t, TEXT); let line = pr.bottom() + 31.0;
                let end = if (on || hot) && g.work.is_none() && !r.waiting && g.opened { let (x, hit) = word(ui, q.id.with("another"), pos2(rect.right() - 2.0, line), "Another one", 12.0, ""); if hit { another = Some(r.key); } x - 10.0 } else { rect.right() - 2.0 };
                let s = if r.waiting { "Finding a look".into() } else if let Some(n) = &r.none { n.trim_end_matches('.').to_string() } else if r.skip { "Skipped".into() } else if r.hand { if r.new { format!("Changed by you: {}", r.news) } else { "Changed by you".into() } } else if r.keep { format!("Kept: {}", r.news) } else { r.news.clone() }; let t = cut(p, &s, FontId::proportional(12.0), MUTED, end - rect.left() - 2.0); p.galley(pos2(rect.left() + 2.0, line - t.size().y / 2.0), t, MUTED);
                if q.clicked() || another == Some(r.key) || toggle == Some(i) { g.sel = i; } }); }); g.scroll = out.state.clamped_offset().y;
            if free { let i = g.sel; let (k, can) = { let r = &g.rows[i]; (r.key, r.new && !r.waiting) }; let idle = g.work.is_none() && !g.rows[i].waiting; let hit = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k)); if hit(Key_::Space) && can { toggle = Some(i); } if hit(Key_::A) && idle { another = Some(k); } if hit(Key_::K) && can { g.remember(); let r = &mut g.rows[i]; let l = r.locked(); r.keep = !l; r.hand &= !l; } }
        });
        if let Some(i) = toggle { let g = self.group.as_mut().unwrap(); g.remember(); g.rows[i].skip = !g.rows[i].skip; } if let Some(k) = another { self.group_another(k); }
        self.group_pictures(gl, frame, &visible); self.group_big(); let g = self.group.as_mut().unwrap(); if again { g.remember(); g.seed = g.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); self.group_find(None); } if retry { if self.group.as_ref().is_some_and(|g| !g.opened) { self.group_start(); } else { self.group_find(None); } }
        self.group_quit(ui.ctx());
        let asking = self.group.as_ref().is_some_and(|g| g.asking); let free = self.saving.is_none() && !self.closing && !ui.ctx().egui_wants_keyboard_input() && self.group.as_ref().is_some_and(|g| !g.popup);
        if free && !asking { let (z, e, x) = ui.input_mut(|i| (i.consume_key(Modifiers::COMMAND, Key_::Z), i.consume_key(Modifiers::NONE, Key_::E), i.consume_key(Modifiers::NONE, Key_::Escape))); if z || undo { self.group_back_a_step(); } if e && self.group.as_ref().is_some_and(|g| g.work.is_none() && g.rows.get(g.sel).is_some_and(|r| !r.waiting)) { self.group_edit(gl); } else if x { self.group_cancel(gl); } } else if undo { self.group_back_a_step(); }
        self.group_asks(ui.ctx(), Some(gl));
    }
    /// The window is about to close while looks are picked that are not in use yet: ask first. With changes waiting, the window asks about those.
    pub(super) fn group_quit(&mut self, ctx: &Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.saving.is_some() || !self.core.as_ref().is_some_and(|c| c.pending.lock().unwrap().is_empty()) { return; } let Some(g) = self.group.as_mut().filter(|g| (g.grid() || g.editing()) && g.picked() > 0) else { return }; ctx.send_viewport_cmd(ViewportCommand::CancelClose); g.ask_to_quit();
    }
    /// The question itself. Without `gl` it is only ever about leaving the program.
    pub(super) fn group_asks(&mut self, ctx: &Context, gl: Option<&glow::Context>) {
        let Some(n) = self.group.as_ref().filter(|g| g.asking).map(|g| g.picked()) else { return }; let (mut stay, mut go) = (false, false);
        Modal::new(Id::unique("leave group")).frame(Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(8).inner_margin(20)).show(ctx, |ui| { ui.set_width(380.0); ui.label(RichText::new("Leave without using these looks?").font(display(19.0)).color(Color32::WHITE)); ui.label(format!("What you picked in the group for {} will be lost.", people(n))); ui.add_space(10.0); ui.horizontal(|ui| { stay = ui.add(main_button("Stay here".into())).clicked(); go = ui.button("Leave").clicked(); }); });
        if ctx.input(|i| i.key_pressed(Key_::Escape)) { stay = true; } if go { if self.group.as_ref().is_some_and(|g| g.quit) { std::process::exit(0); } if let Some(gl) = gl { self.group_close(gl); } } else if stay { if let Some(g) = &mut self.group { g.asking = false; g.quit = false; } }
    }
}
trait Hint { fn on_hover_text_if(self, t: &str); }
impl Hint for Response { fn on_hover_text_if(self, t: &str) { if !t.is_empty() { self.on_hover_text(t); } } }
