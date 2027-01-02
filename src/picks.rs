//! What the menus with pictures offer on top of the pictures: favorites, and hair colors by name.
use super::*;
use npcstudio::{likes::{Like, Likes}, shades::{self, Plan, Shade}};

const ON: Color32 = Color32::from_rgb(52, 84, 102);

// ---- hair colors ----
/// The color someone's hair has: their own, or the one their race gives them.
fn worn_color(o: &Open, n: &Npc) -> Key { if n.hair_color.is_some() { n.hair_color } else { o.orig.race.sex[n.female as usize].hair_default } }
fn color_plan(ctx: &Context, c: &Core, o: &Open) -> Arc<Plan> {
    let mut extra: Vec<Key> = vec![]; for k in [worn_color(o, &o.orig.npc), worn_color(o, &o.now)] { if !extra.contains(&k) && !o.colors.iter().any(|x| x.0 == k) { extra.push(k); } }
    let id = Id::unique(("hair color names", o.orig.race.key, o.now.female, &extra)); if let Some(p) = ctx.data(|d| d.get_temp::<Arc<Plan>>(id)) { return p; }
    let db = &c.game.db; let entry = |k: Key, v: [f32; 3]| { let name = db.winner(k).map(|(_, l)| { let d = db.data(l); npcstudio::esp::subs(&d).iter().find(|s| &s.0 == b"FULL").map(|s| db.lstring(l.plugin, s.1)).unwrap_or_default() }).unwrap_or_default(); (k, v, name) };
    let p = Arc::new(shades::plan(&o.colors.iter().map(|(k, v)| entry(*k, *v)).collect::<Vec<_>>(), &extra.into_iter().filter_map(|k| color(db, k).map(|v| entry(k, v))).collect::<Vec<_>>())); ctx.data_mut(|d| d.insert_temp(id, p.clone())); p
}
/// Common colors by name; the rest opens and closes behind More.
pub(super) fn hair_colors(ui: &mut Ui, c: &Core, o: &Open, pick: &mut Option<Key>) {
    let p = color_plan(ui.ctx(), c, o); let on = worn_color(o, &o.now); let (more, last) = (Id::unique("more hair colors"), Id::unique(("last other hair color", o.key))); let other = |k: Key| p.more.iter().find(|s| s.key == k);
    // the latest color from behind More keeps its place at the front while this person is open, so nothing moves under the mouse when another one is tried
    if other(on).is_some() { ui.data_mut(|d| d.insert_temp(last, on)); } let first = other(ui.data(|d| d.get_temp(last)).unwrap_or_else(|| worn_color(o, &o.orig.npc)));
    let mut draw = |ui: &mut Ui, s: &Shade| if swatch(ui, s.seen, s.key == on, &s.name).clicked() && s.key != on { *pick = Some(s.key); };
    let top = ui.available_rect_before_wrap(); let end = if p.more.is_empty() { 0.0 } else { 44.0 }; ui.push_id("front", |ui| ui.scope(|ui| { ui.set_max_width(ui.available_width() - end); swatches(ui, |ui| for s in first.into_iter().chain(&p.front) { draw(ui, s); }) }));
    let mut open = ui.data(|d| d.get_temp::<bool>(more)).unwrap_or(false); if p.more.is_empty() { return; } let r = Rect::from_min_size(top.min, vec2(top.width(), 18.0));
    let g = ui.painter().layout_no_wrap(if open { "Less" } else { "More" }.into(), FontId::proportional(12.0), Color32::PLACEHOLDER); let b = Rect::from_min_max(pos2(r.right() - g.size().x - 6.0, r.top() - 2.0), r.max + vec2(0.0, 2.0)); let q = ui.interact(b, ui.scope_id().with("more colors"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().galley(pos2(r.right() - g.size().x, r.center().y - g.size().y / 2.0), g, if q.hovered() { Color32::WHITE } else { ICE }); if q.clicked() { open = !open; ui.data_mut(|d| d.insert_temp(more, open)); }
    if open { ui.push_id("others", |ui| swatches(ui, |ui| for s in &p.more { draw(ui, s); })); }
}

// ---- favorites ----
const LATER: &str = "Your favorites could not be saved yet. If another program has the favorites file open, close it.";
/// The starred parts, and in which menus only those are shown.
#[derive(Default)]
pub(super) struct Favorites { file: Option<Likes>, keys: HashSet<Key>, files: HashSet<String>, only: Vec<Slot>, /// taken off while only favorites are shown: they stay in the list until it is built anew
    held: Vec<What>, seen: Option<(Key, Slot, String, Option<String>)>, tried: Option<std::time::Instant>, told: bool }
/// The favorites file lives beside the program; when that folder is protected, in the user's own settings folder.
fn folders() -> Vec<std::path::PathBuf> {
    let mut v = vec![]; if let Some(p) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())) { v.push(p); }
    #[cfg(windows)] if let Some(p) = std::env::var_os("APPDATA") { v.push(std::path::PathBuf::from(p).join(TITLE)); }
    #[cfg(not(windows))] if let Some(p) = std::env::var_os("HOME") { v.push(std::path::PathBuf::from(p).join(".config").join(TITLE)); }
    v
}
impl Favorites {
    /// Look the saved names up in this load order. Entries of plugins that are off stay in the file and match nothing.
    fn resolve(&mut self, db: &npcstudio::esp::Db) {
        self.keys.clear(); self.files.clear(); let Some(f) = &self.file else { return }; let at: HashMap<String, u16> = db.plugins.iter().enumerate().map(|(i, p)| (p.name.to_ascii_lowercase(), i as u16)).collect();
        for l in f.all() { match l { Like::Part(p, id) => if let Some(i) = at.get(&p.to_ascii_lowercase()) { self.keys.insert(Key { plugin: *i, id: *id }); }, Like::Paint(f) => { self.files.insert(f.clone()); } } }
    }
    /// Read the list the first time, and write again what could not be written before. True when that worked at last.
    fn tend(&mut self, db: &npcstudio::esp::Db, ctx: &Context) -> bool {
        if self.file.is_none() { let f = Likes::open(folders()); log(&format!("{} favorites", f.all().count())); if f.behind() { log("the favorites file could not be read"); } self.file = Some(f); self.resolve(db); }
        if self.file.as_ref().is_some_and(|f| f.behind()) && self.tried.is_none_or(|t| t.elapsed().as_secs() >= 3) { self.tried = Some(std::time::Instant::now()); if self.file.as_mut().unwrap().save().is_ok() { self.resolve(db); return std::mem::take(&mut self.told); } }
        if self.file.as_ref().is_some_and(|f| f.behind()) { ctx.request_repaint_after(std::time::Duration::from_secs(3)); } false
    }
    /// Which options are starred.
    pub(super) fn marks(&self, options: &[(What, String)], l: &[TintMask]) -> Vec<bool> { options.iter().map(|x| x.1 != "None" && match &x.0 { What::Part(k) => self.keys.contains(k), What::Layer(i) => l.iter().any(|m| m.index == *i && self.files.contains(&m.file)), What::None => false }).collect() }
    pub(super) fn parts(&self) -> HashSet<Key> { self.keys.clone() }
    pub(super) fn only(&self, s: Slot) -> bool { self.only.contains(&s) }
    pub(super) fn toggle(&mut self, s: Slot) { if self.only(s) { self.only.retain(|x| *x != s); } else { self.only.push(s); } self.held.clear(); }
    /// Forget what was only kept in place once the list is another one anyway.
    pub(super) fn list_of(&mut self, who: Key, s: Slot, search: &str, from: &Option<String>) { if self.seen.as_ref().is_none_or(|x| x.0 != who || x.1 != s || x.2 != search || x.3 != *from) { self.held.clear(); self.seen = Some((who, s, search.into(), from.clone())); } }
    pub(super) fn held(&self, w: &What) -> bool { self.held.contains(w) }
    /// The menu was just opened, or shows another list: start clean.
    pub(super) fn fresh(&mut self) { self.held.clear(); }
    /// Star or unstar. Returns what to tell when it could not be saved.
    pub(super) fn set(&mut self, db: &npcstudio::esp::Db, w: &What, l: &[TintMask], name: &str, on: bool) -> Option<String> {
        let like = match w { What::Part(k) => Like::part(&db.plugins[k.plugin as usize].name, k.id), What::Layer(i) => Like::paint(&l.iter().find(|m| m.index == *i)?.file), What::None => return None };
        self.held.retain(|x| x != w); if !on { self.held.push(w.clone()); }
        let r = self.file.as_mut()?.set(like, name, on); self.tried = Some(std::time::Instant::now()); self.resolve(db);
        if let Err(e) = r { log(&format!("favorites not saved: {e}")); if !std::mem::replace(&mut self.told, true) { return Some(LATER.into()); } } else { self.told = false; } None
    }
}
/// A five-pointed star, filled or only its outline.
fn star(p: &Painter, c: Pos2, r: f32, fill: Option<Color32>, line: Stroke) {
    let at = |i: usize| { let a = std::f32::consts::PI * (i as f32 / 5.0 - 0.5); c + vec2(a.cos(), a.sin()) * if i % 2 == 0 { r } else { r * 0.45 } }; let v: Vec<Pos2> = (0..10).map(at).collect();
    if let Some(f) = fill { let mut m = Mesh::default(); m.colored_vertex(c, f); for q in &v { m.colored_vertex(*q, f); } for i in 0..10u32 { m.add_triangle(0, 1 + i, 1 + (i + 1) % 10); } p.add(Shape::mesh(m)); }
    p.add(Shape::closed_line(v, line));
}
/// The star in the upper right corner of a picture. True when it was clicked.
pub(super) fn corner_star(ui: &mut Ui, card: &Response, pr: Rect, on: bool, keep: bool) -> bool {
    let b = Rect::from_min_max(pr.right_top() + vec2(-29.0, 3.0), pr.right_top() + vec2(-3.0, 29.0)); let q = ui.interact(b, card.id.with("star"), Sense::click()); if !on && !keep && !card.contains_pointer() && !q.contains_pointer() { return false; }
    let (p, c, hot) = (ui.painter(), b.center(), q.hovered()); p.circle_filled(c, 11.0, Color32::from_rgba_unmultiplied(20, 24, 28, 215)); let col = if hot { Color32::WHITE } else if on { ICE } else { TEXT }; star(p, c + vec2(0.0, 0.5), 6.5, on.then_some(if hot { Color32::WHITE } else { ICE }), Stroke::new(1.2, col));
    q.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(if on { "Remove from favorites" } else { "Add to favorites" }).clicked()
}
/// "1091 options          Favorites 12". True when Favorites was clicked.
pub(super) fn count_line(ui: &mut Ui, left: String, n: usize, on: bool) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover()); let f = FontId::proportional(12.0); let g = ui.painter().layout_no_wrap(if n > 0 { format!("Favorites {n}") } else { "Favorites".into() }, f.clone(), Color32::PLACEHOLDER);
    let b = Rect::from_min_max(pos2(r.right() - g.size().x - 28.0, r.top()), r.max); let q = ui.interact(b, ui.scope_id().with("favorites only"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand); let p = ui.painter(); p.text(r.left_center(), Align2::LEFT_CENTER, left, f, MUTED);
    if on { p.rect_filled(b, 6.0, ON); } let col = if on || q.hovered() { Color32::WHITE } else { MUTED }; star(p, pos2(b.left() + 13.0, b.center().y + 0.5), 5.0, on.then_some(ICE), Stroke::new(1.1, if on { ICE } else { col })); p.galley(pos2(b.left() + 22.0, b.center().y - g.size().y / 2.0), g, col);
    q.on_hover_text(if on { "Show everything again" } else { "Show only what you starred" }).clicked()
}
/// Why a list of favorites is empty.
pub(super) fn nothing(name: &str, n: usize, elsewhere: bool) -> String { if n > 0 { format!("{} here. Clear the search or choose From all mods.", if n == 1 { "Your favorite is not".into() } else { format!("None of your {n} favorites are") }) } else if elsewhere { format!("None of your favorites can be worn by {name}.") } else { "Nothing starred yet. Point at a picture and click the star in its corner.".into() } }
impl App {
    pub(super) fn tend_favorites(&mut self, ctx: &Context) { if let Some(c) = &self.core { if self.fav.tend(&c.game.db, ctx) && self.message.as_ref().is_some_and(|m| m.1 == LATER) { self.message = None; } } }
    /// Something of this kind is starred, only not for this person.
    pub(super) fn starred_elsewhere(&self, slot: Slot) -> bool { match slot { Slot::Part(k) => self.core.as_ref().is_some_and(|c| c.parts.iter().any(|h| h.kind == k && self.fav.keys.contains(&h.key))), Slot::Paint(_) => false, Slot::Wear(_) => false } }
}
