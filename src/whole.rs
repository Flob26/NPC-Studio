//! The whole person in the big preview, with what they wear. Only to look at: nothing here changes or saves anything.
use super::*;
use npcstudio::{outfit::{self, Body, Thing}, labels};

/// What a body depends on: race, skin and weight. The outfit is the same as long as the person is.
#[derive(PartialEq, Clone, Copy)] struct Of { race: Key, skin: Key, weight: u32 }
impl Of { fn new(h: &Head) -> Of { Of { race: h.race.key, skin: h.npc.skin, weight: h.npc.weight.to_bits() } } /// it can stand in for the other until that is read
    fn near(&self, o: &Of) -> bool { (self.race, self.skin) == (o.race, o.skin) } }
/// The head with the body under it, as it is on the graphics card. `state`: before the changes, without clothes, without headgear, and whose body.
struct Made { state: (bool, bool, bool, Of), /// so many of the pieces are the head
    n: usize, head: Head, drawn: Drawn, /// where the feet are, and the shape of the picture the camera was set for
    low: f32, wide: f32, /// which thing the last pieces belong to
    tags: Vec<usize>, /// where the lines go, for this camera and shape of the picture
    marks: Option<(Camera, f32, Option<labels::Marks>)> }
/// The mods behind the things on a person: of the shape and of the textures of each, and who gives the outfit.
struct Origins { things: Vec<Thing>, of: Vec<(Option<String>, Option<String>)>, by: Option<String> }
#[derive(Default)]
pub struct Whole { on: bool, /// without clothes: only for the person who is open, the next one is dressed again
    bare: bool, no_hat: bool, /// with the names of things and their mods
    mods: bool, origins: Option<Origins>, mods_asked: bool, /// where the textures have holes, to know what is seen through them
    masks: labels::Masks, masks_asked: bool, /// what the bars leave free, from top to bottom
    pub room: [f32; 2], /// goes up when someone else is opened, or the same person again
    visit: u64, /// the body with the changes and the one before them
    bodies: [Option<(Of, Arc<Body>)>; 2], /// one is being read
    asked: bool, made: Option<Made>, /// the whole person is on screen, with a camera of their own
    showing: bool, cam: Camera, cam_to: Camera, /// where that camera goes back to
    rest: Camera }
#[derive(PartialEq, Clone, Copy)] pub enum View { Head, Waiting, Whole }
/// So far away the user can go, and farther where a narrow picture needs it.
const FARTHEST: f32 = 700.0;
/// The camera that has a person of this height in the picture; `low` is where the feet are, as seen from the head.
fn fit(low: f32, wide: f32) -> Camera { const TOP: f32 = 11.0; let tall = (TOP - low).max(40.0); Camera { dist: (tall * 0.5 / 13f32.to_radians().tan() * 1.12 * (0.62 / wide.max(0.1)).max(1.0)), pan: [0.0, (TOP + low) / 2.0 - 0.8], ..Default::default() } }
impl Whole {
    /// `how`: anything opens it, `mods` with the names.
    pub fn new(how: Option<String>) -> Whole { Whole { on: how.is_some(), mods: how.is_some_and(|h| h == "mods"), ..Default::default() } }
    fn body(&self, before: bool) -> Option<Arc<Body>> { let i = before as usize; self.bodies[i].as_ref().or(self.bodies[1 - i].as_ref()).map(|b| b.1.clone()) }
    /// Take in someone who is this high. The camera stays where the user put it. `now`: without gliding there, as when the window changes its size.
    fn frame(&mut self, low: f32, wide: f32, now: bool) {
        let to = fit(low, wide); if self.rest == Camera::default() { self.cam = to; self.cam_to = to; } else if (self.cam_to.dist, self.cam_to.pan) == (self.rest.dist, self.rest.pan) { for c in [Some(&mut self.cam_to), Some(&mut self.cam).filter(|_| now)].into_iter().flatten() { c.dist = to.dist; c.pan = to.pan; } } self.rest = to;
    }
    pub fn busy(&self) -> bool { self.on && (self.asked || self.mods && (self.mods_asked || self.masks_asked)) }
}
impl App {
    /// The camera of the big preview, where it is going, where it goes back to and how far away it can be.
    pub(super) fn aim(&mut self) -> (&mut Camera, &mut Camera, Camera, f32) { let w = &mut self.whole; if w.showing && self.choose.is_none() { (&mut w.cam, &mut w.cam_to, w.rest, FARTHEST.max(w.rest.dist)) } else { (&mut self.cam, &mut self.cam_to, Camera::default(), 120.0) } }
    /// The textures may have made room for others.
    pub(super) fn whole_stale(&mut self, gl: &glow::Context) { if let Some(m) = self.whole.made.take() { self.r.free(gl, m.drawn); self.drawn_state = None; } }
    /// The face changed. The body under it stays on the graphics card; `same`: the pieces of the head are the same ones, only moved.
    pub(super) fn whole_face(&mut self, gl: &glow::Context, same: bool) {
        let w = &mut self.whole; let (Some(m), Some(o)) = (w.made.as_mut().filter(|m| !m.state.0), &self.open) else { return }; let Some(b) = w.bodies[0].as_ref().filter(|b| b.0 == m.state.3) else { self.whole_stale(gl); return };
        match b.1.face(&mut m.head, m.n, &o.head, m.state.1, !m.state.2) { Some(n) => { if same && n == m.n { self.r.update_some(gl, &m.head, &m.drawn, n); } else { self.r.swap(gl, &m.head, &mut m.drawn, m.n, n); } m.n = n; m.marks = None; } None => self.whole_stale(gl) }
    }
    /// Someone else is open now, or the same person with another face.
    pub(super) fn whole_left(&mut self, gl: &glow::Context) { self.whole_stale(gl); let w = &mut self.whole; w.visit += 1; w.bodies = [None, None]; w.asked = false; w.bare = false; w.origins = None; w.mods_asked = false; w.masks.clear(); w.masks_asked = false; }
    /// Get the whole person ready, if that is wanted. The body is read in the background.
    pub(super) fn whole_view(&mut self, gl: &glow::Context, wide: f32) -> View {
        let v = self.whole_made(gl, wide); if v != View::Waiting && self.whole.showing != (v == View::Whole) { self.whole.showing = v == View::Whole; self.drawn_state = None; } v
    }
    fn whole_made(&mut self, gl: &glow::Context, wide: f32) -> View {
        let (Some(c), Some(o)) = (self.core.clone(), &self.open) else { return View::Head }; let w = &mut self.whole; if !w.on { return View::Head; } let i = self.compare as usize; let h = if self.compare { &*o.orig } else { &o.head }; let of = Of::new(h);
        if w.bodies[i].as_ref().is_none_or(|b| b.0 != of) {
            // the other one may be the same, and one of another weight is shown until this one is read
            let near = |f: &dyn Fn(&Of) -> bool| [i, 1 - i].into_iter().filter_map(|i| w.bodies[i].clone()).find(|b| f(&b.0)); let have = near(&|b| *b == of).or_else(|| near(&|b| b.near(&of))); w.bodies[i] = have.clone();
            if have.as_ref().is_none_or(|b| b.0 != of) && !w.asked { w.asked = true; let (visit, n, r, new) = (w.visit, h.npc.clone(), h.race.clone(), have.is_none());
                self.push(Job::Task("body", Box::new(move |c, _| { let v = guard(|| { let b = outfit::body(&c.game, &c.cache, &c.store, &n, &r); let f = if new { b.files(&c.game) } else { Default::default() }; if new { for x in &b.notes { log(&format!("body of {}: {x}", n.edid)); } } Some((b, f)) });
                    Box::new(move |a: &mut App, gl: &glow::Context, _: &mut eframe::Frame| { if a.whole.visit != visit { return; } a.whole.asked = false; let (b, f) = v.unwrap_or_default(); a.r.add_files(gl, &f, false); a.whole.bodies[i] = Some((of, Arc::new(b))); }) }))); }
            if have.is_none() { return View::Waiting; } }
        let w = &mut self.whole; let (of, b) = w.bodies[i].clone().unwrap(); let state = (self.compare, w.bare, w.no_hat, of);
        if let Some(m) = w.made.as_mut().filter(|m| m.state == state) { if m.wide != wide { m.wide = wide; let low = m.low; w.frame(low, wide, true); self.drawn_state = None; } return View::Whole; }
        let Some(head) = b.under(h, w.bare, !w.no_hat) else { return View::Head }; let n = b.head(h, w.bare, !w.no_hat).map_or(0, |h| h.pieces.len()); let r = &self.r; let f = read_files(&c.game.vfs, &head, |f| r.has(f, false)); self.r.add_files(gl, &f, false);
        let mut drawn = self.r.upload(gl, &head); drawn.whole = true; if let Some(m) = w.made.take() { self.r.free(gl, m.drawn); } self.drawn_state = None;
        let low = outfit::low(&head); w.frame(low, wide, false); if w.cam != w.cam_to { self.ctx.request_repaint(); } w.made = Some(Made { state, n, head, drawn, low, wide, tags: b.tags(w.bare, !w.no_hat), marks: None }); View::Whole
    }
    /// Draw what the big preview shows.
    pub(super) fn whole_draw(&mut self, gl: &glow::Context, t: &Target) {
        if let Some(m) = self.whole.made.as_ref().filter(|_| self.whole.showing) { self.r.draw(gl, &m.head, &m.drawn, t, self.whole.cam, self.light, false); return; }
        // until the body is there, the head is already in its place
        let cam = if self.whole.showing { self.whole.cam } else { self.cam }; let Some(o) = &self.open else { return }; let (h, d) = if self.compare { (&*o.orig, &o.orig_drawn) } else { (&o.head, &o.drawn) }; self.r.draw(gl, h, d, t, cam, self.light, false);
    }
    /// Look for the mods behind what they wear. Changing the face does not change them, another skin does.
    fn whole_mods(&mut self) {
        let before = self.compare; let w = &mut self.whole; let (Some(c), Some(b)) = (self.core.clone(), w.body(before).filter(|_| w.on && w.mods && !w.mods_asked)) else { return }; if w.origins.as_ref().is_some_and(|o| o.things == b.things) { return; } w.mods_asked = true; let visit = w.visit;
        self.push(Job::Task("outfit mods", Box::new(move |_, _| { let things = b.things.clone(); let (of, by) = guard(|| Some((things.iter().map(|t| c.whose.thing(&c.game, t)).collect(), b.by.as_ref().and_then(|b| c.whose.giver(&c.game, b))))).unwrap_or_default(); let o = Origins { things, of, by };
            Box::new(move |a: &mut App, _: &glow::Context, _: &mut eframe::Frame| if a.whole.visit == visit { a.whole.mods_asked = false; a.letters.need_all(o.things.iter().map(|t| t.name.as_str()).chain(o.of.iter().flat_map(|f| [f.0.as_deref(), f.1.as_deref()]).flatten()).chain(o.by.as_deref())); a.whole.origins = Some(o); }) })));
    }
    /// Look where the textures on screen have holes. False: that is not known yet.
    fn whole_masks(&mut self) -> bool {
        let w = &mut self.whole; let Some(m) = &w.made else { return false }; if m.marks.is_some() { return true; } let new: Vec<String> = labels::needed(&m.head).into_iter().filter(|t| !w.masks.contains_key(*t)).cloned().collect(); if new.is_empty() { return true; } if w.masks_asked { return false; } w.masks_asked = true; let visit = w.visit;
        self.push(Job::Task("holes", Box::new(move |c, _| { let v: labels::Masks = new.into_iter().map(|t| { let m = guard(|| labels::Mask::read(&c.game.vfs.read(&t)?)); (t, m) }).collect(); Box::new(move |a: &mut App, _: &glow::Context, _: &mut eframe::Frame| if a.whole.visit == visit { a.whole.masks_asked = false; a.whole.masks.extend(v); }) }))); false
    }
    /// The names of what is seen, beside the person, each with a line to its thing. While the camera moves the lines stay on the same points.
    pub(super) fn whole_names(&mut self, ui: &Ui, rect: Rect) {
        self.whole_mods(); if !self.whole.mods || !self.whole.showing || !self.whole_masks() { return; } let before = self.compare; let w = &mut self.whole; let Some(b) = w.body(before) else { return }; let (Some(m), Some(o)) = (&mut w.made, w.origins.as_ref().filter(|o| o.things == b.things)) else { return }; let wide = rect.width() / rect.height(); let (mat, _) = w.cam.matrix(wide);
        const SIDE: f32 = 14.0; const AWAY: f32 = 26.0; const PAD: Vec2 = vec2(9.0, 6.0); let least = (rect.width() * 0.28).min(150.0); // names are wider only where the person leaves room for it
        if m.marks.as_ref().is_none_or(|x| w.cam == w.cam_to && (x.0, x.1) != (w.cam, wide)) { m.marks = Some((w.cam, wide, labels::find(&m.head, &m.tags, &mat, wide, (SIDE + least + 14.0) / rect.width(), &w.masks))); } let Some((_, _, Some(marks))) = &m.marks else { return };
        let place = |p| labels::on_picture(&mat, p).map(|p| rect.min + vec2(p.x * rect.width(), p.y * rect.height())); let pa = ui.painter().with_clip_rect(rect); let dark = Color32::from_rgba_unmultiplied(24, 28, 32, 225);
        for left in [true, false] {
            let end = place(marks.ends[!left as usize]).map_or(rect.center().x, |p| p.x); let col = (if left { end - rect.left() } else { rect.right() - end } - AWAY - SIDE).clamp(least, 240.0); let x = if left { (end - AWAY).max(rect.left() + SIDE + col) } else { (end + AWAY).min(rect.right() - SIDE - col) };
            let v: Vec<(Pos2, std::sync::Arc<Galley>)> = marks.all.iter().filter(|k| k.left == left).filter_map(|k| { let at = place(k.at).filter(|p| rect.contains(*p))?; let t = o.things.get(k.thing)?; let (of, tex) = o.of.get(k.thing).cloned().unwrap_or_default();
                let mut j = text::LayoutJob::default(); j.wrap.max_width = col - 2.0 * PAD.x; j.append(&t.name, 0.0, text::TextFormat::simple(bold(13.0), Color32::WHITE)); for l in [of.map(|m| format!("\nfrom {m}")), tex.map(|m| format!("\ntextures from {m}"))].into_iter().flatten() { j.append(&l, 0.0, text::TextFormat::simple(FontId::proportional(12.0), MUTED)); } Some((at, pa.layout_job(j))) }).collect();
            let tops = labels::stack(&v.iter().map(|(p, g)| (p.y, g.size().y + 2.0 * PAD.y)).collect::<Vec<_>>(), w.room[0], w.room[1], 6.0); let boxes: Vec<Rect> = v.iter().zip(tops).map(|((_, g), y)| { let s = g.size() + 2.0 * PAD; Rect::from_min_size(pos2(if left { x - s.x } else { x }, y), s) }).collect();
            // all lines under all names; none where a name covers the point itself
            for ((at, _), r) in v.iter().zip(&boxes).filter(|((at, _), r)| !r.expand(12.0).contains(*at)) { let (a, b) = if left { (r.right_center(), r.right_center() + vec2(12.0, 0.0)) } else { (r.left_center(), r.left_center() - vec2(12.0, 0.0)) }; for s in [Stroke::new(3.5, dark), Stroke::new(1.3, ICE)] { pa.add(epaint::PathShape::line(vec![a, b, *at], s)); } pa.circle_filled(*at, 4.5, dark); pa.circle_filled(*at, 3.0, ICE); }
            for ((_, g), r) in v.into_iter().zip(boxes) { pa.rect_filled(r, 6.0, dark); pa.galley(r.min + PAD, g, TEXT); }
        }
    }
    /// Head or full body, and what they wear.
    pub(super) fn whole_bar(&mut self, ui: &mut Ui) {
        let before = self.compare; let w = &mut self.whole; ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(2.0, 2.0); if chip(ui, !w.on, "Head") { w.on = false; } if chip(ui, w.on, "Full body") { w.on = true; }
            let Some(b) = w.body(before).filter(|_| w.on) else { return }; if b.allowed(true) && chip(ui, w.bare, if b.covered { "Hide clothes" } else { "Show body" }) { w.bare = !w.bare; } if b.allowed(w.bare) && !w.bare && b.headgear() && chip(ui, w.no_hat, "Hide headgear") { w.no_hat = !w.no_hat; } if !b.is_empty() && chip(ui, w.mods, "Show mods") { w.mods = !w.mods; } });
        if let Some(t) = w.origins.as_ref().filter(|_| w.on && w.mods && !w.bare).and_then(|o| o.by.as_ref()) { ui.add(Label::new(RichText::new(t).size(12.5).color(TEXT)).wrap()); }
        let Some(b) = w.body(before).filter(|_| w.on) else { return };
        let say = if b.random { "The game picks at random what they wear, so only the head is shown." } else if b.is_empty() { "The body could not be read, so only the head is shown." } else if b.child && !b.covered { "No clothes were found for this child, so only the head is shown." } else if !b.covered && !w.bare { "Their outfit does not cover the body, so only the head is shown." } else if b.example && !w.bare { "In game they can wear something else: their outfit is picked from a list." } else { return };
        ui.add(Label::new(RichText::new(say).size(12.5).color(MUTED)).wrap());
    }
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
    #[test] fn who_stands_in() { let k = |id| Key { plugin: 0, id }; let a = Of { race: k(1), skin: k(2), weight: 50f32.to_bits() }; assert!(a.near(&Of { weight: 0, ..a }) && a != Of { weight: 0, ..a }); assert!(!a.near(&Of { skin: k(3), ..a }) && !a.near(&Of { race: k(3), ..a })); }
    #[test] fn everyone_fits() { for low in [-121.0f32, -70.0, 0.0] { for wide in [0.1f32, 0.2, 0.4, 0.8, 2.0] { let c = fit(low, wide); let half = c.dist * 13f32.to_radians().tan(); let mid = c.pan[1] + 0.8; assert!(mid + half > 11.0 && mid - half < low && half * wide > (11.0 - low) * 0.3, "{low} {wide}"); } } }
}
