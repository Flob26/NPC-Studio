//! Going to the next and the previous person of the list, with an open part menu staying open.
use super::*;

/// An open part menu on its way to the next person.
pub struct Held { slot: Slot, search: String, from: Option<String> }
impl App {
    /// The person being opened, else the one who is open.
    pub(super) fn target(&self) -> Option<Key> { self.loading.or(self.open.as_ref().map(|o| o.key)) }
    /// Where that person is in the list on the left, and whether they are in it at all: someone filtered out still has neighbors by name.
    fn place(&self) -> (usize, bool) {
        let (Some(c), Some(k)) = (&self.core, self.target()) else { return (0, false) }; let Some(i) = c.people.iter().position(|p| p.key == k) else { return (0, false) };
        match self.list.iter().position(|x| *x == i) { Some(a) => (a, true), None => (self.list.iter().filter(|x| **x < i).count(), false) }
    }
    /// Who is `n` places further in the list. Stops at the ends and passes over people who turned out to have no face.
    pub(super) fn near(&self, n: i32) -> Option<Key> {
        let c = self.core.as_ref()?; let len = self.list.len() as i32; let (at, inside) = self.place(); let (at, d) = (at as i32, n.signum());
        if len == 0 || d == 0 || (d < 0 && at == 0) || (d > 0 && at + inside as i32 >= len) { return None; }
        let mut i = (at + n - (d > 0 && !inside) as i32).clamp(0, len - 1); while (0..len).contains(&i) { let k = c.people[self.list[i as usize]].key; if !self.faceless.contains(&k) && (self.choose.is_none() || self.has_choice(k)) { return Some(k); } i += d; }
        if n.abs() > 1 { self.near(d) } else { None }
    }
    pub(super) fn step(&mut self, n: i32) { if self.saving.is_some() { return; } if self.dirty { self.refilter(); } if let Some(k) = self.near(n) { Popup::close_all(&self.ctx); self.choose(k); self.walk = n.signum(); self.follow = true; } }
    /// Page Up and Page Down, unless something is being typed, dragged or saved.
    pub(super) fn step_keys(&mut self, ui: &mut Ui) {
        if self.saving.is_some() || self.closing || ui.ctx().egui_wants_keyboard_input() || ui.input(|i| i.pointer.any_down()) { return; }
        let n = ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, Key_::PageDown) as i32 - i.count_and_consume_key(Modifiers::NONE, Key_::PageUp) as i32); if n != 0 { self.step(n); }
    }
    /// They have no face to show: go on in the same direction, or back to the last one who has.
    pub(super) fn no_face(&mut self, k: Key) { self.faceless.insert(k); self.notices.retain(|n| n.kind != notices::Kind::Info); let here = self.open.as_ref().map(|o| o.key); let next = self.near(self.walk).or_else(|| self.near(-self.walk)).filter(|k| Some(*k) != here); self.loading = None; let d = self.walk; if let Some(n) = next { self.choose(n); self.walk = d; } else if d == 0 { self.notices.push(notices::Notice::info("This person has no face to show")); } if d != 0 { self.follow = true; } }
    /// An edit still being made when someone else is opened counts as finished.
    pub(super) fn settle(&mut self, gl: &glow::Context, frame: &mut eframe::Frame) { if self.loading.is_none() { return; } let Some(o) = &mut self.open else { return }; if let Some(b) = o.before.take() { commit(o, b); self.keep(gl, frame); } }
    pub(super) fn hold(&self) -> Option<Held> { self.picker.as_ref().map(|p| Held { slot: p.slot, search: p.search.clone(), from: self.part_mod.clone().or(self.held_mod.clone()) }) }
    /// The same menu for the person who is open now, unless they can't have one.
    pub(super) fn reopen(&mut self, gl: &glow::Context, h: Held) {
        let (Some(c), Some(o)) = (&self.core, &self.open) else { return }; let sex = if o.now.female { 4 } else { 2 };
        let can = match h.slot { Slot::Part(4) if o.now.female => false, Slot::Part(k) => own(&c.game.db, &o.orig, &o.now, k).is_some() || c.parts.iter().any(|p| p.kind == k && p.flags & sex != 0 && allowed(&c.game.db, p, o.now.race)), Slot::Paint(k) => !layers(o, k).is_empty(), Slot::Wear(_) => true }; if !can { return; }
        self.part_mod = h.from.clone(); self.open_picker(gl, h.slot); if self.part_mod.is_none() { self.held_mod = h.from; } if let Some(p) = &mut self.picker { p.search = h.search; }
    }
    pub(super) fn target_name(&self) -> String { let c = self.core.as_ref().unwrap(); self.target().and_then(|k| c.people.iter().find(|p| p.key == k)).map(|p| p.name.clone()).unwrap_or_default() }
    /// Look for the mods behind the head on screen when something else is on it.
    fn ask_mods(&mut self) {
        let (Some(c), Some(o)) = (&self.core, &self.open) else { return }; let mut v = whose::asks(&o.head); for k in [7u16, 14] { if let Some(m) = on_top(&layers(o, k), &o.now) { v.push(whose::paint(k, &m.file)); } } if v == self.behind.asked { return; } self.behind.ask(v.clone()); let c = c.clone();
        self.push(Job::Task("mods", Box::new(move |_, _| { let r = c.whose.find(&c.game, &c.cache, &v); Box::new(move |a: &mut App, _: &glow::Context, _: &mut eframe::Frame| if a.behind.asked == v { a.letters.need_all(r.iter().flat_map(|f| [f.of.as_deref(), f.textures.as_deref()]).flatten()); a.behind.known = Some(r); }) })));
    }
    /// Name, place in the list, and where this person comes from.
    pub(super) fn header(&mut self, ui: &mut Ui) {
        if self.dirty { self.refilter(); } self.ask_mods(); let c = self.core.clone().unwrap(); let p = self.loading.and_then(|k| c.people.iter().find(|p| p.key == k)).or(self.open.as_ref().map(|o| &o.person)).cloned(); let Some(p) = p else { return };
        let (at, inside) = self.place(); let (prev, next) = (self.near(-1).is_some(), self.near(1).is_some()); let mut go = 0; let (from, can) = self.face_from(&p); let can = can && self.choose.is_none(); let (mut open, mut presets, mut copy) = (false, false, false);
        ui.add_space(8.0); ui.horizontal_top(|ui| ui.with_layout(Layout::right_to_left(Align::Min), |ui| { ui.spacing_mut().item_spacing.x = 4.0;
            for (d, on, t) in [(1, next, "Next person (Page Down)"), (-1, prev, "Previous person (Page Up)")] { if ui.add_enabled_ui(on, |ui| arrow(ui, d > 0)).inner.on_hover_text(t).on_disabled_hover_text(t).clicked() { go = d; } }
            ui.add_space(6.0); ui.with_layout(Layout::top_down(Align::Min), |ui| { let mut j = text::LayoutJob::simple(p.name.clone(), display(24.0), Color32::WHITE, ui.available_width()); j.wrap.max_rows = 3; let g = ui.painter().layout_job(j); let cut = g.elided; let r = ui.add(Label::new(g)); if cut { r.on_hover_text(&p.name); } }); }));
        ui.scope(|ui| { ui.spacing_mut().interact_size.y = 18.0; ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.label(RichText::new(if inside { format!("{} of {}", at + 1, self.list.len()) } else { "Not in this list".into() }).size(12.0).color(MUTED)); ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(format!("{} {}", p.race, if p.female { "woman" } else { "man" })).color(MUTED)).truncate())); })); }); ui.add_space(2.0);
        // the skin only when it is not from the mod of the face
        let skin = self.behind.line(1).filter(|s| self.loading.is_none() && !s.is_empty() && !from.as_ref().is_some_and(|f| f.eq_ignore_ascii_case(s)));
        let third = p.plugin != p.home && p.face.as_ref() != Some(&p.plugin); Grid::new(("facts", third)).num_columns(2).min_row_height(18.0).spacing([14.0, 4.0]).show(ui, |ui| { ui.spacing_mut().interact_size.y = 18.0; let row = |ui: &mut Ui, a: &str, b: String| { ui.label(RichText::new(a).size(12.5).color(MUTED)); ui.add(Label::new(RichText::new(b).size(12.5)).truncate()); ui.end_row(); };
            row(ui, "Added by", origin(&c.game, &p.home)); if let Some(f) = from { if can { ui.label(RichText::new("Face from").size(12.5).color(MUTED)); ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| { open = choose::link(ui, "Choose", self.saving.is_none()).on_hover_text("See the faces of all your mods for this person side by side").clicked(); ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(f).size(12.5)).truncate())); })); ui.end_row(); } else { row(ui, "Face from", f); } } if let Some(s) = skin { row(ui, "Skin from", s); } if c.store.own_folder && self.choose.is_none() { let there = self.shelf.is_some(); ui.label(RichText::new("Preset").size(12.5).color(MUTED)); let w = shelf::worn_preset(&c, p.key); ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if there { ui.label(RichText::new("Choosing").size(13.0).color(TEXT)); } else { presets = choose::link(ui, "Choose", self.saving.is_none()).on_hover_text("Give this person the face of a RaceMenu preset").clicked(); } ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(w.as_deref().unwrap_or("None")).size(12.5)).truncate())); })); ui.end_row();
                let there = self.copying.is_some(); ui.label(RichText::new("Copy of").size(12.5).color(MUTED)); let w = copying::worn_copy(&c, p.key); ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if there { ui.label(RichText::new("Choosing").size(13.0).color(TEXT)); } else { copy = choose::link(ui, "Choose", self.saving.is_none()).on_hover_text("Give this person the look of someone else. The other person stays as they are.").clicked(); } ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(w.as_deref().unwrap_or("Nobody")).size(12.5)).truncate())); })); ui.end_row(); self.finer_row(ui, p.key); } if third { row(ui, "Last changed by", plain(&p.plugin)); } });
        if copy { self.faced.copy = true; ui.ctx().request_repaint(); } if presets { self.faced.shelf = true; ui.ctx().request_repaint(); } if open { self.faced.open = true; ui.ctx().request_repaint(); } if go != 0 { self.step(go); }
    }
    /// Where to scroll the list so that the person reached with next or previous is in view; only once, so the user's own scrolling stays.
    pub(super) fn follow(&mut self, ui: &Ui, cols: usize, h: f32) -> Option<f32> {
        if !std::mem::take(&mut self.follow) { return None; } let (at, inside) = self.place(); let top = (at / cols) as f32 * (h + ui.spacing().item_spacing.y); let y = self.scrolled.min(top).max(top + h - ui.available_height()); (inside && y != self.scrolled).then_some(y.max(0.0))
    }
}
/// While someone else is being opened, nothing from here down may be clicked. It looks the same as before, so it does not blink.
pub fn cover(ui: &Ui, top: f32) { let m = ui.max_rect(); ui.interact(Rect::from_min_max(pos2(m.left(), top), m.max), ui.scope_id().with("opening"), Sense::click_and_drag()); }
