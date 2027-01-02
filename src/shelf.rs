//! RaceMenu presets with a picture of each on the person who is open. It takes the place of the list of people, like the menus for hair and eyes.
use super::*;
use npcstudio::{chosen::Pick, preset::{self, Found, Sliders}};

/// A preset in the list: what it is, the race it was made for in words, and whether this person is of that race.
struct Row { found: Found, race: String, own: bool }
#[derive(Default)]
pub struct Shelf { /// whose list this is
    key: Option<Key>, reading: Option<Key>, rows: Arc<Vec<Row>>, /// presets that do not fit this person
    others: usize, thumbs: Vec<Thumb>, asked: Vec<bool>, gen: u32, search: String, scroll: bool, /// a face is being made from this one
    making: Option<usize>, /// what the preset just chosen left out
    said: Option<(Key, String, bool)> }
impl Shelf { pub fn busy(&self) -> bool { self.key.is_none() || self.making.is_some() || self.thumbs.iter().zip(&self.asked).any(|(t, a)| *a && matches!(t, Thumb::Waiting)) } }
type Read = (Vec<Row>, usize, Arc<Sliders>);
fn read(c: &Core, k: Key, s: Option<Arc<Sliders>>) -> Read {
    let g = &c.game; let s = s.unwrap_or_else(|| Arc::new(Sliders::read(&g.vfs, &g.order))); let Some(n) = scene::base_loc_plain(&g.db, &c.store, k).map(|l| npc_from(&g.db, k, l)) else { return (vec![], 0, s) }; let all = preset::find(g); let of = all.len();
    let mut v: Vec<Row> = all.into_iter().filter(|f| preset::fits(g, &c.cache, f, n.race, n.female)).map(|f| { let r = f.race.and_then(|r| race(&g.db, r)); Row { own: f.race.is_some() && f.race == Some(n.race), race: r.map(|r| if r.name.is_empty() { r.edid } else { r.name }).unwrap_or_default(), found: f } }).collect(); v.sort_by_key(|r| !r.own); let others = of - v.len(); (v, others, s)
}
/// The name of the preset someone's face is from.
pub(super) fn worn_preset(c: &Core, k: Key) -> Option<String> { c.store.pick(k).filter(|p| p.is_face()).and_then(|p| preset::name_of(npcstudio::high::plain(&p.from)).map(|n| n.to_string())) }
/// In front of the name of a mod: presets are remembered under the name of their file.
pub(super) fn plain_from(from: &str) -> String { if let Some(f) = npcstudio::high::name_of(from) { return format!("{}, high poly", plain_from(f)); } preset::name_of(from).map(|n| format!("{n} (preset)")).or_else(|| npcstudio::copy::name_of(from).map(|n| format!("{n} (copied)"))).unwrap_or_else(|| from.into()) }

impl App {
    pub(super) fn open_shelf(&mut self, gl: &glow::Context) { if self.saving.is_some() { return; } self.close_picker(gl); self.close_shelf(gl); self.close_copying(); self.palette = None; self.shelf = Some(Shelf::default()); }
    pub(super) fn close_shelf(&mut self, gl: &glow::Context) { if let Some(s) = self.shelf.take() { free(gl, s.thumbs); self.queue.jobs.lock().unwrap().retain(|j| !matches!(j, Job::Task("preset picture", _))); } }
    /// The list for this person, read in the background. Files are looked for every time, because presets come and go.
    fn read_shelf(&mut self, k: Key) {
        let had = self.sliders.clone(); self.shelf.as_mut().unwrap().reading = Some(k); self.push(Job::Task("presets", Box::new(move |c, _| { let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(c, k, had))).ok(); Box::new(move |a: &mut App, gl: &glow::Context, _: &mut eframe::Frame| { let want = a.target(); if let Some(r) = &r { a.sliders = Some(r.2.clone()); } let Some(s) = &mut a.shelf else { return }; if s.reading == Some(k) { s.reading = None; } if want != Some(k) { return; }
            let (rows, others, _) = r.unwrap_or_default(); a.letters.need_all(rows.iter().flat_map(|r| [r.found.name.as_str(), r.race.as_str()])); a.gen += 1; free(gl, std::mem::take(&mut s.thumbs)); s.thumbs = rows.iter().map(|_| Thumb::Waiting).collect(); s.asked = vec![false; rows.len()]; s.rows = Arc::new(rows); s.others = others; s.key = Some(k); s.gen = a.gen; s.making = None; s.scroll = true; a.queue.jobs.lock().unwrap().retain(|j| !matches!(j, Job::Task("preset picture", _))); }) as Apply })));
    }
    fn draw_row(&self, i: usize) {
        let s = self.shelf.as_ref().unwrap(); let (Some(k), Some(sl)) = (s.key, self.sliders.clone()) else { return }; let (gen, rows) = (s.gen, s.rows.clone());
        self.push(Job::Task("preset picture", Box::new(move |c, q| { let r = guard(|| { let (g, st) = (&c.game, &c.store); let f = &rows[i].found; let w = preset::wear(g, &c.cache, st, &sl, k, f).map_err(|e| log(&format!("preset {}: {e}", f.name))).ok()?; let h = scene::load_as(g, &c.cache, st, k, Some(&Pick::preset(&f.name, w)), false)?; let have = q.have.lock().unwrap().clone(); let mut f = read_files(&g.vfs, &h, |n| have.contains(&(n.to_string(), true))); shrink(&mut f); Some((h, f)) });
            Box::new(move |a: &mut App, gl: &glow::Context, frame: &mut eframe::Frame| { if a.shelf.as_ref().is_none_or(|s| s.gen != gen) { return; } let t = match r { Some((h, f)) => { let t = a.little(gl, &h, &f, CARD_CAM, false); Thumb::Ready(frame.register_native_glow_texture(t), t) } None => Thumb::None }; a.shelf.as_mut().unwrap().thumbs[i] = t; }) as Apply })));
    }
    fn use_preset(&mut self, i: usize) {
        let s = self.shelf.as_mut().unwrap(); let (Some(k), Some(sl)) = (s.key, self.sliders.clone()) else { return }; s.making = Some(i); s.said = None; let (gen, rows) = (s.gen, s.rows.clone());
        self.push(Job::Task("preset", Box::new(move |c, _| { let r = guard(|| Some(preset::wear(&c.game, &c.cache, &c.store, &sl, k, &rows[i].found))).unwrap_or_else(|| Err("This preset could not be used.".into()));
            Box::new(move |a: &mut App, _: &glow::Context, _: &mut eframe::Frame| { let Some(s) = a.shelf.as_mut().filter(|s| s.gen == gen) else { return }; s.making = None; if a.saving.is_some() || a.target() != Some(k) { return; } let s = a.shelf.as_mut().unwrap();
                match r { Ok(mut w) => { let left = std::mem::take(&mut w.left).join(" "); if !left.is_empty() { s.said = Some((k, left, false)); } a.use_face(k, Some(Pick::preset(&rows[i].found.name, w)), false); } Err(e) => s.said = Some((k, e, true)) } }) as Apply })));
    }
    pub(super) fn shelf_view(&mut self, ui: &mut Ui, gl: &glow::Context) {
        let c = self.core.clone().unwrap(); let Some(k) = self.target() else { return }; let s = self.shelf.as_ref().unwrap(); if s.key != Some(k) && s.reading != Some(k) { self.read_shelf(k); }
        let worn = worn_preset(&c, k); let (mut done, mut off) = (false, false); let mut pick = None; let name = self.target_name(); let s = self.shelf.as_mut().unwrap(); let ready = s.key == Some(k); let idle = ready && s.making.is_none() && self.loading.is_none() && self.saving.is_none();
        ui.add_space(8.0); ui.horizontal(|ui| { ui.label(RichText::new("RaceMenu presets").font(display(22.0)).color(Color32::WHITE)); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.add(Button::new(RichText::new("Done").color(BG).strong()).fill(ICE)).clicked() { done = true; } }); });
        ui.label(RichText::new(format!("for {name}")).color(MUTED)); let top = ui.cursor().top(); let say = |ui: &mut Ui, t: &str, col: Color32| { ui.add(Label::new(RichText::new(t).size(13.0).color(col)).wrap()); };
        // these rows are always there, so that no picture moves under the mouse
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if worn.is_some() { off = choose::link(ui, "Take off", idle).on_hover_text("Back to the face your mods give this person. You can undo this.").clicked(); } ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(match &worn { Some(w) => RichText::new(format!("Wearing {w}")).size(13.0), None => RichText::new("No preset chosen").size(13.0).color(MUTED) }).truncate())); }));
        if ready && s.rows.is_empty() { say(ui, if s.others > 0 { "None of your presets fit this person. They are for the other sex, or for a race with another head." } else { "No presets found. Save one in RaceMenu while you play, or install one as a mod. Then start NPC Studio again." }, TEXT); }
        if s.rows.len() > 12 { ui.add(TextEdit::singleline(&mut s.search).hint_text("Search").desired_width(f32::INFINITY).margin(vec2(10.0, 7.0))); }
        let q = s.search.to_lowercase(); let list: Vec<usize> = (0..s.rows.len()).filter(|i| { let r = &s.rows[*i]; q.is_empty() || r.found.name.to_lowercase().contains(&q) || r.race.to_lowercase().contains(&q) }).collect(); let at = worn.as_ref().and_then(|w| list.iter().position(|i| s.rows[*i].found.name == *w)); let now = at.map(|a| list[a]);
        if !s.rows.is_empty() { let t = if list.len() == 1 { "1 preset".into() } else { format!("{} presets", list.len()) }; say(ui, &if s.others > 0 && q.is_empty() { format!("{t}, {} more don't fit {name}", s.others) } else { t }, MUTED); if list.is_empty() { say(ui, "Nothing matches that search.", TEXT); } }
        let (cols, cell) = grid(ui); let mut ask = vec![];
        if !ui.ctx().egui_wants_keyboard_input() && self.saving.is_none() { let step = if idle { ui.input(|i| i.key_pressed(Key_::ArrowRight) as i32 - i.key_pressed(Key_::ArrowLeft) as i32 + cols as i32 * (i.key_pressed(Key_::ArrowDown) as i32 - i.key_pressed(Key_::ArrowUp) as i32)) } else { 0 }; if step != 0 && !list.is_empty() { pick = Some(list[at.map_or(0, |a| (a as i32 + step).clamp(0, list.len() as i32 - 1) as usize)]); } if ui.input(|i| i.key_pressed(Key_::Escape)) { done = true; } }
        if let Some((_, t, bad)) = s.said.as_ref().filter(|x| x.0 == k) { Panel::bottom("preset said").frame(Frame::new().inner_margin(Margin::symmetric(0, 8))).show_separator_line(false).show(ui, |ui| say(ui, t, if *bad { WARN } else { TEXT })); }
        let mut sa = ScrollArea::vertical().auto_shrink(false).id_salt("presets"); if std::mem::take(&mut s.scroll) { sa = sa.vertical_scroll_offset(((at.unwrap_or(0) / cols) as f32 * (cell.y + 6.0) - 60.0).max(0.0)); }
        if !list.is_empty() { sa.show_rows(ui, cell.y, list.len().div_ceil(cols), |ui, range| for row in range { ui.horizontal(|ui| for i in list.iter().skip(row * cols).take(cols).copied() { if !s.asked[i] && ready { ask.push(i); } let w = &s.rows[i];
            let (r, _) = card(ui, cell, Some(&s.thumbs[i]), &w.found.name, &w.race, s.making.or(now) == Some(i), "Can't be used"); let mods = { let mut m: Vec<&str> = w.found.preset.parts.iter().map(|p| p.0.as_str()).filter(|p| !c.game.official(p)).collect(); m.sort(); m.dedup(); m.join(", ") }; let t = format!("{}{}{}", w.found.name, if w.race.is_empty() { String::new() } else if w.own { format!("\nMade for {}", w.race) } else { format!("\nMade for another race ({})", w.race) }, if mods.is_empty() { String::new() } else { format!("\nUses {mods}") }); if r.on_hover_text(t).clicked() && !matches!(s.thumbs[i], Thumb::None) { pick = Some(i); } }); }); }
        for i in &ask { s.asked[*i] = true; } for i in ask.into_iter().rev() { self.draw_row(i); }
        if self.loading.is_some() || !ready { walk::cover(ui, top); } if off { self.shelf.as_mut().unwrap().said = None; self.to_order(k); } else if let Some(i) = pick.filter(|_| idle) { self.use_preset(i); } if done { self.close_shelf(gl); }
    }
}
fn free(gl: &glow::Context, v: Vec<Thumb>) { use glow::HasContext; for t in v { if let Thumb::Ready(_, x) = t { unsafe { gl.delete_texture(x) } } } }
