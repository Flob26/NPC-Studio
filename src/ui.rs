use crate::*;
use eframe::{egui::{self, *}, glow};
use npcstudio::esp::Key;
use npcstudio::{render::*, save::same_look, scene::own, tattoos, whose};
use std::collections::HashMap;
#[path = "finish.rs"] mod finish;
#[path = "walk.rs"] mod walk;
#[path = "reset.rs"] mod reset;
#[path = "crowd.rs"] mod crowd;
#[path = "notices.rs"] mod notices;
#[path = "picks.rs"] mod picks;
#[path = "choose.rs"] mod choose;
#[path = "group.rs"] mod grouping;
#[path = "shelf.rs"] mod shelf;
#[path = "copying.rs"] mod copying;
#[path = "finer.rs"] mod finer;
#[path = "letters.rs"] mod letters;
#[path = "start.rs"] mod start;
#[path = "welcome.rs"] mod welcome;
#[path = "homes.rs"] mod homes;
#[path = "whole.rs"] mod whole;
#[path = "closet.rs"] mod closet;
pub use homes::hair_seen;
pub use welcome::{moved, settled, welcome};
use picks::hair_colors;

pub const TITLE: &str = "NPC Studio";
/// What to do when the window or the preview can't be made.
pub const NO_GRAPHICS: &str = "NPC Studio needs a graphics driver with OpenGL 3.3. Install the newest driver from the maker of your graphics card (NVIDIA, AMD or Intel) and restart the PC. Over Remote Desktop and in virtual machines OpenGL is often missing.";
const BG: Color32 = Color32::from_rgb(20, 23, 26);
const PANEL: Color32 = Color32::from_rgb(27, 31, 35);
const RAISED: Color32 = Color32::from_rgb(39, 45, 51);
const LINE: Color32 = Color32::from_rgb(48, 55, 62);
const TEXT: Color32 = Color32::from_rgb(231, 233, 232);
const MUTED: Color32 = Color32::from_rgb(154, 164, 170);
const ICE: Color32 = Color32::from_rgb(143, 196, 222);
const WARN: Color32 = Color32::from_rgb(240, 158, 118);
const GOOD: Color32 = Color32::from_rgb(150, 206, 160);
/// The mod list entry for Skyrim, its add-ons and Creation Club
const SKYRIM: &str = "Skyrim";
const CARD: Vec2 = vec2(104.0, 130.0);
/// The smallest window everything fits into
const ROOM: Vec2 = vec2(980.0, 620.0);
/// The size of the window when the screen has room for it
pub const START: Vec2 = vec2(1440.0, 900.0);

/// (record index, name, left end, right end)
type Bar = (usize, &'static str, &'static str, &'static str);
const GROUPS: [(&str, Option<usize>, &[Bar]); 6] = [
    ("Nose", Some(0), &[(0, "Length", "short", "long"), (1, "Height", "low", "high")]),
    ("Eyes", Some(2), &[(7, "Height", "low", "high"), (8, "Spacing", "close", "wide"), (17, "Depth", "deep", "forward")]),
    ("Brows", None, &[(9, "Height", "low", "high"), (10, "Spacing", "close", "wide"), (11, "Depth", "back", "forward")]),
    ("Cheeks", None, &[(5, "Height", "low", "high"), (6, "Fullness", "hollow", "full")]),
    ("Mouth", Some(3), &[(12, "Height", "low", "high"), (13, "Depth", "in", "out"), (16, "Bite", "overbite", "underbite")]),
    ("Jaw and chin", None, &[(3, "Jaw width", "narrow", "wide"), (2, "Jaw height", "high", "low"), (4, "Jaw depth", "back", "forward"), (14, "Chin width", "thin", "wide"), (15, "Chin length", "short", "long")]),
];
const MAKEUP: [(u16, &str); 5] = [(1, "Lips"), (3, "Eyeliner"), (4, "Upper eye shadow"), (5, "Lower eye shadow"), (2, "Cheeks")];
const SHADING: [(u16, &str); 6] = [(13, "Forehead"), (10, "Nose"), (9, "Lower cheeks"), (8, "Laugh lines"), (11, "Chin"), (12, "Neck")];
#[derive(Clone, Copy, PartialEq, Debug)]
enum Slot { Part(u32), Paint(u16), /// clothes of one place on the body, or a whole outfit
    Wear(u8) }
impl Slot {
    fn title(self) -> &'static str { match self { Slot::Wear(p) => closet::title(p), Slot::Part(3) => "Hairstyle", Slot::Part(4) => "Beard", Slot::Part(6) => "Eyebrows", Slot::Part(2) => "Eyes", Slot::Part(_) => "Scars", Slot::Paint(14) => "Dirt", Slot::Paint(_) => "War paint and tattoos" } }
    fn camera(self) -> Camera { let c = |yaw, dist, up| Camera { yaw, pitch: 0.02, dist, pan: [0.0, up] }; match self { Slot::Part(3) => c(0.55, 57.0, 0.0), Slot::Part(4) => c(0.45, 40.0, -3.4), Slot::Part(6) => c(0.2, 25.0, 3.6), Slot::Part(2) => c(0.12, 21.0, 2.4), _ => c(0.3, 45.0, -0.2) } }
    fn hair_colored(self) -> bool { matches!(self, Slot::Part(3 | 4 | 6)) }
}
#[derive(Clone, PartialEq)]
enum What { None, Part(Key), Layer(u16) }
enum Thumb { Waiting, Ready(TextureId, glow::Texture), None }
struct Picker { slot: Slot, options: Vec<(What, String)>, from: Vec<String>, /// what the mod list calls it: all of the game's own content is one entry
    group: Vec<String>, physics: Vec<bool>, mods: Vec<(String, usize)>, thumbs: Vec<Thumb>, asked: Vec<bool>, gen: u32, search: String, scroll: bool, /// of whole outfits: how many things are in each, and their names
    sets: Vec<(usize, String)>, /// what there is to wear is still being read
    late: bool }
struct Open { key: Key, person: Person, orig: Arc<Head>, orig_drawn: Drawn, head: Head, drawn: Drawn, now: Npc, undo: Vec<Npc>, redo: Vec<Npc>, before: Option<Npc>, max: [u32; 4], colors: Vec<(Key, [f32; 3])> }
/// What the mod list above the people is set to.
#[derive(PartialEq, Eq, Hash, Clone)] enum Home { /// people this mod adds
    Adds(String), /// people whose face this mod changes
    Faces(String), /// people of a town or hold
    Place(String), /// people who wear this hair now; None: no hair at all
    Hair(Option<Key>), /// people who have a face from more than one mod
    Choice }
#[derive(PartialEq, Clone, Copy)] enum Who { People, Everyone, Edited, Fixed }
/// What is on the head on screen, the mods it comes from once they are known, and what was known before: a part that stays keeps its line meanwhile.
#[derive(Default)] struct Behind { asked: Vec<whose::Ask>, known: Option<Vec<whose::Origin>>, before: (Vec<whose::Ask>, Vec<whose::Origin>) }
impl Behind {
    fn ask(&mut self, v: Vec<whose::Ask>) { if let Some(k) = self.known.take() { self.before = (std::mem::take(&mut self.asked), k); } self.asked = v; }
    /// The line for one thing: None when there is nothing to say, empty while it is being looked for.
    fn line(&self, slot: u32) -> Option<String> {
        let a = self.asked.iter().find(|a| a.slot == slot)?; let v = match &self.known { Some(v) => v, None if self.before.0.contains(a) => &self.before.1, None => return Some(String::new()) };
        let f = v.iter().find(|f| f.slot == slot)?; match (&f.of, &f.textures) { (Some(m), Some(t)) => Some(format!("{m}, textures from {t}")), (Some(m), None) => Some(m.clone()), (None, Some(t)) => Some(format!("textures from {t}")), _ => None }
    }
}
#[derive(PartialEq, Clone, Copy)] enum Tab { Look, Shape, Outfit }
pub struct App {
    fav: picks::Favorites, /// in our mod or on the way there without having been edited: a plugin was hiding their face
    fixed: HashSet<Key>, /// people with something to take back
    edited: HashSet<Key>, reset: Option<reset::Reset>, crowd: Option<crowd::Many>, /// the faces of one person side by side, and the restyling of a whole group; while one is open it takes the place of the big preview and the right panel
    choose: Option<choose::Choose>, faced: choose::Faced, group: Option<grouping::Group>, /// RaceMenu presets, and the sliders RaceMenu's mods add once they were read
    shelf: Option<shelf::Shelf>, copying: Option<copying::Copying>, finer: finer::Finer, sliders: Option<Arc<npcstudio::preset::Sliders>>,
    rx: mpsc::Receiver<Done>, tx: mpsc::Sender<Done>, queue: Arc<Queue>, core: Option<Arc<Core>>, error: Option<String>, r: Renderer, target: Option<(Target, TextureId)>,
    thumbs: HashMap<Key, Thumb>, ready: Vec<(Key, Box<Head>, Files)>, choices: Vec<(u32, usize, Box<Head>, Files, bool, Option<Camera>)>, open: Option<Open>, picker: Option<Picker>, gen: u32, palette: Option<u16>, tab: Tab, /// only show parts from this mod in the pickers
    part_mod: Option<String>, /// what is on the head on screen, and the mods it comes from once they are known
    behind: Behind, /// people whose face a later plugin hides
    misfits: Vec<Key>,
    whole: whole::Whole, closet: closet::Closet, loading: Option<Key>, cam: Camera, cam_to: Camera, light: Light, search: String, who: Who, /// show only some of the people
    home: Option<Home>, list: Vec<usize>, dirty: bool, homes: Vec<(Home, usize)>, menu: homes::Menu,
    drawn_state: Option<(Camera, Light, i32, i32, bool)>, compare: bool, saving: Option<(usize, usize)>, message: Option<(bool, String)>, closing: bool, close_after: bool, ctx: Context, finish: Option<finish::Finish>, /// what the running save was given, and everyone saved since the start
    sent: HashMap<Key, Npc>, session: HashSet<Key>, shot: Option<(String, u32)>, start: std::time::Instant, /// next and previous person: direction, scroll the list to them, people without a face, and a mod filter this person has no parts for
    letters: letters::Letters, /// how large the user wants everything, with Ctrl and plus or minus
    zoom: f32, /// mistakes in a row, frame after frame
    stumbles: u8, placed: bool, /// before the load order is read
    front: welcome::Front, welcome: Option<welcome::Welcome>, /// how the mod manager has our mod at the moment, when it was looked at, and what the last save needs
    outside: Option<Outside>, looking: bool, looked: Option<std::time::Instant>, needs: Option<Vec<String>>, walk: i32, follow: bool, scrolled: f32, faceless: HashSet<Key>, held_mod: Option<String>, notices: Vec<notices::Notice>, hushed: Vec<notices::Kind>,
}
fn display(size: f32) -> FontId { FontId::new(size, FontFamily::Name("display".into())) }
fn bold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("bold".into())) }
/// The typefaces of the program; `more` has letters that these do not.
fn fonts(more: &[(String, Arc<FontData>)]) -> FontDefinitions {
    let mut f = FontDefinitions::default();
    for (n, b) in [("inter", include_bytes!("../assets/Inter-Regular.otf").as_slice()), ("bold", include_bytes!("../assets/Inter-SemiBold.otf")), ("display", include_bytes!("../assets/InterDisplay-SemiBold.otf"))] { f.font_data.insert(n.into(), Arc::new(FontData::from_static(b))); }
    let mut back = f.families[&FontFamily::Proportional].clone(); for (n, d) in more { f.font_data.insert(n.clone(), d.clone()); back.push(n.clone()); }
    for (fam, n) in [(FontFamily::Proportional, "inter"), (FontFamily::Name("bold".into()), "bold"), (FontFamily::Name("display".into()), "display")] { let mut v = vec![n.to_string()]; v.extend(back.clone()); f.families.insert(fam, v); } f
}
fn style(ctx: &Context) {
    ctx.set_fonts(fonts(&[])); ctx.set_theme(Theme::Dark); ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.all_styles_mut(|s| {
        s.text_styles = [(TextStyle::Heading, display(22.0)), (TextStyle::Body, FontId::proportional(14.0)), (TextStyle::Button, FontId::proportional(14.0)), (TextStyle::Small, FontId::proportional(12.0)), (TextStyle::Monospace, FontId::monospace(13.0))].into();
        s.spacing.item_spacing = vec2(8.0, 8.0); s.spacing.button_padding = vec2(12.0, 6.0); s.spacing.interact_size.y = 30.0;
        let v = &mut s.visuals; v.panel_fill = PANEL; v.window_fill = PANEL; v.extreme_bg_color = Color32::from_rgb(17, 20, 23); v.selection.bg_fill = Color32::from_rgb(52, 84, 102); v.selection.stroke = Stroke::new(1.0, ICE); v.hyperlink_color = ICE;
        let r = CornerRadius::same(6);
        for (w, bg, fg) in [(&mut v.widgets.inactive, RAISED, TEXT), (&mut v.widgets.hovered, Color32::from_rgb(52, 60, 67), Color32::WHITE), (&mut v.widgets.active, Color32::from_rgb(62, 72, 80), Color32::WHITE), (&mut v.widgets.open, RAISED, TEXT)] { w.bg_fill = bg; w.weak_bg_fill = bg; w.bg_stroke = Stroke::NONE; w.fg_stroke = Stroke::new(1.0, fg); w.corner_radius = r; w.expansion = 0.0; }
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT); v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE); v.widgets.hovered.bg_stroke = Stroke::NONE; v.widgets.active.bg_stroke = Stroke::NONE;
    });
}
/// Centre-zero slider. Double-click returns to the middle.
fn slider(ui: &mut Ui, v: &mut f32, lo: f32, hi: f32, name: &str, a: &str, b: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click_and_drag());
    let p = ui.painter(); let y = rect.top() + 27.0; let (x0, x1) = (rect.left() + 6.0, rect.right() - 6.0);
    if let Some(m) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) { let mut n = lo + ((m.x - x0) / (x1 - x0)).clamp(0.0, 1.0) * (hi - lo); if lo < 0.0 && n.abs() < 0.03 { n = 0.0; } if n != *v { *v = n; r.mark_changed(); } }
    if r.double_clicked() { *v = if lo < 0.0 { 0.0 } else { (lo + hi) / 2.0 }; r.mark_changed(); }
    let hot = r.hovered() || r.dragged(); let at = |v: f32| x0 + (v.clamp(lo, hi) - lo) / (hi - lo) * (x1 - x0);
    p.text(pos2(rect.left(), rect.top() + 9.0), Align2::LEFT_CENTER, name, FontId::proportional(13.5), TEXT);
    let mid = if lo < 0.0 { 0.0 } else { lo }; let show = if lo < 0.0 { if v.abs() < 0.005 { String::new() } else { format!("{} {:.0}", if *v < 0.0 { a } else { b }, v.abs() * 100.0) } } else { format!("{:.0}", *v) };
    p.text(pos2(rect.right(), rect.top() + 9.0), Align2::RIGHT_CENTER, show, FontId::proportional(12.5), MUTED);
    p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(3.0, LINE)); if lo < 0.0 { p.line_segment([pos2(at(0.0), y - 4.0), pos2(at(0.0), y + 4.0)], Stroke::new(1.0, MUTED)); }
    p.line_segment([pos2(at(mid), y), pos2(at(*v), y)], Stroke::new(3.0, ICE)); p.circle(pos2(at(*v), y), if hot { 7.5 } else { 6.5 }, if hot { Color32::WHITE } else { TEXT }, Stroke::new(2.0, PANEL));
    r.on_hover_cursor(CursorIcon::PointingHand)
}
/// ◀ Shape 4 of 30 ▶
fn stepper(ui: &mut Ui, label: &str, value: &str, enabled: bool) -> i32 {
    let mut d = 0;
    ui.horizontal(|ui| { ui.label(label); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { ui.add_enabled_ui(enabled, |ui| {
        if arrow(ui, true).clicked() { d = 1; }
        ui.add_sized([ui.available_width() - 38.0, 28.0], Label::new(RichText::new(value).color(TEXT)).truncate());
        if arrow(ui, false).clicked() { d = -1; } }); }); });
    d
}
fn arrow(ui: &mut Ui, right: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click()); let v = ui.style().interact(&r); ui.painter().rect_filled(rect, 6.0, v.bg_fill);
    let c = rect.center(); let s = if right { 1.0 } else { -1.0 }; ui.painter().line(vec![c + vec2(-2.5 * s, -5.0), c + vec2(2.5 * s, 0.0), c + vec2(-2.5 * s, 5.0)], Stroke::new(1.8, v.fg_stroke.color)); r
}
fn chip(ui: &mut Ui, on: bool, text: &str) -> bool { ui.add(Button::new(RichText::new(text).size(13.0).color(if on { Color32::WHITE } else { MUTED })).fill(if on { Color32::from_rgb(52, 84, 102) } else { Color32::TRANSPARENT }).corner_radius(6)).clicked() }
/// HairFemaleNord02 -> Nord 02, femaleheadnordwarpaint_01 -> Nord 01
fn pretty(edid: &str) -> String {
    let mut t = edid.to_string(); for (a, b) in [("khajiitpaint", "Paint"), ("khajiitstripes", "Stripes"), ("argonianstripes", "Stripes"), ("argoniandirt", "Dirt"), ("headdirt", "Dirt"), ("blackblood", "Black-Blood "), ("darkelf", "Dark Elf "), ("highelf", "High Elf ")] { t = t.replace(a, b); }
    for w in ["Khajiit", "Argonian", "HairLine", "Hair", "Female", "Male", "Eyebrows", "Brows", "Eyes", "Marks", "Humanoid", "Human", "Beard", "femalehead", "malehead", "warpaint", "tattoo"] { t = t.replace(w, ""); }
    let mut s = String::new(); let mut last = ' ';
    for c in t.replace('_', " ").chars() { if (c.is_uppercase() && last.is_lowercase()) || (c.is_ascii_digit() && last.is_alphabetic()) || (c.is_alphabetic() && last.is_ascii_digit()) { s.push(' '); } s.push(c); last = c; }
    let mut p: Vec<&str> = s.split_whitespace().collect(); if p.len() > 1 && p[0].chars().all(|c| c.is_ascii_digit()) { let n = p.remove(0); p.push(n); } let s = p.join(" "); if s.is_empty() { return edid.into(); } if s.chars().all(|c| c.is_ascii_digit() || c == ' ') { return format!("Style {s}"); } let mut c = s.chars(); c.next().unwrap().to_uppercase().collect::<String>() + c.as_str()
}
fn part_name(h: &HeadPart) -> String { if h.no_scar() { return "None".into(); } if h.kind == 5 { return pretty(&h.edid); } pretty(if h.name.len() < 3 { &h.edid } else { &h.name }) }
/// The part on their head: their own, or the one their race gives everyone.
fn worn(db: &npcstudio::esp::Db, o: &Open, n: &Npc, kind: u32) -> Option<Key> { own(db, &o.orig, n, kind).or_else(|| o.orig.race.sex[n.female as usize].parts.iter().map(|p| p.1).find(|k| head_part(db, *k).is_some_and(|h| h.kind == kind))) }
/// An untouched face can wear something else than its record says: name what is seen.
fn shown(db: &npcstudio::esp::Db, o: &Open, kind: u32) -> Option<Key> { if scene::worn_in(db, &o.orig, &o.now, kind) != scene::worn_in(db, &o.orig, &o.orig.npc, kind) { return None; } let v: Vec<Key> = o.orig.pieces.iter().filter(|p| p.slot == kind).filter_map(|p| p.part.as_ref()).filter(|q| q.kind == kind && q.flags & 8 == 0).map(|q| q.key).collect(); if worn(db, o, &o.now, kind).is_some_and(|w| v.contains(&w)) { None } else { v.first().copied() } }
fn swatch(ui: &mut Ui, c: [f32; 3], on: bool, hint: &str) -> Response { let (r, q) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click()); let c = c.map(|x| (x * 255.0) as u8); ui.painter().rect_filled(r, 4.0, Color32::from_rgb(c[0], c[1], c[2])); if on { ui.painter().rect_stroke(r.expand(1.5), 5.0, Stroke::new(2.0, ICE), StrokeKind::Outside); } else if q.hovered() { ui.painter().rect_stroke(r, 4.0, Stroke::new(1.0, TEXT), StrokeKind::Inside); } if hint.is_empty() { q } else { q.on_hover_text(hint) } }
fn swatches(ui: &mut Ui, add: impl FnOnce(&mut Ui)) { ui.scope(|ui| { ui.spacing_mut().interact_size.y = 18.0; ui.spacing_mut().item_spacing = vec2(4.0, 4.0); ui.horizontal_wrapped(|ui| add(ui)); }); }
/// Section title with a Reset link that shows only when something in it was changed.
fn section(ui: &mut Ui, name: &str, changed: bool, open: bool, add: impl FnOnce(&mut Ui)) -> bool {
    let mut reset = false; let id = ui.make_persistent_id(name); let mut st = collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click()); if r.clicked() { st.toggle(ui); }
    let t = st.openness(ui.ctx()); let c = pos2(rect.left() + 6.0, rect.center().y); let rot = emath::Rot2::from_angle(t * std::f32::consts::FRAC_PI_2); let col = if r.hovered() { Color32::WHITE } else { TEXT };
    ui.painter().add(epaint::PathShape::line([vec2(-2.5, -4.5), vec2(2.5, 0.0), vec2(-2.5, 4.5)].iter().map(|v| c + rot * *v).collect(), Stroke::new(1.8, col))); ui.painter().text(pos2(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, name, bold(15.0), col);
    if changed { let b = Rect::from_min_max(pos2(rect.right() - 52.0, rect.top() + 3.0), pos2(rect.right(), rect.bottom() - 3.0)); let q = ui.interact(b, id.with("reset"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand); ui.painter().text(b.right_center(), Align2::RIGHT_CENTER, "Reset", FontId::proportional(13.0), if q.hovered() { Color32::WHITE } else { ICE }); reset = q.clicked(); }
    ui.add_space(-6.0); st.show_body_unindented(ui, |ui| { add(ui); }); ui.add_space(4.0); reset
}
/// "Style  Nord 02 >" row that opens a picker. `from`: the mod it comes from, as a second line; empty while it is being looked for.
fn chooser(ui: &mut Ui, value: &str, from: Option<&str>, active: bool) -> bool {
    let (rect, mut r) = ui.allocate_exact_size(vec2(ui.available_width(), if from.is_some() { 48.0 } else { 36.0 }), Sense::click()); let v = ui.style().interact(&r); ui.painter().rect(rect, 6.0, if active { Color32::from_rgb(52, 84, 102) } else { v.bg_fill }, Stroke::NONE, StrokeKind::Inside);
    let mut j = text::LayoutJob::simple_singleline(value.into(), FontId::proportional(14.0), Color32::WHITE); j.wrap = text::TextWrapping::truncate_at_width(rect.width() - 96.0); let g = ui.painter().layout_job(j); let y = rect.center().y - if from.is_some() { 9.0 } else { 0.0 }; ui.painter().galley(pos2(rect.left() + 12.0, y - g.size().y / 2.0), g, TEXT);
    if let Some(f) = from.filter(|f| !f.is_empty()) { let mut j = text::LayoutJob::simple_singleline(f.into(), FontId::proportional(12.5), if active { TEXT } else { MUTED }); j.wrap = text::TextWrapping::truncate_at_width(rect.width() - 96.0); let g = ui.painter().layout_job(j); let cut = g.elided; ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y + 9.0 - g.size().y / 2.0), g, MUTED); if cut { r = r.on_hover_text(f); } }
    ui.painter().text(pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, if active { "Choosing" } else { "Choose" }, FontId::proportional(13.0), if active { TEXT } else { ICE }); r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn commit(o: &mut Open, before: Npc) { if !same_look(&before, &o.now) { o.undo.push(before); o.redo.clear(); if o.undo.len() > 200 { o.undo.remove(0); } } }
/// The paint of one kind that they wear and that the window names.
fn on_top<'a>(l: &'a [TintMask], n: &Npc) -> Option<&'a TintMask> { l.iter().find(|m| n.tints.iter().any(|t| t.index == m.index && t.value > 0.0)) }
fn layers(o: &Open, kind: u16) -> Vec<TintMask> {
    let mut v: Vec<TintMask> = o.orig.race.sex[o.now.female as usize].tints.iter().filter(|m| m.kind == kind && !m.file.is_empty()).cloned().collect(); if kind != 7 { return v; }
    // tattoos from RaceMenu come without colors: offer those of the war paint
    let colors = v.first().map(|m| m.presets.clone()).unwrap_or_default(); v.extend(o.orig.race.more.iter().map(|m| TintMask { presets: colors.clone(), ..m.clone() })); v
}
fn paint_name(m: &TintMask) -> String { if m.name.trim().is_empty() || m.name.starts_with('$') { pretty(m.file.rsplit('\\').next().unwrap_or("").trim_end_matches(".dds")) } else { m.name.trim().into() } }
fn tint(n: &mut Npc, m: &TintMask, db: &npcstudio::esp::Db) -> usize { if let Some(i) = n.tints.iter().position(|t| t.index == m.index) { return i; } let c = if m.kind == tattoos::PICTURE { Some([1.0; 3]) } else if tattoos::added(m.index) { Some([0.08; 3]) } else { None }.or_else(|| color(db, m.default)).or_else(|| m.presets.first().and_then(|p| color(db, p.0))).unwrap_or([0.3, 0.05, 0.05]); let c = c.map(|v| (v * 255.0) as u8); n.tints.push(Tint { index: m.index, color: [c[0], c[1], c[2], 0], value: 0.0, preset: -1 }); n.tints.len() - 1 }
impl App {
    pub fn new(cc: &eframe::CreationContext, rx: mpsc::Receiver<Done>, tx: mpsc::Sender<Done>, queue: Arc<Queue>) -> Result<App, String> {
        style(&cc.egui_ctx); let gl = cc.gl.as_ref().ok_or("There is no OpenGL.")?; let r = Renderer::new(gl).inspect_err(|e| log(e))?; log(&format!("graphics: {}", r.about));
        Ok(App { closet: Default::default(), crowd: None, fav: Default::default(), copying: None, finer: Default::default(), r, rx, tx, queue, core: None, error: None, target: None, thumbs: HashMap::new(), ready: vec![], choices: vec![], open: None, picker: None, gen: 0, palette: None, tab: Tab::Look, part_mod: arg("--mod"), behind: Default::default(), misfits: vec![], whole: whole::Whole::new(arg("--whole").is_some()), loading: None, cam: Camera::default(), cam_to: Camera::default(), light: Light::Studio, search: arg("--search").unwrap_or_default(), who: Who::People, home: None, list: vec![], dirty: true, homes: vec![], menu: Default::default(), drawn_state: None, compare: false, saving: None, message: None, closing: false, close_after: false, ctx: cc.egui_ctx.clone(), finish: None, sent: HashMap::new(), session: HashSet::new(), shot: arg("--shot").map(|s| (s, 0)), start: std::time::Instant::now(), letters: Default::default(), zoom: 1.0, stumbles: 0, placed: false, front: if greets() { welcome::Front::Looking } else { welcome::Front::Gone }, welcome: None, outside: None, looking: false, looked: None, needs: None, walk: 0, follow: false, scrolled: 0.0, faceless: HashSet::new(), held_mod: None, notices: vec![], hushed: vec![], fixed: HashSet::new(), edited: HashSet::new(), reset: None, choose: None, faced: Default::default(), group: None, shelf: None, sliders: None })
    }
    /// The window is made for at least ROOM. On a smaller or strongly magnified screen everything gets a little smaller instead of being cut off.
    fn fit(&mut self, ctx: &Context) {
        use egui::gui_zoom::kb_shortcuts::*; let (up, down, back) = ctx.input_mut(|i| (i.consume_shortcut(&ZOOM_IN) || i.consume_shortcut(&ZOOM_IN_SECONDARY), i.consume_shortcut(&ZOOM_OUT), i.consume_shortcut(&ZOOM_RESET)));
        let now = ctx.zoom_factor(); let size = ctx.content_rect().size() * now; if size.x < 60.0 || size.y < 60.0 { return; } // minimized
        // the size it starts with would reach under the taskbar or past the edges: take all the room there is
        if !self.placed { if let Some(m) = ctx.input(|i| i.viewport().monitor_size).map(|m| m * now) { self.placed = true; if m.x < START.x + 30.0 || m.y < START.y + 90.0 { ctx.send_viewport_cmd(ViewportCommand::Maximized(true)); } } }
        let room = if self.core.is_none() { vec2(640.0, 440.0) } else { ROOM }; let most = (size.x / room.x).min(size.y / room.y); if back { self.zoom = 1.0; } else if up || down { self.zoom = ((self.zoom.min(most) * 10.0).round() / 10.0 + if up { 0.1 } else { -0.1 }).clamp(0.6, most.clamp(1.0, 3.0)); }
        let want = self.zoom.min(most).max(0.4); if (want - now).abs() > 0.004 { ctx.set_zoom_factor(want); ctx.request_repaint(); }
    }
    /// The newest job is done first, but opening someone goes before all previews.
    fn push(&self, j: Job) { { let mut q = self.queue.jobs.lock().unwrap(); let at = if matches!(j, Job::Open(_)) { None } else { q.iter().position(|j| matches!(j, Job::Open(_))) }; let at = at.unwrap_or(q.len()); q.insert(at, j); } self.queue.bell.notify_one(); }
    fn choose(&mut self, k: Key) { if self.saving.is_some() { return; } self.walk = 0; self.follow = false; self.loading = Some(k); self.queue.jobs.lock().unwrap().retain(|j| !matches!(j, Job::Open(_))); self.push(Job::Open(k)); }
    fn note(&self, f: &Files) { let mut h = self.queue.have.lock().unwrap(); if h.len() > 6000 { h.clear(); } for k in f.keys() { h.insert((k.clone(), true)); } }
    /// Remember an edit so it survives switching to someone else, and refresh their card.
    fn keep(&mut self, gl: &glow::Context, frame: &mut eframe::Frame) {
        let (Some(c), Some(o)) = (&self.core, &self.open) else { return }; let was = c.saved.lock().unwrap().get(&o.key).cloned().unwrap_or_else(|| o.orig.npc.clone());
        { let mut p = c.pending.lock().unwrap(); if same_look(&was, &o.now) && !c.store.pick_moved(o.key) && !(o.orig.fix.is_some() && p.contains_key(&o.key) && !self.misfits.contains(&o.key) && !c.saved.lock().unwrap().contains_key(&o.key)) { p.remove(&o.key); } else { p.insert(o.key, o.now.clone()); } }
        let t = self.r.target(gl, 240, 300); self.r.draw(gl, &o.head, &o.drawn, &t, CARD_CAM, Light::Studio, false); self.r.free_target(gl, &t, false); let id = frame.register_native_glow_texture(t.tex); let k = o.key; self.set_thumb(gl, k, Thumb::Ready(id, t.tex)); self.drawn_state = None; self.dirty = true;
    }
    fn set_thumb(&mut self, gl: &glow::Context, k: Key, t: Thumb) { if let Some(Thumb::Ready(_, x)) = self.thumbs.insert(k, t) { unsafe { use glow::HasContext; gl.delete_texture(x) } } }
    fn close_picker(&mut self, gl: &glow::Context) { self.held_mod = None; if let Some(p) = self.picker.take() { for t in p.thumbs { if let Thumb::Ready(_, x) = t { unsafe { use glow::HasContext; gl.delete_texture(x) } } } } self.choices.clear(); self.queue.jobs.lock().unwrap().retain(|j| !matches!(j, Job::Choice(..) | Job::Clothes(..))); }
    fn receive(&mut self, gl: &glow::Context, frame: &mut eframe::Frame) {
        self.settle(gl, frame); self.late_faces(gl);
        while let Ok(d) = self.rx.try_recv() { match d {
            Done::Failed(e) => { log(&format!("could not start: {e}")); self.letters.need(&e); self.error = Some(e); }
            Done::Step(a, b) => self.saving = Some((a, b)),
            Done::Saved(r) => { self.saving = None; match r {
                Ok(r) => self.saved(r),
                Err(e) => { log(&format!("save failed: {e}")); if let Some(f) = &mut self.finish { f.failed = Some(e); } else { self.message = Some((false, format!("Not saved. {}. Your changes are still here.", e.trim_end_matches('.')))); } self.close_after = false; } } }
            Done::Checked(r) => self.checked(r),
            Done::Apply(f) => f(self, gl, frame),
            Done::Misfits(v) => { let Some(c) = self.core.clone() else { continue }; let s = c.saved.lock().unwrap(); self.misfits = v.into_iter().filter(|k| !s.contains_key(k)).collect(); }
            Done::Ready(c) if c.people.is_empty() || c.game.vfs.archives.is_empty() && !c.people.iter().any(|p| p.named) => { let g = &c.game; let e = if g.db.plugin_index("Skyrim.esm").is_none() { "Skyrim's own files (Skyrim.esm) could not be read, so there is nobody to show. Start the game once from its launcher, and check that the game folder is complete.".to_string() } else if g.vfs.archives.is_empty() { "None of Skyrim's .bsa files were found in its Data folder, so there are no faces to show. Check that the game is complete: in Steam, right-click Skyrim, then Properties, Installed Files, Verify integrity.".to_string() } else { format!("Nobody was found in your load order ({} plugins).", g.db.plugins.len()) }; let e = g.vfs.problems.iter().chain(&g.db.problems).take(4).fold(e, |e, p| format!("{e}\n{p}")); log(&e); self.letters.need(&e); self.error = Some(e); }
            Done::Ready(c) => { self.letters.need_all(c.people.iter().flat_map(|p| [p.name.as_str(), p.race.as_str(), p.edid.as_str()]).chain(c.parts.iter().flat_map(|p| [p.name.as_str(), p.edid.as_str()])).chain(c.game.db.plugins.iter().map(|p| p.name.as_str())).chain(c.places.values().flatten().map(|p| p.0.as_str())).chain(c.faces.values().flatten().map(|f| f.as_str())));
                self.home = arg("--home").map(|h| if c.game.official(&h) { Home::Adds(SKYRIM.into()) } else { let h = c.game.db.plugins.iter().find(|p| p.name.eq_ignore_ascii_case(&h)).map(|p| p.name.clone()).unwrap_or(h); let adds = c.people.iter().any(|p| p.home == h); if adds { Home::Adds(h) } else { Home::Faces(h) } });
                let k = arg("--open").and_then(|w| c.people.iter().find(|p| p.edid.eq_ignore_ascii_case(&w)).map(|p| p.key)); if notices::faked("misfits") { self.misfits = c.people.iter().filter(|p| p.face.is_some()).take(3).map(|p| p.key).collect(); } self.core = Some(c); self.push(homes::look_up()); self.recheck(None); self.look_outside(); if let Some(k) = k { self.choose(k); } self.dirty = true; }
            Done::Thumb(k, None) => self.set_thumb(gl, k, Thumb::None),
            Done::Thumb(k, Some((h, _))) if self.core.as_ref().and_then(|c| c.look(k)).is_some_and(|n| !same_look(&n, &h.npc)) => self.push(Job::Thumb(k)), // begun before their look changed
            Done::Thumb(k, Some((h, f))) => self.ready.push((k, h, f)),
            Done::Choice(g, i, r) => if let Some(p) = self.picker.as_mut().filter(|p| p.gen == g) { match r { Some((h, f, y, at)) => self.choices.push((g, i, h, f, y, at)), None => p.thumbs[i] = Thumb::None } },
            Done::Open(k, None) => if self.loading == Some(k) { self.no_face(k); },
            Done::Open(k, Some((orig, h, f))) => { if self.loading != Some(k) { continue; } self.loading = None; let first = self.open.is_none(); let held = self.hold(); self.close_picker(gl); self.hush(notices::Kind::Info); self.palette = None; self.r.add_files(gl, &f, false); self.r.trim(gl, false, 120);
                let c = self.core.clone().unwrap(); let (mut orig, mut h) = (orig, h); notices::test_person(&c, k, &mut orig, &mut h); let person = c.people.iter().find(|p| p.key == k).cloned().unwrap(); let (drawn, orig_drawn) = (self.r.upload(gl, &h), self.r.upload(gl, &orig)); if let Some(o) = self.open.take() { self.r.free(gl, o.drawn); self.r.free(gl, o.orig_drawn); } self.whole_left(gl);
                let mut max = [0; 4]; if let Some(t) = h.pieces.iter().find_map(|p| p.part.as_ref().filter(|q| q.kind == 1)).and_then(|q| c.cache.tri(&c.game.vfs, &q.tris[2])) { for m in t.morphs.keys() { for i in [0, 2, 3] { if let Some(n) = m.strip_prefix(&PRESETS[i].to_ascii_lowercase()).and_then(|n| n.parse::<u32>().ok()) { max[i] = max[i].max(n); } } } }
                let mut colors: Vec<(Key, [f32; 3])> = h.race.sex[h.npc.female as usize].hair_colors.iter().filter_map(|k| color(&c.game.db, *k).map(|c| (*k, c))).collect(); colors.sort_by(|a, b| a.1.iter().sum::<f32>().total_cmp(&b.1.iter().sum()).then(a.0.cmp(&b.0))); colors.dedup_by_key(|c| c.0);
                let mut now = h.npc.clone(); now.sliders.resize(19, 0.0); self.open = Some(Open { key: k, person, now, orig, orig_drawn, head: *h, drawn, undo: self.faced.past.take().filter(|p| p.0 == k).map(|p| p.1).unwrap_or_default(), redo: vec![], before: None, max, colors }); self.drawn_state = None; if let Some(h) = held { self.reopen(gl, h); }
                if let Some(s) = arg("--pick").filter(|_| first) { let s = match s.as_str() { "outfit" => Slot::Wear(closet::ALL), "body" => Slot::Wear(1), "feet" => Slot::Wear(3), "hat" => Slot::Wear(0), "neck" => Slot::Wear(4), "ring" => Slot::Wear(5), "back" => Slot::Wear(6), "hands" => Slot::Wear(2), "other" => Slot::Wear(7), "beard" => Slot::Part(4), "brows" => Slot::Part(6), "eyes" => Slot::Part(2), "scars" => Slot::Part(5), "paint" => Slot::Paint(7), _ => Slot::Part(3) }; self.open_picker(gl, s); } if first && arg("--tab").as_deref() == Some("shape") { self.tab = Tab::Shape; } if first && arg("--tab").as_deref() == Some("outfit") { self.tab = Tab::Outfit; self.whole.on = true; } if first && arg("--faces").is_some() { self.open_choose(gl); } if first && arg("--presets").is_some() { self.open_shelf(gl); } if first && arg("--copy").is_some() { self.faced.copy = true; } if first && arg("--high").is_some() { if let Some(k) = self.target() { self.make_finer(k); } } }
        } }
        let t0 = std::time::Instant::now();
        while t0.elapsed().as_millis() < 9 { // previews are drawn a few at a time so the window stays smooth
            if let Some((g, i, h, f, y, at)) = self.choices.pop() { if !self.picker.as_ref().is_some_and(|p| p.gen == g) { continue; } self.picker.as_mut().unwrap().physics[i] = y; let cam = at.unwrap_or_else(|| self.picker.as_ref().unwrap().slot.camera()); let t = self.little(gl, &h, &f, cam, at.is_some()); let id = frame.register_native_glow_texture(t); if let Thumb::Ready(_, x) = std::mem::replace(&mut self.picker.as_mut().unwrap().thumbs[i], Thumb::Ready(id, t)) { unsafe { use glow::HasContext; gl.delete_texture(x) } } }
            else if let Some((k, h, f)) = self.ready.pop() { let t = self.little(gl, &h, &f, CARD_CAM, false); let id = frame.register_native_glow_texture(t); self.set_thumb(gl, k, Thumb::Ready(id, t)); } else { break }
        }
        let gone = self.r.trim(gl, true, 900); if !gone.is_empty() { let mut h = self.queue.have.lock().unwrap(); for f in gone { h.remove(&(f, true)); } }
    }
    fn little(&mut self, gl: &glow::Context, h: &Head, f: &Files, cam: Camera, whole: bool) -> glow::Texture { self.r.add_files(gl, f, true); self.note(f); let mut d = self.r.upload(gl, h); d.whole = whole; let t = self.r.target(gl, 240, 300); self.r.draw(gl, h, &d, &t, cam, Light::Studio, true); self.r.free(gl, d); self.r.free_target(gl, &t, false); t.tex }
    fn refilter(&mut self) {
        let Some(c) = &self.core else { return }; let q = self.search.to_lowercase(); let w: Vec<&str> = q.split_whitespace().collect(); let (s, p) = (c.saved.lock().unwrap(), c.pending.lock().unwrap());
        self.fixed = s.iter().filter(|x| !p.contains_key(x.0)).map(|x| (x, false)).chain(p.iter().map(|x| (x, true))).filter(|((k, n), w)| scene::only_fixed(&c.game.db, &c.store, **k, n, *w)).map(|x| *x.0.0).collect(); let fixed = &self.fixed;
        self.edited = s.iter().filter(|x| !p.contains_key(x.0)).chain(p.iter()).filter(|(k, n)| !fixed.contains(k) && !App::is_back(c, **k, n) && !self.faced.undo.iter().flatten().any(|s| s.all == Some(choose::Crowd::Reset) && s.key == **k && s.after.as_ref().is_some_and(|a| same_look(a, n)))).map(|x| *x.0).collect();
        let who = self.who; let fit = self.copying.as_ref().map(|c| &c.fit); let shown = |x: &Person| fit.is_none_or(|f| f.contains(&x.key)) && match who { Who::Everyone => true, Who::People => x.named && x.unique, Who::Edited => (s.contains_key(&x.key) || p.contains_key(&x.key)) && !fixed.contains(&x.key), Who::Fixed => fixed.contains(&x.key) };
        let choice = |k: &Key| c.faces.get(k).is_some_and(|v| v.len() > 1); let hair = self.menu.wear(c, &p, &s); let found = |x: &Person| w.iter().all(|y| x.search.contains(y)); let mut m: HashMap<Home, (usize, usize)> = HashMap::new(); // everyone behind an entry, and those the search leaves: that is what a click on it shows
        for (i, x) in c.people.iter().enumerate().filter(|(_, x)| shown(x)) { let hit = found(x) as usize; let mut add = |h: Home| { let n = m.entry(h).or_default(); n.0 += 1; n.1 += hit; }; add(Home::Adds(group(x).into())); if let Some(f) = &x.face { add(Home::Faces(f.clone())); } if choice(&x.key) { add(Home::Choice); } if let Some(h) = hair.get(i) { add(Home::Hair(*h)); } for p in c.places.get(&x.key).into_iter().flatten() { add(Home::Place(p.0.clone())); } }
        let mut v: Vec<(Home, usize)> = m.iter().filter(|(h, n)| !matches!(h, Home::Place(_)) || n.0 > 3 || self.home.as_ref() == Some(*h)).map(|(h, n)| (h.clone(), n.0)).collect();
        if let Some(h) = self.home.as_ref().filter(|h| !v.iter().any(|x| x.0 == **h)) { v.push((h.clone(), 0)); } self.menu.sort(&mut v); for x in &mut v { x.1 = m.get(&x.0).map_or(0, |n| n.1); } self.homes = v;
        self.list = c.people.iter().enumerate().filter(|(i, x)| shown(x) && self.home.as_ref().is_none_or(|h| match h { Home::Adds(h) => group(x) == h, Home::Faces(h) => x.face.as_ref() == Some(h), Home::Place(p) => c.places.get(&x.key).is_some_and(|v| v.iter().any(|q| q.0 == *p)), Home::Choice => choice(&x.key), Home::Hair(h) => hair.get(*i) == Some(h) }) && found(x)).map(|x| x.0).collect(); self.dirty = false;
    }
    fn save_all(&mut self, ctx: &Context) {
        let Some(c) = self.core.clone() else { return }; let edits = c.pending.lock().unwrap().clone(); if (edits.is_empty() && !c.store.safe.asked()) || self.saving.is_some() || self.open.as_ref().is_some_and(|o| o.before.is_some()) { return; } self.sent = edits.clone(); self.saving = Some((0, edits.len())); self.message = None; let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || { let saved = c.saved.lock().unwrap().clone(); let step = { let (tx, ctx) = (Mutex::new(tx.clone()), ctx.clone()); move |a, b| { let _ = tx.lock().unwrap().send(Done::Step(a, b)); ctx.request_repaint(); } };
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| save::save(&c.game, &c.cache, &c.store, &saved, &edits, &step))).unwrap_or_else(|_| Err("Something unexpected went wrong; details are in NPC Studio log.txt.".into())); let _ = tx.send(Done::Saved(r)); ctx.request_repaint(); });
    }
    // ---- left side ----
    fn gallery(&mut self, ui: &mut Ui, gl: &glow::Context) {
        let c = self.core.clone().unwrap();
        let before = self.copying.is_some(); if before && !self.copying_head(ui) { return; } let copying = self.copying.is_some();
        ui.add_space(6.0); if ui.add(TextEdit::singleline(&mut self.search).hint_text("Search name, race or mod").desired_width(f32::INFINITY).margin(vec2(10.0, 8.0))).changed() { self.dirty = true; let l = &mut self.letters; l.need(&self.search); }
        ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 4.0; for (w, n) in [(Who::People, "Named people"), (Who::Everyone, "Everyone"), (Who::Edited, "Edited"), (Who::Fixed, "Fixed")] { if w == Who::Fixed && self.fixed.is_empty() && self.who != w { continue; } if chip(ui, self.who == w, n) { self.who = w; self.dirty = true; } } });
        self.filter(ui);
        { static MO2: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); if start::way(&c) == By::Other && *MO2.get_or_init(mo2_running) { ui.add_space(4.0); banner(ui, WARN, "Not started from MO2, so your MO2 mods are not shown."); } }
        if self.dirty { self.refilter(); }
        if !copying { self.group_line(ui); self.reset_line(ui); }
        if self.list.is_empty() { ui.add_space(24.0); if self.who == Who::Edited && self.search.trim().is_empty() && (self.home.is_none() || self.edited.is_empty()) { ui.label("Nobody is edited."); } else if self.who == Who::Fixed && self.search.trim().is_empty() && self.home.is_none() { ui.label("Nobody's face had to be fixed."); } else { ui.label(if self.search.trim().is_empty() { if matches!(self.home, Some(Home::Hair(Some(_)))) { "Nobody here wears this hair." } else { "There is nobody here." } } else { "Nobody matches that search." }); if self.home.is_some() && !self.search.trim().is_empty() && ui.button("Clear the search").clicked() { self.search.clear(); self.dirty = true; } if self.who != Who::Edited && matches!(self.home, Some(Home::Hair(_))) && self.search.trim().is_empty() && !self.edited.is_empty() && ui.button("Show edited people").clicked() { self.who = Who::Edited; self.unfilter(); } /* new hair is what took them off this list */ if self.home.is_some() && ui.button("Remove the filter").clicked() { self.unfilter(); } if self.who == Who::People && ui.button("Search everyone").clicked() { self.who = Who::Everyone; self.dirty = true; } } return; }
        let (cols, cell) = grid(ui); let rows = self.list.len().div_ceil(cols); let mut pick = None; let mut ask = vec![]; let sel = match &self.copying { Some(c) => c.marked(), None => self.loading.or(self.open.as_ref().map(|o| o.key)) }; let (saved, pend): (HashSet<Key>, HashSet<Key>) = (c.saved.lock().unwrap().keys().copied().collect(), c.pending.lock().unwrap().keys().copied().collect());
        let mut area = ScrollArea::vertical().auto_shrink(false); if let Some(y) = self.follow(ui, cols, cell.y) { area = area.vertical_scroll_offset(y); }
        let out = area.show_rows(ui, cell.y, rows, |ui, range| for row in range { ui.horizontal(|ui| for i in row * cols..((row + 1) * cols).min(self.list.len()) {
            let p = &c.people[self.list[i]]; let t = self.thumbs.get(&p.key); if t.is_none() { ask.push(p.key); }
            let (r, pr) = card(ui, cell, t, &p.name, &p.race, sel == Some(p.key), "No face"); if pend.contains(&p.key) || saved.contains(&p.key) { ui.painter().circle(pr.right_top() + vec2(-11.0, 11.0), 5.0, if pend.contains(&p.key) { WARN } else { GOOD }, Stroke::new(1.5, PANEL)); }
            let s = if pend.contains(&p.key) { if self.who == Who::Edited && !self.edited.contains(&p.key) { "\nBack to default, not saved yet" } else { "\nChanged, not saved yet" } } else if self.fixed.contains(&p.key) { "\nFixed: in your mod so no other plugin hides this face. Nothing was edited." } else if saved.contains(&p.key) { "\nSaved in your mod" } else { "" }; if r.on_hover_text(format!("{}\n{}\nFrom {}{}{s}", p.name, p.edid, origin(&c.game, &p.home), c.store.pick(p.key).filter(|x| x.is_face()).map(|x| shelf::plain_from(&x.from)).or(p.face.as_deref().map(plain)).map(|f| format!("\nFace from {f}")).unwrap_or_default())).clicked() { pick = Some(p.key); }
        }); }); self.scrolled = out.state.clamped_offset().y;
        // scrolled past before they were drawn: forget the oldest requests
        { let mut q = self.queue.jobs.lock().unwrap(); while q.len() > 80 { let Some(i) = q.iter().position(|j| matches!(j, Job::Thumb(_))) else { break }; if let Job::Thumb(k) = q.remove(i) { self.thumbs.remove(&k); } } }
        for k in ask.into_iter().rev() { self.thumbs.insert(k, Thumb::Waiting); self.push(Job::Thumb(k)); }
        if before && !copying { self.follow = true; ui.ctx().request_repaint(); } /* the list has its full length only from the next frame on */ if let Some(k) = pick { if copying { self.copy_from(k); } else { self.choose(k); } } let _ = gl;
    }
    fn options(&self, slot: Slot) -> Vec<(What, String)> {
        let (c, o) = (self.core.as_ref().unwrap(), self.open.as_ref().unwrap()); let db = &c.game.db;
        match slot {
            Slot::Part(kind) => { let sex = if o.now.female { 4 } else { 2 }; let mut lists: HashMap<Key, bool> = HashMap::new(); let mut v: Vec<(What, String)> = c.parts.iter().filter(|h| h.kind == kind && h.flags & sex != 0 && *lists.entry(h.races).or_insert_with(|| allowed(db, h, o.now.race))).map(|h| (What::Part(h.key), part_name(h))).collect();
                for n in [&o.orig.npc, &o.now] { if let Some(k) = worn(db, o, n, kind) { if !v.iter().any(|x| x.0 == What::Part(k)) { if let Some(h) = head_part(db, k) { v.insert(0, (What::Part(k), part_name(&h))); } } } }
                // same name twice: tell them apart by editor id
                let mut count: HashMap<String, usize> = HashMap::new(); for x in &v { *count.entry(x.1.clone()).or_default() += 1; } for x in &mut v { if count[&x.1] > 1 && x.1 != "None" { if let What::Part(k) = x.0 { x.1 = pretty(&db.edid(k)); } } }
                let wear = worn(db, o, &o.now, kind).map(What::Part); let mut none = v.iter().filter(|x| x.1 == "None").map(|x| x.0.clone()).collect::<Vec<_>>(); none.sort_by_key(|x| Some(x.clone()) != wear); v.retain(|x| x.1 != "None");
                v.sort_by(|a, b| natural(&a.1).cmp(&natural(&b.1))); if let Some(n) = none.into_iter().next() { v.insert(0, (n, "None".into())); } else if kind == 4 || kind == 5 { v.insert(0, (What::None, "None".into())); } v }
            Slot::Wear(p) => { let mut v: Vec<(What, String)> = self.clothes(p).into_iter().map(|(k, n)| (What::Part(k), n)).collect(); let mut count: HashMap<String, usize> = HashMap::new(); for x in &v { *count.entry(x.1.to_lowercase()).or_default() += 1; } for x in &mut v { if count[&x.1.to_lowercase()] > 1 { if let What::Part(k) = x.0 { x.1 = pretty(&db.edid(k)); } } }
                v.sort_by(|a, b| natural(&a.1).cmp(&natural(&b.1))); if !v.is_empty() && p != closet::ALL && p != npcstudio::wear::BODY { v.insert(0, (What::None, "None".into())); } v }
            Slot::Paint(kind) => { let mut v: Vec<(What, String)> = layers(o, kind).iter().map(|m| (What::Layer(m.index), paint_name(m))).collect(); v.sort_by(|a, b| natural(&a.1).cmp(&natural(&b.1))); v.insert(0, (What::None, "None".into())); v }
        }
    }
    fn open_picker(&mut self, gl: &glow::Context, slot: Slot) { self.close_picker(gl); self.close_shelf(gl); self.close_copying(); let options = self.options(slot); let late = matches!(slot, Slot::Wear(_)) && !self.closet_ready(); let sets: Vec<(usize, String)> = if slot == Slot::Wear(closet::ALL) { options.iter().map(|o| if let What::Part(k) = o.0 { self.contents(k).unwrap_or_default() } else { Default::default() }).collect() } else { vec![] }; self.gen += 1; let n = options.len(); let game = &self.core.as_ref().unwrap().game; let db = &game.db;
        let paints = if let Slot::Paint(k) = slot { layers(self.open.as_ref().unwrap(), k) } else { vec![] }; let more = paints.iter().any(|m| tattoos::added(m.index)); let layer = |i: u16| paints.iter().find(|m| m.index == i);
        let from: Vec<String> = options.iter().map(|o| match o.0 { What::Part(k) => origin(game, &db.plugins[k.plugin as usize].name), What::Layer(i) if tattoos::added(i) => layer(i).map(|m| origin(game, &db.plugins[m.by as usize].name)).unwrap_or_default(), What::Layer(i) if more && layer(i).is_some_and(|m| game.vfs.archives.iter().any(|a| a.path.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().starts_with("skyrim - textures")) && a.files.contains_key(&m.file))) => SKYRIM.into(), _ => String::new() }).collect();
        let group: Vec<String> = options.iter().zip(&from).map(|(o, f)| match o.0 { What::Part(k) if game.official(&db.plugins[k.plugin as usize].name) => SKYRIM.into(), _ => f.clone() }).collect(); let mut m: HashMap<&String, usize> = HashMap::new(); for (f, o) in group.iter().zip(&options) { if !f.is_empty() && o.1 != "None" { *m.entry(f).or_default() += 1; } } let mut mods: Vec<(String, usize)> = m.into_iter().map(|(a, b)| (a.clone(), b)).collect(); mods.sort_by_key(|x| (x.0 != SKYRIM, x.0.to_lowercase()));
        // a word that starts every name of a mod says nothing: leave it off
        let mut options = options; let of: Vec<usize> = (0..group.len()).filter(|i| !group[*i].is_empty() && options[*i].1 != "None").collect(); let mut names: Vec<String> = of.iter().map(|i| options[*i].1.clone()).collect(); homes::shorten(&mut names, &of.iter().map(|i| group[*i].clone()).collect::<Vec<_>>()); for (i, n) in of.into_iter().zip(names) { options[i].1 = n; }
        if self.part_mod.as_ref().is_some_and(|p| game.official(&format!("{p}.esm")) || game.official(&format!("{p}.esl"))) { self.part_mod = Some(SKYRIM.into()); }
        if self.part_mod.as_ref().is_some_and(|p| !mods.iter().any(|m| m.0 == *p)) && mods.len() > 1 { self.part_mod = None; }
        self.picker = Some(Picker { slot, options, from, group, physics: vec![false; n], mods, thumbs: (0..n).map(|_| Thumb::Waiting).collect(), asked: vec![false; n], gen: self.gen, search: String::new(), scroll: true, sets, late }); }
    /// The person with one option applied.
    fn with(&self, slot: Slot, w: &What) -> Npc {
        let (c, o) = (self.core.as_ref().unwrap(), self.open.as_ref().unwrap()); let mut n = o.now.clone();
        match (slot, w) { (Slot::Wear(p), w) => n.wear = self.dressed(p, if let What::Part(k) = w { Some(*k) } else { None }), (Slot::Part(k), What::Part(p)) => scene::set_own(&c.game, &c.cache, &o.orig, &mut n, k, Some(*p)), (Slot::Part(k), _) => scene::set_own(&c.game, &c.cache, &o.orig, &mut n, k, None),
            (Slot::Paint(k), w) => { let l = layers(o, k); let on: Vec<Tint> = n.tints.iter().filter(|t| t.value > 0.0 && l.iter().any(|m| m.index == t.index)).cloned().collect(); for t in &mut n.tints { if l.iter().any(|m| m.index == t.index) { t.value = 0.0; } }
                if let What::Layer(i) = w { if let Some(m) = l.iter().find(|m| m.index == *i) { let j = tint(&mut n, m, &c.game.db); if let Some(t) = on.first() { /* a picture brings its own colors */ let own = |i: u16| l.iter().any(|m| m.index == i && m.kind == tattoos::PICTURE); if own(m.index) == own(t.index) { n.tints[j].color = t.color; } n.tints[j].preset = -1; n.tints[j].value = if tattoos::added(m.index) && !tattoos::added(t.index) { /* many people wear a faint paint of their own, which would hide the tattoo */ t.value.max(0.8) } else { t.value }; } else { if n.tints[j].color[..3] == [0, 0, 0] && k == 7 { n.tints[j].color = [96, 22, 20, 0]; } n.tints[j].value = 0.8; } } } } }
        n
    }
    fn current(&self, slot: Slot) -> What { let (c, o) = (self.core.as_ref().unwrap(), self.open.as_ref().unwrap()); match slot { Slot::Wear(p) => self.worn_at(p).map(What::Part).unwrap_or(What::None), Slot::Part(k) => worn(&c.game.db, o, &o.now, k).map(What::Part).unwrap_or(What::None), Slot::Paint(k) => layers(o, k).iter().find(|m| o.now.tints.iter().any(|t| t.index == m.index && t.value > 0.0)).map(|m| What::Layer(m.index)).unwrap_or(What::None) } }
    fn choosing(&mut self, ui: &mut Ui, gl: &glow::Context, frame: &mut eframe::Frame) {
        if self.picker.as_ref().unwrap().late && self.closet_ready() { if let Some(h) = self.hold() { self.reopen(gl, h); } } if self.picker.is_none() { return; }
        let c = self.core.clone().unwrap(); let slot = self.picker.as_ref().unwrap().slot; let cur = self.current(slot); let mut done = false; let mut next: Option<Npc> = None; let mut live = false; let mut fresh = false;
        ui.add_space(8.0); ui.horizontal(|ui| { ui.label(RichText::new(slot.title()).font(display(22.0)).color(Color32::WHITE)); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.add(Button::new(RichText::new("Done").color(BG).strong()).fill(ICE)).clicked() { done = true; } }); });
        ui.label(RichText::new(format!("for {}", self.target_name())).color(MUTED)); let top = ui.cursor().top();
        { let o = self.open.as_mut().unwrap();
            if slot.hair_colored() && !o.colors.is_empty() { let mut n = None; hair_colors(ui, &c, o, &mut n); if let Some(k) = n { let b = o.now.clone(); o.now.hair_color = k; next = Some(o.now.clone()); o.now = b; fresh = true; } }
            if let (Slot::Paint(_), What::Layer(i)) = (slot, &cur) { if let Some(m) = layers(o, if let Slot::Paint(k) = slot { k } else { 0 }).into_iter().find(|m| m.index == *i) { let before = o.now.clone(); let (e, r) = layer_controls(ui, &c, o, &m, "Strength", true); if e { live = true; if o.before.is_none() { o.before = Some(before); } } if r { fresh = true; } } } }
        if self.picker.as_ref().unwrap().options.len() > 12 { let p = self.picker.as_mut().unwrap(); ui.add(TextEdit::singleline(&mut p.search).hint_text("Search").desired_width(f32::INFINITY).margin(vec2(10.0, 7.0))); }
        let before = self.part_mod.clone(); { let p = self.picker.as_ref().unwrap(); if p.mods.len() > 1 { let all: usize = p.mods.iter().map(|m| m.1).sum(); let cur = &mut self.part_mod;
            ComboBox::from_id_salt("partmod").width(ui.available_width()).height(420.0).truncate().selected_text(cur.clone().unwrap_or("From all mods".into())).show_ui(ui, |ui| { ui.selectable_value(cur, None, format!("From all mods   {all}")); for (m, n) in &p.mods { ui.selectable_value(cur, Some(m.clone()), format!("{m}   {n}")); } }); } }
        if self.part_mod != before { self.picker.as_mut().unwrap().scroll = true; }
        let masks = if let Slot::Paint(k) = slot { layers(self.open.as_ref().unwrap(), k) } else { vec![] }; self.tend_favorites(ui.ctx()); if self.picker.as_ref().unwrap().scroll { self.fav.fresh(); } self.fav.list_of(self.open.as_ref().unwrap().key, slot, &self.picker.as_ref().unwrap().search, &self.part_mod); let starred = self.fav.marks(&self.picker.as_ref().unwrap().options, &masks); let stars = starred.iter().filter(|x| **x).count(); let only_stars = self.fav.only(slot); let mut star = None;
        let p = self.picker.as_ref().unwrap(); let q = p.search.to_lowercase(); let only = self.part_mod.as_ref().filter(|m| p.mods.iter().any(|x| x.0 == **m)); let mut list: Vec<usize> = (0..p.options.len()).filter(|i| (!only_stars || starred[*i] || p.options[*i].1 == "None" || self.fav.held(&p.options[*i].0)) && (p.options[*i].1.to_lowercase().contains(&q) || p.from[*i].to_lowercase().contains(&q) || p.sets.get(*i).is_some_and(|s| s.1.to_lowercase().contains(&q))) && only.is_none_or(|m| p.group[*i] == *m || p.options[*i].1 == "None")).collect();
        if only_stars && list.iter().all(|i| p.options[*i].1 == "None") { list.clear(); } // only the way to take it off: say why instead
        let flip = picks::count_line(ui, match list.iter().filter(|i| p.options[**i].1 != "None").count() { 1 => "1 option".into(), n => format!("{n} options") }, stars, only_stars); let at = list.iter().position(|i| p.options[*i].0 == cur);
        let clothes = matches!(slot, Slot::Wear(_)); let (cols, cell) = if clothes { clothes_grid(ui) } else { grid(ui) }; let high = cell.y - 38.0; let cell = vec2(cell.x, cell.y - if p.sets.is_empty() { 16.0 } else { 0.0 }); let mut pick = None; let mut ask = vec![];
        if !ui.ctx().egui_wants_keyboard_input() { let step = if self.loading.is_some() { 0 } else { ui.input(|i| i.key_pressed(Key_::ArrowRight) as i32 - i.key_pressed(Key_::ArrowLeft) as i32 + cols as i32 * (i.key_pressed(Key_::ArrowDown) as i32 - i.key_pressed(Key_::ArrowUp) as i32)) }; if step != 0 && !list.is_empty() { pick = Some(list[at.map_or(0, |a| (a as i32 + step).clamp(0, list.len() as i32 - 1) as usize)]); } if ui.input(|i| i.key_pressed(Key_::Escape)) { done = true; } }
        let scroll = p.scroll; let mut sa = ScrollArea::vertical().auto_shrink(false).id_salt(("pick", p.slot.title())); if scroll { let a = at.unwrap_or(0); sa = sa.vertical_scroll_offset(((a / cols) as f32 * (cell.y + 6.0) - 60.0).max(0.0)); }
        if list.is_empty() { let o = self.open.as_ref().unwrap(); ui.add(Label::new(if p.late { "Looking for clothes…".into() } else if let Some(t) = self.fixed_clothes().filter(|_| clothes) { t.into() } else if p.options.is_empty() && clothes { "Nothing goes with what they wear now.".into() } else if only_stars { picks::nothing(&o.person.name, stars, self.starred_elsewhere(slot)) } else { "Nothing matches that search.".into() }).wrap()); } else { sa.show_rows(ui, cell.y, list.len().div_ceil(cols), |ui, range| for row in range { ui.horizontal(|ui| for j in row * cols..((row + 1) * cols).min(list.len()) { let i = list[j]; if !p.asked[i] && self.loading.is_none() && (!clothes || self.closet_ready()) { ask.push(i); }
            let set = p.sets.get(i); let many = set.map(|s| if s.0 == 1 { "1 piece".into() } else { format!("{} pieces", s.0) }).unwrap_or_default(); let (mut r, pr) = card_of(ui, cell, high, Some(&p.thumbs[i]), &p.options[i].1, &many, p.options[i].0 == cur, "Can't be used"); if p.physics[i] { let g = ui.painter().layout_no_wrap("Physics".into(), FontId::proportional(11.0), TEXT); let b = Rect::from_min_size(pr.left_bottom() + vec2(5.0, -21.0), g.size() + vec2(10.0, 3.0)); ui.painter().rect_filled(b, 4.0, Color32::from_rgba_unmultiplied(20, 24, 28, 215)); ui.painter().galley(b.min + vec2(5.0, 1.5), g, TEXT); } if !p.from[i].is_empty() { r = r.on_hover_text(format!("{}\nFrom {}{}", set.map_or(&p.options[i].1, |s| &s.1), p.from[i], if p.physics[i] { "\nMoves with physics; needs an SMP mod such as FSMP" } else { "" })); } if r.clicked() && !matches!(p.thumbs[i], Thumb::None) { pick = Some(i); }
            if p.options[i].1 != "None" && picks::corner_star(ui, &r, pr, starred[i], only_stars && !starred[i]) { star = Some(i); } }); }); }
        if let Some(i) = star { let (w, n) = p.options[i].clone(); if let Some(m) = self.fav.set(&c.game.db, &w, &masks, &n, !starred[i]) { self.message = Some((false, m)); } }
        let jobs: Vec<Job> = { let o = self.open.as_ref().unwrap(); ask.iter().rev().map(|i| { let n = Box::new(self.with(slot, &p.options[*i].0)); match (slot, &p.options[*i].0) { (Slot::Wear(s), w) => Job::Clothes(p.gen, *i, n, o.orig.clone(), if let What::Part(k) = w { Some(*k).filter(|_| s != closet::ALL) } else { None }, matches!(s, 2..=5 | 7)), _ => Job::Choice(p.gen, *i, n, o.orig.clone()) } }).collect() }; let n = pick.filter(|i| !matches!(p.thumbs[*i], Thumb::None)).map(|i| self.with(slot, &p.options[i].0)); { let p = self.picker.as_mut().unwrap(); p.scroll = flip; for i in ask { p.asked[i] = true; } } for j in jobs { self.push(j); }
        if flip { self.fav.toggle(slot); } if let Some(n) = next.or(n) { if slot == Slot::Wear(0) { self.whole.no_hat = false; } let o = self.open.as_mut().unwrap(); let b = std::mem::replace(&mut o.now, n); commit(o, b); self.redress(gl); self.keep(gl, frame); } else if live { self.redress(gl); }
        if fresh { let o = self.open.as_mut().unwrap(); if let Some(b) = o.before.take() { commit(o, b); self.redress(gl); self.keep(gl, frame); } // colours changed: redraw every preview, keeping the old ones up meanwhile
            self.gen += 1; let g = self.gen; if let Some(p) = &mut self.picker { p.gen = g; p.asked.fill(false); } self.choices.clear(); self.queue.jobs.lock().unwrap().retain(|j| !matches!(j, Job::Choice(..) | Job::Clothes(..))); }
        if self.loading.is_some() { walk::cover(ui, top); } if done { self.close_picker(gl); }
    }

    // ---- right side ----
    /// Rebuild the head on screen from the original plus the current look.
    fn redress(&mut self, gl: &glow::Context) {
        let c = self.core.clone().unwrap(); let Some(o) = &mut self.open else { return }; let mut h = scene::dress(&c.game, &c.cache, &o.orig, &o.now, Some(&o.head)); if o.before.is_none() { scene::sharpen(&c.game, &c.cache, &o.orig, &mut h); } // not while a slider is being dragged
        let same = h.pieces.len() == o.head.pieces.len() && h.npc.parts == o.head.npc.parts && h.npc.tints == o.head.npc.tints && h.skin.as_ref().map(|s| s.0) == o.head.skin.as_ref().map(|s| s.0); o.head = h;
        if same { self.r.update(gl, &o.head, &o.drawn); } else { let r = &self.r; let f = read_files(&c.game.vfs, &o.head, |f| r.has(f, false)); self.r.add_files(gl, &f, false); let d = self.r.upload(gl, &o.head); self.r.free(gl, std::mem::replace(&mut o.drawn, d)); }
        self.whole_face(gl, same); self.drawn_state = None;
    }
    fn details(&mut self, ui: &mut Ui, gl: &glow::Context, frame: &mut eframe::Frame) {
        let c = self.core.clone().unwrap(); if self.open.is_none() { return; }
        let saving = self.saving.is_some(); let mut pick = None; let mut dress = false; let mut keep = false; let slot = self.picker.as_ref().map(|p| p.slot); let mut fresh = false; let mut said = notices::Pressed::default(); self.header(ui); let loading = self.loading.is_some(); let can_un = self.can_unchoose(); let mut worn = self.worn(); let hat = worn.hat; let tab_was = self.tab; let tab = &mut self.tab; let palette = &mut self.palette; let k = self.open.as_ref().unwrap().key; let old = c.store.outdated(k).filter(|s| s.why == npcstudio::save::Why::Newer && c.store.pick(k).is_none()); let picked = c.store.is_chosen(k); let (mut un, mut plain_again) = (false, false);
        let behind = &self.behind; let o = self.open.as_mut().unwrap(); let start = o.now.clone(); let base = o.orig.npc.clone();
        ui.add_enabled_ui(!saving, |ui| {
            let top = ui.cursor().top(); said = notices::about(ui, &c, o, old.as_ref());
            ui.add_space(2.0);
            ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 6.0;
                let key = |ui: &mut Ui, m, k| !saving && !loading && !ui.ctx().egui_wants_keyboard_input() && ui.input_mut(|i| i.consume_key(m, k));
                let undo = ui.add_enabled(!o.undo.is_empty() || (can_un && !loading), Button::new("Undo")).clicked() || key(ui, Modifiers::COMMAND, Key_::Z); let redo = ui.add_enabled(!o.redo.is_empty(), Button::new("Redo")).clicked() || key(ui, Modifiers::COMMAND, Key_::Y);
                if undo { if let Some(p) = o.undo.pop() { o.redo.push(std::mem::replace(&mut o.now, p)); dress = true; keep = true; fresh = true; } else { un = can_un; } } else if redo { if let Some(p) = o.redo.pop() { o.undo.push(std::mem::replace(&mut o.now, p)); dress = true; keep = true; fresh = true; } }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.add_enabled(picked || !same_look(&o.now, &base), Button::new("Reset to default")).on_hover_text("Back to how your mods made this person. You can undo this.").clicked() { if old.as_ref().is_some_and(|s| !s.on_new) { said.newer = Some(true); return; } if picked { plain_again = true; return; } let b = std::mem::replace(&mut o.now, base.clone()); o.now.sliders.resize(19, 0.0); commit(o, b); dress = true; keep = true; fresh = true; } }); });
            ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 4.0; let w = (ui.available_width() - 8.0) / 3.0; for (t, n) in [(Tab::Look, "Look"), (Tab::Shape, "Shape"), (Tab::Outfit, "Outfit")] { if ui.add_sized([w, 32.0], Button::new(RichText::new(n).font(bold(14.0)).color(if *tab == t { Color32::WHITE } else { MUTED })).fill(if *tab == t { Color32::from_rgb(52, 84, 102) } else { RAISED })).clicked() { *tab = t; } } });
            let (mut edited, mut released) = (false, false);
            // the scroll bar has its place in the margin, so that everything ends at the same line
            let all = ui.available_rect_before_wrap(); let mut room = all; room.max.x += 12.0; let mut inner = ui.new_child(UiBuilder::new().id_salt("details").max_rect(room)); ui.allocate_rect(all, Sense::hover()); ScrollArea::vertical().id_salt(("details", *tab as u8)).auto_shrink(false).scroll_source(scroll_area::ScrollSource { drag: scroll_area::DragScroll::Never, ..Default::default() }).show(&mut inner, |ui| { ui.set_max_width(ui.available_width() - 12.0);
                if *tab == Tab::Look { look(ui, &c, o, &base, slot, behind, palette, &mut pick, &mut edited, &mut released); } else if *tab == Tab::Shape { shape(ui, o, &base, &mut edited, &mut released); } else { closet::outfit_tab(ui, &mut worn, slot, &mut pick); } ui.add_space(16.0); });
            if edited { dress = true; if o.before.is_none() { o.before = Some(start); } } if released { if let Some(b) = o.before.take() { commit(o, b); keep = true; fresh = true; } } if loading { walk::cover(ui, top); }
        });
        self.whole.listed = self.tab == Tab::Outfit; if self.whole.listed && tab_was != Tab::Outfit { self.whole.on = true; } if (self.tab == Tab::Outfit) != (tab_was == Tab::Outfit) && pick.is_none() { self.close_picker(gl); } self.tend_closet(); if worn.hat != hat { self.whole.no_hat = worn.hat == Some(false); }
        if dress { self.redress(gl); } if keep { self.keep(gl, frame); }
        if worn.back { self.wear(gl, frame, None); fresh = true; }
        if let Some(s) = pick { if slot == Some(s) { self.close_picker(gl); } else { self.open_picker(gl, s); } } else if fresh && self.picker.is_some() { self.gen += 1; let g = self.gen; let p = self.picker.as_mut().unwrap(); p.gen = g; p.asked.fill(false); self.choices.clear(); }
        if un { self.unchoose(gl); } else if plain_again { self.to_plain(k); } else if said.choose { self.open_choose(gl); }
        if !said.same.is_empty() { self.same_for(gl, said.same); }
        let mut go = said.go; if said.fix { let o = self.open.as_ref().unwrap(); let (k, n) = (o.key, o.now.clone()); self.misfits.retain(|x| *x != k); self.dirty = true; c.pending.lock().unwrap().insert(k, n); }
        if let Some(on) = said.newer { let k = self.open.as_ref().unwrap().key; c.store.use_new(k, on); { let mut p = c.pending.lock().unwrap(); if on { if let Some(mut n) = scene::load(&c.game, &c.cache, &c.store, k, false).map(|o| o.npc) { npcstudio::save::tidy(&mut n); p.insert(k, n); } } else { p.remove(&k); } } self.set_thumb(gl, k, Thumb::Waiting); self.push(Job::Thumb(k)); go = Some(k); }
        if let Some(k) = go { self.choose(k); }
    }
    fn preview(&mut self, ui: &mut Ui, frame: &mut eframe::Frame, gl: &glow::Context) {
        self.tend_favorites(ui.ctx()); let rect = ui.available_rect_before_wrap(); let ppp = ui.ctx().pixels_per_point(); let (w, h) = (((rect.width() * ppp) as i32).max(16), ((rect.height() * ppp) as i32).max(16));
        let r = ui.interact(rect, Id::unique("view"), Sense::click_and_drag());
        self.steer(ui, &r, true); if r.double_clicked() { let a = self.aim(); *a.1 = a.2; } self.glide(ui.ctx()); let view = self.whole_view(gl, w as f32 / h as f32); let mut stay = view == whole::View::Waiting && self.drawn_state.is_some();
        if self.target.as_ref().is_none_or(|t| t.0.w != w || t.0.h != h) { if let Some((t, _)) = self.target.take() { self.r.free_target(gl, &t, true); } let t = self.r.target(gl, w, h); let id = frame.register_native_glow_texture(t.tex); self.target = Some((t, id)); self.drawn_state = None; stay = false; }
        // while a body is read, the last picture stays if it is of this person
        let low = if rect.width() < 460.0 { 66.0 } else { 24.0 }; if let Some((t, id)) = self.open.is_some().then(|| self.target.take()).flatten() { // with nobody open it has to stay: a lost one is never freed, and each frame would make another
            let st = (*self.aim().0, self.light, w, h, self.compare); if !stay && self.drawn_state != Some(st) { self.whole_draw(gl, &t); self.drawn_state = Some(st); }
            ui.painter().image(id, rect, Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0)), Color32::WHITE);
            if self.compare { ui.painter().text(rect.center_top() + vec2(0.0, low), Align2::CENTER_CENTER, "Before your changes", bold(14.0), TEXT); }
            if ui.ctx().animate_bool_with_time(Id::unique("slow"), self.loading.is_some() || stay, 0.25) >= 1.0 { ui.painter().text(rect.center_top() + vec2(0.0, low), Align2::CENTER_CENTER, "Opening…", bold(14.0), TEXT); }
            self.target = Some((t, id));
        } else { ui.painter().rect_filled(rect, 0.0, BG); let (a, b) = if self.loading.is_some() { ("Opening…", "") } else { ("Pick someone from the left", "Drag to turn the head, scroll to zoom") }; ui.painter().text(rect.center(), Align2::CENTER_CENTER, a, display(20.0), TEXT); ui.painter().text(rect.center() + vec2(0.0, 28.0), Align2::CENTER_CENTER, b, FontId::proportional(14.0), MUTED);
        }
        if let Some(o) = &self.open { let changed = !same_look(&o.now, &o.orig.npc); self.view_bars(ui, rect, changed); }
    }
    /// Turn, move and zoom the camera with the mouse.
    fn steer(&mut self, ui: &Ui, r: &Response, zoom: bool) {
        if r.dragged_by(PointerButton::Primary) { let d = r.drag_delta(); let to = self.aim().1; to.yaw -= d.x * 0.008; to.pitch = (to.pitch + d.y * 0.006).clamp(-1.2, 1.2); }
        if r.dragged_by(PointerButton::Secondary) || r.dragged_by(PointerButton::Middle) { let d = r.drag_delta(); let (cam, to, ..) = self.aim(); let k = cam.dist * 0.00062; to.pan[0] += d.x * k; to.pan[1] += d.y * k; }
        if zoom && r.hovered() { let s = ui.input(|i| i.smooth_scroll_delta().y); if s != 0.0 { let (_, to, _, far) = self.aim(); to.dist = (to.dist * (1.0 - s * 0.0015)).clamp(18.0, far); } }
    }
    /// The camera follows smoothly.
    fn glide(&mut self, ctx: &Context) {
        let m = |a: f32, b: f32| if (a - b).abs() < 1e-3 { b } else { a + (b - a) * 0.3 }; let (cam, to, ..) = self.aim(); let t = *to; *cam = Camera { yaw: m(cam.yaw, t.yaw), pitch: m(cam.pitch, t.pitch), dist: m(cam.dist, t.dist), pan: [m(cam.pan[0], t.pan[0]), m(cam.pan[1], t.pan[1])] }; if *cam != t { ctx.request_repaint(); }
    }
    /// Light and angle, floating over the picture.
    fn view_bars(&mut self, ui: &mut Ui, rect: Rect, changed: bool) {
        { let bar = |n: &str, p: Align2, at: Pos2| Area::new(Id::unique(n)).order(Order::Middle).pivot(p).fixed_pos(at); let fr = || Frame::new().fill(Color32::from_rgba_unmultiplied(24, 28, 32, 225)).corner_radius(8).inner_margin(4);
            let tight = rect.width() < 340.0; let side = if tight { 6.0 } else { 14.0 }; let room = rect.width() - 2.0 * side - 8.0; if room < 90.0 { self.compare = false; return; } // a narrow view: closer together, then on two lines, so they never cover the panels
            let low = bar("viewbar", Align2::LEFT_BOTTOM, rect.left_bottom() + vec2(side, -14.0)).show(ui.ctx(), |ui| { ui.set_max_width(room + 8.0); fr().show(ui, |ui| ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(2.0, 2.0); if tight { ui.spacing_mut().button_padding.x = 8.0; } for (l, n) in [(Light::Studio, "Studio"), (Light::Daylight, "Daylight"), (Light::Hearth, "Firelight"), (Light::Night, "Moonlight")] { if chip(ui, self.light == l, n) { self.light = l; } } })); }).response.rect.height();
            let (p, at) = if rect.width() < 580.0 { (Align2::LEFT_BOTTOM, rect.left_bottom() + vec2(side, -20.0 - low)) } else { (Align2::RIGHT_BOTTOM, rect.right_bottom() + vec2(-14.0, -14.0)) };
            bar("viewbar2", p, at).show(ui.ctx(), |ui| { fr().show(ui, |ui| ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 2.0; let (_, to, rest, _) = self.aim(); for (y, n) in [(0.0, "Front"), (0.62, "Angled"), (1.5708, "Side")] { if chip(ui, (to.yaw - y).abs() < 0.02, n) { *to = Camera { yaw: y, ..rest }; } } })); });
            if self.choose.is_none() { bar("viewbar4", Align2::LEFT_TOP, rect.left_top() + vec2(side, 14.0)).show(ui.ctx(), |ui| { ui.set_max_width((room - if changed { 130.0 } else { 0.0 }).min(rect.width() / 2.0 - 60.0).clamp(150.0, 380.0)); fr().show(ui, |ui| self.whole_bar(ui)); }); }
            let mut cmp = false; if changed { bar("viewbar3", Align2::RIGHT_TOP, rect.right_top() + vec2(-14.0, 14.0)).show(ui.ctx(), |ui| { fr().show(ui, |ui| { let r = ui.add(Button::new("Hold to compare").fill(Color32::TRANSPARENT).sense(Sense::click_and_drag())); cmp = r.is_pointer_button_down_on(); }); }); } self.compare = cmp;
        }
    }
    fn closing(&mut self, ctx: &Context) {
        if self.resetting() || self.converting() { if ctx.input(|i| i.viewport().close_requested()) { ctx.send_viewport_cmd(ViewportCommand::CancelClose); } return; }
        let n = self.core.as_ref().map(|c| c.pending.lock().unwrap().len()).unwrap_or(0);
        if ctx.input(|i| i.viewport().close_requested()) && (n > 0 || self.saving.is_some()) && self.shot.is_none() { ctx.send_viewport_cmd(ViewportCommand::CancelClose); self.closing = true; }
        if !self.closing { return; } let mut stay = false; let busy = self.saving.is_some();
        // closed while saving: nothing is left to ask about once that is done, but a warning is still shown
        if n == 0 && !busy { if self.message.as_ref().is_some_and(|m| !m.0) || self.finish.is_some() { self.closing = false; return; } std::process::exit(0); }
        let lost = self.group.as_ref().filter(|g| g.grid() || g.editing()).map(|g| g.picked()).unwrap_or(0);
        Modal::new(Id::unique("closing")).frame(Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(8).inner_margin(20)).show(ctx, |ui| { ui.set_width(380.0); ui.label(RichText::new(if busy { "Still saving".into() } else if n == 1 { "Save the changes to 1 person?".into() } else { format!("Save the changes to {n} people?") }).font(display(19.0)).color(Color32::WHITE)); if busy { ui.label("NPC Studio closes when this is done."); } else if lost > 0 { ui.label(format!("What you picked in the group for {} is not in use yet and will be lost.", finish::people(lost))); } ui.add_space(10.0);
            ui.horizontal(|ui| { if ui.add_enabled(self.saving.is_none(), Button::new(RichText::new("Save and close").color(BG).strong()).fill(ICE)).clicked() { self.close_after = true; self.finish(); } if ui.add_enabled(self.saving.is_none(), Button::new("Close without saving")).clicked() { std::process::exit(0); } if ui.button("Keep editing").clicked() { stay = true; } }); });
        if stay { self.closing = false; self.close_after = false; }
    }
}
/// Our plugin must load after every mod whose parts it uses, or the game crashes at the main menu.
fn order_problem(c: &Core, after: &[String], needs: &[String]) -> Option<String> { let v = late(needs, after); (!v.is_empty()).then(|| format!("{} must load after {}, or the game will crash. {} before you play.", npcstudio::save::PLUGIN, v.join(" and "), start::to_the_end(c, None))) }
const CARD_CAM: Camera = Camera { yaw: 0.32, pitch: 0.02, dist: 57.0, pan: [0.0, 0.0] };
/// Which entry of the mod list someone is under.
fn group(p: &Person) -> &str { if p.official { SKYRIM } else { &p.home } }
fn natural(s: &str) -> Vec<(bool, u32, String)> { let mut v = vec![]; let mut t = String::new(); let mut d = false; for c in s.to_lowercase().chars().chain(['\0']) { if (c.is_ascii_digit() != d || c == '\0') && !t.is_empty() { v.push((!d, t.parse().unwrap_or(0), if d { String::new() } else { std::mem::take(&mut t) })); t.clear(); } d = c.is_ascii_digit(); t.push(c); } v }
fn banner(ui: &mut Ui, c: Color32, t: &str) { Frame::new().fill(RAISED).corner_radius(6).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| { ui.set_width(ui.available_width()); ui.label(RichText::new(t).size(13.0).color(c)); }); }
fn grid(ui: &mut Ui) -> (usize, Vec2) { ui.spacing_mut().item_spacing = vec2(6.0, 6.0); let cols = ((ui.available_width() + 6.0) / (CARD.x + 6.0)).floor().max(1.0) as usize; (cols, vec2((ui.available_width() - 6.0 * (cols - 1) as f32) / cols as f32, CARD.y + 38.0)) }
fn card(ui: &mut Ui, cell: Vec2, t: Option<&Thumb>, name: &str, sub: &str, on: bool, none: &str) -> (Response, Rect) { card_of(ui, cell, CARD.y, t, name, sub, on, none) }
/// Clothes need larger pictures than faces.
fn clothes_grid(ui: &mut Ui) -> (usize, Vec2) { ui.spacing_mut().item_spacing = vec2(6.0, 6.0); let cols = ((ui.available_width() + 6.0) / 156.0).floor().max(1.0) as usize; let w = (ui.available_width() - 6.0 * (cols - 1) as f32) / cols as f32; (cols, vec2(w, (w / 0.8).min(260.0) + 38.0)) }
/// `high`: how high the picture is.
#[allow(clippy::too_many_arguments)]
fn card_of(ui: &mut Ui, cell: Vec2, high: f32, t: Option<&Thumb>, name: &str, sub: &str, on: bool, none: &str) -> (Response, Rect) {
    let (rect, r) = ui.allocate_exact_size(cell, Sense::click()); let pr = Rect::from_min_size(rect.min, vec2(cell.x, high)); let pa = ui.painter(); pa.rect_filled(pr, 6.0, Color32::from_rgb(33, 38, 43));
    match t { Some(Thumb::Ready(t, _)) => { let k = (pr.width() / pr.height() / 0.8).min(1.0); let uv = Rect::from_min_max(pos2(0.5 - k * 0.5, 1.0), pos2(0.5 + k * 0.5, 0.0)); pa.add(epaint::RectShape::filled(pr, 6.0, Color32::WHITE).with_texture(*t, uv)); } Some(Thumb::None) => { pa.text(pr.center(), Align2::CENTER_CENTER, none, FontId::proportional(12.0), MUTED); } _ => {} }
    if on { pa.rect_stroke(pr, 6.0, Stroke::new(2.0, ICE), StrokeKind::Inside); } else if r.hovered() { pa.rect_stroke(pr, 6.0, Stroke::new(1.0, MUTED), StrokeKind::Inside); }
    let mut j = text::LayoutJob::simple_singleline(name.into(), if on { bold(12.5) } else { FontId::proportional(12.5) }, if on { Color32::WHITE } else { TEXT }); j.wrap = text::TextWrapping::truncate_at_width(cell.x - 4.0); let g = pa.layout_job(j); pa.galley(pos2(rect.left() + 2.0, pr.bottom() + 4.0), g, TEXT);
    if !sub.is_empty() { let mut j = text::LayoutJob::simple_singleline(sub.into(), FontId::proportional(11.5), MUTED); j.wrap = text::TextWrapping::truncate_at_width(cell.x - 4.0); let g = pa.layout_job(j); pa.galley(pos2(rect.left() + 2.0, pr.bottom() + 27.0 - g.size().y / 2.0), g, MUTED); } (r, pr)
}
/// Strength slider plus colours for one skin layer. Returns (changed, finished changing).
fn layer_controls(ui: &mut Ui, c: &Core, o: &mut Open, m: &TintMask, label: &str, colors: bool) -> (bool, bool) {
    let i = o.now.tints.iter().position(|t| t.index == m.index); let mut v = i.map(|i| o.now.tints[i].value * 100.0).unwrap_or(0.0); let r = slider(ui, &mut v, 0.0, 100.0, label, "", ""); let (mut e, mut d) = (r.changed(), r.drag_stopped() || r.clicked() || r.double_clicked());
    if e { let i = tint(&mut o.now, m, &c.game.db); o.now.tints[i].value = v.round() / 100.0; o.now.tints[i].preset = -1; }
    if colors { let cur = i.map(|i| o.now.tints[i].color); let mut set: Option<([u8; 3], i16)> = None; let mut seen: Vec<[u8; 3]> = vec![];
        swatches(ui, |ui| { for (k, _, id) in &m.presets { let Some(v) = color(&c.game.db, *k) else { continue }; let b = v.map(|x| (x * 255.0).round() as u8); if seen.contains(&b) { continue; } seen.push(b); if swatch(ui, v, cur.is_some_and(|c| c[..3] == b), "").clicked() { set = Some((b, *id as i16)); } }
            let mut b: [u8; 3] = cur.map(|c| [c[0], c[1], c[2]]).unwrap_or([128; 3]); ui.spacing_mut().interact_size = vec2(40.0, 18.0); let r = ui.color_edit_button_srgb(&mut b).on_hover_text("Any color"); if r.changed() { set = Some((b, -1)); } else if !r.has_focus() && !ui.input(|i| i.pointer.any_down()) && o.before.is_some() { d = true; } });
        if let Some((b, id)) = set { let i = tint(&mut o.now, m, &c.game.db); let t = &mut o.now.tints[i]; t.color = [b[0], b[1], b[2], 0]; t.preset = id; if t.value <= 0.0 { t.value = 0.6; } e = true; if id >= 0 { d = true; } } }
    (e, d)
}
fn count(n: usize, what: &str) -> String { let d = n.to_string(); let mut t = String::new(); for (i, c) in d.chars().enumerate() { if i > 0 && (d.len() - i) % 3 == 0 { t.push(','); } t.push(c); } format!("{t} {what}{}", if n == 1 { "" } else { "s" }) }
/// How heavy the hair is, at the right end of its title line and left of Reset. A long title or a narrow window leaves room for the triangles only.
fn weight(ui: &Ui, title: &str, changed: bool, (shapes, tris): (usize, usize)) {
    if tris == 0 { return; } let r = ui.available_rect_before_wrap(); let right = r.right() - if changed { 52.0 } else { 0.0 }; let left = r.left() + 30.0 + ui.painter().layout_no_wrap(title.into(), bold(15.0), TEXT).size().x; let tris = count(tris, "triangle");
    for t in [format!("{}, {tris}", count(shapes, "shape")), tris] { let g = ui.painter().layout_no_wrap(t, FontId::proportional(13.0), MUTED); if right - g.size().x >= left { ui.painter().galley(pos2(right - g.size().x, r.top() + 15.0 - g.size().y / 2.0), g, MUTED); return; } }
}
#[allow(clippy::too_many_arguments)]
fn look(ui: &mut Ui, c: &Core, o: &mut Open, base: &Npc, slot: Option<Slot>, mods: &Behind, palette: &mut Option<u16>, pick: &mut Option<Slot>, edited: &mut bool, released: &mut bool) {
    let db = &c.game.db; let name = |o: &Open, k: u32| shown(db, o, k).or_else(|| worn(db, o, &o.now, k)).and_then(|k| head_part(db, k)).map(|h| part_name(&h)).unwrap_or("None".into()); let sex = if o.now.female { 4 } else { 2 }; let race = o.now.race; let any = |k: u32| c.parts.iter().any(|h| h.kind == k && h.flags & sex != 0 && allowed(db, h, race));
    for (kind, title) in [(3, "Hair"), (4, "Beard"), (6, "Eyebrows"), (2, "Eyes"), (5, "Scars")] { let has = own(db, &o.orig, &o.now, kind).is_some() || any(kind); if !has || (kind == 4 && o.now.female) { continue; }
        let changed = scene::worn_in(db, &o.orig, &o.now, kind) != scene::worn_in(db, &o.orig, base, kind) || (kind == 3 && o.now.hair_color != base.hair_color); let title = if kind == 3 && matches!(o.person.race.as_str(), "Argonian") { "Horns and crests" } else { title };
        if kind == 3 { weight(ui, title, changed, npcstudio::hairs::size(&o.head)); }
        if section(ui, title, changed, true, |ui| { if chooser(ui, &name(o, kind), mods.line(kind).as_deref(), slot == Some(Slot::Part(kind))) { *pick = Some(Slot::Part(kind)); } if kind == 3 && !o.colors.is_empty() && !slot.is_some_and(|s| s.hair_colored()) { let mut k = None; hair_colors(ui, c, o, &mut k); if let Some(k) = k { o.now.hair_color = k; *edited = true; *released = true; } } }) { let orig = o.orig.clone(); scene::reset(&c.game, &c.cache, &orig, &mut o.now, kind); if kind == 3 { o.now.hair_color = base.hair_color; } *edited = true; *released = true; } }
    let diff = |o: &Open, kinds: &[u16]| { let l: Vec<u16> = kinds.iter().flat_map(|k| layers(o, *k)).map(|m| m.index).collect(); let f = |n: &Npc| { let mut v: Vec<(u16, [u8; 3], i32)> = n.tints.iter().filter(|t| t.value > 0.0 && l.contains(&t.index)).map(|t| (t.index, [t.color[0], t.color[1], t.color[2]], (t.value * 100.0) as i32)).collect(); v.sort(); v }; f(&o.now) != f(base) };
    let undo = |o: &mut Open, kinds: &[u16]| { let l: Vec<u16> = kinds.iter().flat_map(|k| layers(o, *k)).map(|m| m.index).collect(); o.now.tints.retain(|t| !l.contains(&t.index)); for (i, t) in base.tints.iter().enumerate() { if l.contains(&t.index) { o.now.tints.insert(i.min(o.now.tints.len()), t.clone()); } } };
    for (kind, title) in [(7u16, "War paint and tattoos"), (14, "Dirt")] { let l = layers(o, kind); if l.is_empty() { continue; } let cur = on_top(&l, &o.now); let n = cur.map(paint_name).unwrap_or("None".into());
        if section(ui, title, diff(o, &[kind]), true, |ui| { if chooser(ui, &n, mods.line(whose::PAINT + kind as u32).as_deref(), slot == Some(Slot::Paint(kind))) { *pick = Some(Slot::Paint(kind)); } }) { undo(o, &[kind]); *edited = true; *released = true; } }
    let ok = o.orig.skin_ok; let own_skin = |ui: &mut Ui| { ui.label(RichText::new("This face has its own hand-painted skin, so these are off to protect it. War paint and dirt still work.").size(13.0).color(MUTED)); };
    if let Some(m) = layers(o, 6).first().cloned() { if section(ui, "Skin tone", diff(o, &[6]), true, |ui| { if !ok { own_skin(ui); return; } let (e, r) = layer_controls(ui, c, o, &m, "Strength", true); *edited |= e; *released |= r; }) { undo(o, &[6]); o.now.qnam = base.qnam; *edited = true; *released = true; } }
    for (title, set, first) in [("Makeup", &MAKEUP[..], true), ("Face shading", &SHADING[..], false)] { let kinds: Vec<u16> = set.iter().map(|k| k.0).collect(); let rows: Vec<(String, TintMask)> = set.iter().flat_map(|(k, n)| { let l = layers(o, *k); let many = l.len() > 1; l.into_iter().enumerate().map(move |(i, m)| (if many { format!("{n} {}", i + 1) } else { n.to_string() }, m)).collect::<Vec<_>>() }).collect(); if rows.is_empty() { continue; }
        if section(ui, title, diff(o, &kinds), first && ok, |ui| { if !ok { own_skin(ui); return; } for (n, m) in &rows { let open = *palette == Some(m.index); let col = o.now.tints.iter().find(|t| t.index == m.index).map(|t| t.color);
            ui.horizontal(|ui| { let w = ui.available_width() - 34.0; ui.allocate_ui(vec2(w, 40.0), |ui| { let (e, r) = layer_controls(ui, c, o, m, n, false); *edited |= e; *released |= r; }); let q = swatch(ui, col.map(|c| [c[0], c[1], c[2]].map(|v| v as f32 / 255.0)).unwrap_or([0.25; 3]), open, "Color"); if q.clicked() { *palette = if open { None } else { Some(m.index) }; } });
            if open { let (e, r) = layer_colors(ui, c, o, m); *edited |= e; *released |= r; } } }) { undo(o, &kinds); *edited = true; *released = true; } }
}
/// Only the colours of a layer.
fn layer_colors(ui: &mut Ui, c: &Core, o: &mut Open, m: &TintMask) -> (bool, bool) {
    let cur = o.now.tints.iter().find(|t| t.index == m.index).map(|t| t.color); let mut set: Option<([u8; 3], i16)> = None; let mut seen: Vec<[u8; 3]> = vec![]; let mut d = false;
    swatches(ui, |ui| { for (k, _, id) in &m.presets { let Some(v) = color(&c.game.db, *k) else { continue }; let b = v.map(|x| (x * 255.0).round() as u8); if seen.contains(&b) { continue; } seen.push(b); if swatch(ui, v, cur.is_some_and(|c| c[..3] == b), "").clicked() { set = Some((b, *id as i16)); } }
        let mut b: [u8; 3] = cur.map(|c| [c[0], c[1], c[2]]).unwrap_or([128; 3]); ui.spacing_mut().interact_size = vec2(40.0, 18.0); if ui.color_edit_button_srgb(&mut b).on_hover_text("Any color").changed() { set = Some((b, -1)); } else if !ui.input(|i| i.pointer.any_down()) && o.before.is_some() { d = true; } });
    let mut e = false; if let Some((b, id)) = set { let i = tint(&mut o.now, m, &c.game.db); let t = &mut o.now.tints[i]; t.color = [b[0], b[1], b[2], 0]; t.preset = id; if t.value <= 0.0 { t.value = 0.6; } e = true; d |= id >= 0; } (e, d)
}
fn shape(ui: &mut Ui, o: &mut Open, base: &Npc, edited: &mut bool, released: &mut bool) {
    let on = o.orig.morphable; let val = |n: &Npc, i: usize| n.sliders.get(i).copied().unwrap_or(0.0); let pre = |n: &Npc, i: usize| n.presets.map(|p| p[i]).filter(|v| *v != u32::MAX).unwrap_or(0);
    let say = |ui: &mut Ui, t: &str| { ui.label(RichText::new(t).size(13.0).color(MUTED)); };
    if !on { ui.add_space(6.0); say(ui, "This face comes without the shape data the sliders need, so it can't be reshaped, but the Look tab and the body weight below still work."); }
    if on { for (g, preset, items) in GROUPS { let changed = items.iter().any(|x| (val(&o.now, x.0) - val(base, x.0)).abs() > 1e-4) || preset.is_some_and(|i| pre(&o.now, i) != pre(base, i));
        if section(ui, g, changed, true, |ui| {
            if let Some(i) = preset.filter(|i| o.max[*i] > 0) { let v = pre(&o.now, i); let d = stepper(ui, "Shape", &if v == 0 { "Plain".into() } else if v > o.max[i] { v.to_string() } else { format!("{v} of {}", o.max[i]) }, true); if d != 0 { let mut p = o.now.presets.unwrap_or([0, u32::MAX, 0, 0]); p[i] = (v as i32 + d).rem_euclid(o.max[i] as i32 + 1) as u32; o.now.presets = Some(p); *edited = true; *released = true; } }
            for (i, n, a, b) in items { let r = slider(ui, &mut o.now.sliders[*i], -1.0, 1.0, n, a, b); *edited |= r.changed(); *released |= r.drag_stopped() || r.clicked() || r.double_clicked(); }
        }) { for x in items { o.now.sliders[x.0] = val(base, x.0); } if let (Some(i), Some(p)) = (preset, o.now.presets.as_mut()) { p[i] = base.presets.map(|b| b[i]).unwrap_or(0); } *edited = true; *released = true; } } }
    if section(ui, "Body weight", (o.now.weight - base.weight).abs() > 1e-3, true, |ui| { let r = slider(ui, &mut o.now.weight, 0.0, 100.0, "Neck and build", "", ""); *edited |= r.changed(); *released |= r.drag_stopped() || r.clicked() || r.double_clicked();
        if !on { say(ui, if o.orig.weighable { "In game this makes the body thinner or heavier. On the face only the neck follows, so it still fits the body." } else { "In game this makes only the body thinner or heavier. This face can't follow, so a big change can leave a visible gap at the neck." }); } }) { o.now.weight = base.weight; *edited = true; *released = true; }
}
use egui::Key as Key_;
/// The window is being drawn and a mistake in there is caught, so it needs no message box of its own.
pub static CAUGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
impl eframe::App for App {
    /// A mistake in the program must not cost anyone their changes: what was being done is dropped, and the window goes on. When it happens over and over there is no point.
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        use std::sync::atomic::Ordering::Relaxed; CAUGHT.store(self.stumbles < 3, Relaxed); let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.draw(ui, frame))); CAUGHT.store(false, Relaxed);
        match r { Ok(()) => self.stumbles = 0, Err(_) if self.stumbles < 3 => { self.stumbles += 1; if let Some(gl) = frame.gl() { unsafe { use glow::HasContext; gl.bind_framebuffer(glow::FRAMEBUFFER, None); gl.bind_vertex_array(None); gl.use_program(None); gl.disable(glow::DEPTH_TEST); } } self.drawn_state = None; self.message = Some((false, "Something went wrong with the last step. Your other changes are still here, so save them now. Details are in NPC Studio log.txt.".into())); ui.ctx().request_repaint(); }
            Err(e) => std::panic::resume_unwind(e) }
    }
}
impl App {
    fn draw(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let gl = frame.gl().unwrap().clone(); { let x = ui.ctx().clone(); self.fit(&x); if self.letters.renew() { x.set_fonts(fonts(self.letters.more())); } } self.receive(&gl, frame); if self.saving.is_some() { ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { .. }))); }
        // while the question about closing is up, keys are for it alone
        if (self.reset.is_some() || self.crowd.is_some()) && !self.closing { if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key_::Escape)) && !self.resetting() && !self.converting() { self.reset = None; self.crowd = None; } ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Text(_) | Event::Paste(_)) && !matches!(e, Event::Key { key, .. } if !matches!(key, Key_::Tab | Key_::Enter | Key_::Space)))); }
        if self.closing { if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key_::Escape)) { self.closing = false; self.close_after = false; } ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Text(_) | Event::Paste(_)) && !matches!(e, Event::Key { key, .. } if !matches!(key, Key_::Tab | Key_::Enter | Key_::Space)))); }
        if self.core.is_none() {
            self.starting(ui, frame);
        } else if self.finish.is_some() { self.finish_screen(ui);
        } else {
            if !self.notices.is_empty() { self.look_outside(); } let grid = self.group.as_ref().is_some_and(|g| g.grid()); if !grid { self.step_keys(ui); } self.bar(ui, &gl); let grid = grid && self.group.is_some(); let shelf = self.shelf.is_some() && self.target().is_some() && self.choose.is_none(); let choosing = self.picker.is_some() && self.open.is_some();
            if !grid { Panel::left("people").resizable(true).default_size(352.0).size_range(240.0..=620.0).frame(Frame::new().fill(if choosing || shelf || self.copying.is_some() { Color32::from_rgb(31, 37, 42) } else { PANEL }).inner_margin(Margin::symmetric(12, 6))).show(ui, |ui| if choosing { ui.add_enabled_ui(self.saving.is_none(), |ui| self.choosing(ui, &gl, frame)); } else if shelf { ui.add_enabled_ui(self.saving.is_none(), |ui| self.shelf_view(ui, &gl)); } else { self.gallery(ui, &gl) }); }
            if self.choose.is_some() { self.choose_side(ui, &gl, frame); self.choose_view(ui, &gl, frame); } else if grid { self.group_side(ui, &gl, frame); self.group_view(ui, &gl, frame); } else {
            if self.open.is_some() { Panel::right("details").resizable(true).default_size(330.0).size_range(290.0..=460.0).frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(16, 6))).show(ui, |ui| { self.group_return(ui, &gl, frame); self.details(ui, &gl, frame) }); }
            CentralPanel::default().frame(Frame::new().fill(BG)).show(ui, |ui| self.preview(ui, frame, &gl)); }
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key_::S)) { let c = ui.ctx().clone(); self.save_all(&c); }
        }
        let ctx = ui.ctx().clone(); if !self.closing { self.reset_asks(&ctx); self.crowd_asks(&ctx); } self.closing(&ctx); if notices::faked("stumble") && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key_::F9)) || notices::faked("fall") && self.core.is_some() { panic!("only a test"); }
        // test hook: wait until everything visible is drawn, then leave the window up for a screenshot
        let resetting = self.resetting() || self.converting(); let greeting = self.greeting(); if let Some((p, n)) = &mut self.shot { let w = |t: &Thumb| matches!(t, Thumb::Waiting); let busy = self.core.is_none() && !greeting || resetting || self.loading.is_some() || self.whole.busy() || self.picker.as_ref().is_some_and(|p| p.late) || self.saving.is_some() || self.finish.as_ref().is_some_and(|f| f.busy()) || self.choose.as_ref().is_some_and(|c| c.busy()) || self.group.as_ref().is_some_and(|g| g.busy()) || self.shelf.as_ref().is_some_and(|s| s.busy()) || self.copying.as_ref().is_some_and(|s| s.busy()) || !self.ready.is_empty() || !self.choices.is_empty() || (self.picker.is_none() && self.shelf.is_none() && self.thumbs.values().any(w)) || self.picker.as_ref().is_some_and(|p| p.thumbs.iter().zip(&p.asked).any(|(t, a)| *a && w(t))); *n = if busy { 0 } else { *n + 1 }; if *n == 12 { let _ = std::fs::write(&*p, "ready"); } ui.ctx().request_repaint(); }
    }
}
#[cfg(test)]
#[test]
fn counts_in_words() { assert_eq!(count(1, "shape"), "1 shape"); assert_eq!(count(950, "triangle"), "950 triangles"); assert_eq!(count(65_536, "triangle"), "65,536 triangles"); assert_eq!(count(1_234_567, "triangle"), "1,234,567 triangles"); }
