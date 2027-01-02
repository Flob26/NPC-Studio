//! The whole person in the big preview, with what they wear.
use super::*;
use npcstudio::outfit::{self, Body, Thing};

/// What a body depends on: race, skin and weight. The outfit is the same as long as the person is.
#[derive(PartialEq, Clone, Copy)] struct Of { race: Key, skin: Key, weight: u32, /// clothes that were picked
    wear: u64 }
impl Of { fn new(h: &Head) -> Of { use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher}; Of { race: h.race.key, skin: h.npc.skin, weight: h.npc.weight.to_bits(), wear: BuildHasherDefault::<DefaultHasher>::default().hash_one(&h.npc.wear) } } /// it can stand in for the other until that is read
    fn near(&self, o: &Of) -> bool { (self.race, self.skin) == (o.race, o.skin) } }
/// The head with the body under it, as it is on the graphics card. `state`: before the changes, without headgear, and whose body.
struct Made { state: (bool, bool, Of), /// so many of the pieces are the head
    n: usize, head: Head, drawn: Drawn, /// where the feet are, and the shape of the picture the camera was set for
    low: f32, wide: f32 }
/// The mods behind the things on a person: of the shape and of the textures of each, and who gives the outfit.
#[derive(Clone)] pub(super) struct Origins { things: Vec<Thing>, pub of: Vec<(Option<String>, Option<String>)>, pub by: Option<String> }
#[derive(Default)]
pub struct Whole { pub on: bool, /// the Outfit tab is open, which needs the body too
    pub listed: bool, pub no_hat: bool, origins: Option<Origins>, mods_asked: bool, /// goes up when someone else is opened, or the same person again
    visit: u64, /// the body with the changes and the one before them
    bodies: [Option<(Of, Arc<Body>)>; 2], /// one is being read
    asked: bool, made: Option<Made>, /// the whole person is on screen, with a camera of their own
    showing: bool, cam: Camera, cam_to: Camera, /// where that camera goes back to
    rest: Camera }
#[derive(PartialEq, Clone, Copy)] pub enum View { Head, Waiting, Whole }
/// So far away the user can go, and farther where a narrow picture needs it.
const FARTHEST: f32 = 700.0;
/// Free space under the feet, where the buttons are.
const UNDER: f32 = 9.0;
/// The camera that has a person of this height in the picture; `low` is where the feet are, as seen from the head.
fn fit(low: f32, wide: f32) -> Camera { const TOP: f32 = 11.0; let low = low - UNDER; let tall = (TOP - low).max(40.0); Camera { dist: (tall * 0.5 / 13f32.to_radians().tan() * 1.12 * (0.62 / wide.max(0.1)).max(1.0)), pan: [0.0, (TOP + low) / 2.0 - 0.8], ..Default::default() } }
impl Whole {
    pub fn new(on: bool) -> Whole { Whole { on, ..Default::default() } }
    fn body(&self, before: bool) -> Option<Arc<Body>> { let i = before as usize; self.bodies[i].as_ref().or(self.bodies[1 - i].as_ref()).map(|b| b.1.clone()) }
    /// Take in someone who is this high. The camera stays where the user put it. `now`: without gliding there, as when the window changes its size.
    fn frame(&mut self, low: f32, wide: f32, now: bool) {
        let to = fit(low, wide); if self.rest == Camera::default() { self.cam = to; self.cam_to = to; } else if (self.cam_to.dist, self.cam_to.pan) == (self.rest.dist, self.rest.pan) { for c in [Some(&mut self.cam_to), Some(&mut self.cam).filter(|_| now)].into_iter().flatten() { c.dist = to.dist; c.pan = to.pan; } } self.rest = to;
    }
    /// The body of this very head, clothes included.
    pub fn body_of(&self, h: &Head) -> Option<&Body> { let of = Of::new(h); self.bodies.iter().flatten().find(|b| b.0 == of).map(|b| &*b.1) }
    pub fn busy(&self) -> bool { (self.on || self.listed) && self.asked || self.listed && self.mods_asked }
}
impl App {
    /// The camera of the big preview, where it is going, where it goes back to and how far away it can be.
    pub(super) fn aim(&mut self) -> (&mut Camera, &mut Camera, Camera, f32) { let w = &mut self.whole; if w.showing && self.choose.is_none() { (&mut w.cam, &mut w.cam_to, w.rest, FARTHEST.max(w.rest.dist)) } else { (&mut self.cam, &mut self.cam_to, Camera::default(), 120.0) } }
    /// The textures may have made room for others.
    pub(super) fn whole_stale(&mut self, gl: &glow::Context) { if let Some(m) = self.whole.made.take() { self.r.free(gl, m.drawn); self.drawn_state = None; } }
    /// The face changed. The body under it stays on the graphics card; `same`: the pieces of the head are the same ones, only moved.
    pub(super) fn whole_face(&mut self, gl: &glow::Context, same: bool) {
        let w = &mut self.whole; let (Some(m), Some(o)) = (w.made.as_mut().filter(|m| !m.state.0), &self.open) else { return }; let Some(b) = w.bodies[0].as_ref().filter(|b| b.0 == m.state.2) else { self.whole_stale(gl); return };
        match b.1.face(&mut m.head, m.n, &o.head, !m.state.1) { Some(n) => { if same && n == m.n { self.r.update_some(gl, &m.head, &m.drawn, n); } else { self.r.swap(gl, &m.head, &mut m.drawn, m.n, n); } m.n = n; } None => self.whole_stale(gl) }
    }
    /// Someone else is open now, or the same person with another face.
    pub(super) fn whole_left(&mut self, gl: &glow::Context) { self.whole_stale(gl); let w = &mut self.whole; w.visit += 1; w.bodies = [None, None]; w.asked = false; w.origins = None; w.mods_asked = false; }
    /// Get the whole person ready, if that is wanted. The body is read in the background.
    pub(super) fn whole_view(&mut self, gl: &glow::Context, wide: f32) -> View {
        self.whole_mods(); let v = self.whole_made(gl, wide); if v != View::Waiting && self.whole.showing != (v == View::Whole) { self.whole.showing = v == View::Whole; self.drawn_state = None; } v
    }
    fn whole_made(&mut self, gl: &glow::Context, wide: f32) -> View {
        let (Some(c), Some(o)) = (self.core.clone(), &self.open) else { return View::Head }; let w = &mut self.whole; if !w.on && !w.listed { return View::Head; } let i = self.compare as usize; let h = if self.compare { &*o.orig } else { &o.head }; let of = Of::new(h);
        if w.bodies[i].as_ref().is_none_or(|b| b.0 != of) {
            // the other one may be the same, and one of another weight is shown until this one is read
            let near = |f: &dyn Fn(&Of) -> bool| [i, 1 - i].into_iter().filter_map(|i| w.bodies[i].clone()).find(|b| f(&b.0)); let have = near(&|b| *b == of).or_else(|| near(&|b| b.near(&of))); w.bodies[i] = have.clone();
            if have.as_ref().is_none_or(|b| b.0 != of) && !w.asked { w.asked = true; let (visit, n, r, new) = (w.visit, h.npc.clone(), h.race.clone(), have.as_ref().is_none_or(|b| b.0.wear != of.wear));
                self.push(Job::Task("body", Box::new(move |c, _| { let v = guard(|| { let b = outfit::body(&c.game, &c.cache, &c.store, &n, &r); let f = if new { b.files(&c.game) } else { Default::default() }; if new { for x in &b.notes { log(&format!("body of {}: {x}", n.edid)); } } Some((b, f)) });
                    Box::new(move |a: &mut App, gl: &glow::Context, _: &mut eframe::Frame| { if a.whole.visit != visit { return; } a.whole.asked = false; let (b, f) = v.unwrap_or_default(); a.r.add_files(gl, &f, false); a.whole.bodies[i] = Some((of, Arc::new(b))); }) }))); }
            if have.is_none() { return if self.whole.on { View::Waiting } else { View::Head }; } }
        if !self.whole.on { return View::Head; }
        let w = &mut self.whole; let (of, b) = w.bodies[i].clone().unwrap(); let state = (self.compare, w.no_hat, of);
        if let Some(m) = w.made.as_mut().filter(|m| m.state == state) { if m.wide != wide { m.wide = wide; let low = m.low; w.frame(low, wide, true); self.drawn_state = None; } return View::Whole; }
        let Some(head) = b.under(h, !w.no_hat) else { return View::Head }; let n = b.head(h, !w.no_hat).map_or(0, |h| h.pieces.len()); let r = &self.r; let f = read_files(&c.game.vfs, &head, |f| r.has(f, false)); self.r.add_files(gl, &f, false);
        let mut drawn = self.r.upload(gl, &head); drawn.whole = true; if let Some(m) = w.made.take() { self.r.free(gl, m.drawn); } self.drawn_state = None;
        let low = outfit::low(&head); w.frame(low, wide, false); if w.cam != w.cam_to { self.ctx.request_repaint(); } w.made = Some(Made { state, n, head, drawn, low, wide }); View::Whole
    }
    /// Draw what the big preview shows.
    pub(super) fn whole_draw(&mut self, gl: &glow::Context, t: &Target) {
        if let Some(m) = self.whole.made.as_ref().filter(|_| self.whole.showing) { self.r.draw(gl, &m.head, &m.drawn, t, self.whole.cam, self.light, false); return; }
        // until the body is there, the head is already in its place
        let cam = if self.whole.showing { self.whole.cam } else { self.cam }; let Some(o) = &self.open else { return }; let (h, d) = if self.compare { (&*o.orig, &o.orig_drawn) } else { (&o.head, &o.drawn) }; self.r.draw(gl, h, d, t, cam, self.light, false);
    }
    /// Look for the mods behind what they wear. Changing the face does not change them, another skin does.
    fn whole_mods(&mut self) {
        let before = self.compare; let w = &mut self.whole; let (Some(c), Some(b)) = (self.core.clone(), w.body(before).filter(|_| w.listed && !w.mods_asked)) else { return }; if w.origins.as_ref().is_some_and(|o| o.things == b.things) { return; } w.mods_asked = true; let visit = w.visit;
        self.push(Job::Task("outfit mods", Box::new(move |_, _| { let things = b.things.clone(); let (of, by) = guard(|| Some((things.iter().map(|t| c.whose.thing(&c.game, t)).collect(), b.by.as_ref().and_then(|b| c.whose.giver(&c.game, b))))).unwrap_or_default(); let o = Origins { things, of, by };
            Box::new(move |a: &mut App, _: &glow::Context, _: &mut eframe::Frame| if a.whole.visit == visit { a.whole.mods_asked = false; a.letters.need_all(o.things.iter().map(|t| t.name.as_str()).chain(o.of.iter().flat_map(|f| [f.0.as_deref(), f.1.as_deref()]).flatten()).chain(o.by.as_deref())); a.whole.origins = Some(o); }) })));
    }
    /// Head or full body, and why there is only a head.
    pub(super) fn whole_bar(&mut self, ui: &mut Ui) {
        let before = self.compare; let w = &mut self.whole; ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 2.0; if chip(ui, !w.on, "Head") { w.on = false; } if chip(ui, w.on, "Full body") { w.on = true; } });
        let Some(b) = w.body(before).filter(|b| w.on && !b.allowed()) else { return };
        let say = if b.random { "The game picks at random what they wear, so only the head is shown." } else if b.is_empty() { "The body could not be read, so only the head is shown." } else { "Their outfit does not cover the body, so only the head is shown." };
        ui.add(Label::new(RichText::new(say).size(12.5).color(MUTED)).wrap());
    }
    /// What the Outfit tab lists.
    pub(super) fn worn(&self) -> Worn { let w = &self.whole; let b = w.body(self.compare); let o = self.open.as_ref(); let can = !self.compare && self.saving.is_none() && self.loading.is_none() && o.is_some(); Worn { back: false, picked: !self.compare && o.is_some_and(|o| o.now.wear.is_some()), can, fixed: self.fixed_clothes(), offers: self.offers(), origins: w.origins.as_ref().filter(|o| b.as_ref().is_some_and(|b| b.things == o.things)).cloned(), hat: b.as_ref().filter(|b| w.on && b.allowed() && b.headgear()).map(|_| !w.no_hat), body: b } }
}
pub(super) struct Worn { /// "Reset" was pressed
    pub back: bool, /// clothes were picked for them
    pub picked: bool, pub can: bool, pub fixed: Option<&'static str>, /// the places for which there is anything
    pub offers: [bool; npcstudio::wear::PLACES.len()], pub body: Option<Arc<Body>>, pub origins: Option<Origins>, /// is the headgear on? None: there is none to take off
    pub hat: Option<bool> }
/// A line of text with a switch at its end.
pub(super) fn switch(ui: &mut Ui, on: &mut bool, text: &str) {
    let (r, a) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click()); if a.clicked() { *on = !*on; } a.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, text)); let t = ui.ctx().animate_bool(a.id, *on); let s = Rect::from_center_size(r.right_center() - vec2(14.0, 0.0), vec2(28.0, 16.0));
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(14.0), TEXT); ui.painter().rect_filled(s, 8.0, if *on { Color32::from_rgb(70, 116, 140) } else { LINE }); ui.painter().circle_filled(pos2(egui::lerp(s.left() + 8.0..=s.right() - 8.0, t), s.center().y), 5.5, if *on { Color32::WHITE } else { MUTED });
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A narrower picture takes in the whole person again, unless the user moved the camera, and then the way back still does.
    #[test] fn another_size() {
        let mut w = Whole::default(); w.frame(-110.0, 1.0, false); w.cam_to.yaw = 0.5; w.cam.yaw = 0.5; w.frame(-110.0, 0.3, true); let to = fit(-110.0, 0.3); assert!(to.dist > fit(-110.0, 1.0).dist); for c in [w.cam, w.cam_to] { assert_eq!((c.dist, c.pan, c.yaw), (to.dist, to.pan, 0.5)); } assert!(w.rest == to);
        w.cam_to.dist = 90.0; w.frame(-110.0, 1.0, true); assert!(w.cam_to.dist == 90.0 && w.rest == fit(-110.0, 1.0));
    }
    /// Only a body of the same race and skin can stand in for another.
    #[test] fn who_stands_in() { let k = |id| Key { plugin: 0, id }; let a = Of { race: k(1), skin: k(2), weight: 50f32.to_bits(), wear: 0 }; assert!(a.near(&Of { weight: 0, ..a }) && a != Of { weight: 0, ..a }); assert!(!a.near(&Of { skin: k(3), ..a }) && !a.near(&Of { race: k(3), ..a })); }
    #[test] fn everyone_fits() { for low in [-121.0f32, -70.0, 0.0] { for wide in [0.1f32, 0.2, 0.4, 0.8, 2.0] { let c = fit(low, wide); let half = c.dist * 13f32.to_radians().tan(); let mid = c.pan[1] + 0.8; assert!(mid + half > 11.0 && mid - half < low && half * wide > (11.0 - low) * 0.3, "{low} {wide}"); } } }
}
