//! Changing clothes: a line for the whole outfit and for each place on the body, and what the menus with pictures offer there.
use super::*;
use npcstudio::{outfit::Body, wear::{self, place, Choice, Stock, BODY, PLACES}};

/// The menu with whole outfits, beside those of the single places.
pub(super) const ALL: u8 = PLACES.len() as u8;
/// Everything someone of one race and sex can wear. It is read when the Outfit tab opens.
#[derive(Default)]
pub struct Closet { stock: Option<((Key, bool), Option<Arc<Stock>>)> }
pub(super) fn title(p: u8) -> &'static str { PLACES.get(p as usize).copied().unwrap_or("Whole outfit") }
impl App {
    /// Why this person can't get other clothes here.
    pub(super) fn fixed_clothes(&self) -> Option<&'static str> {
        let (c, o) = (self.core.as_ref()?, self.open.as_ref()?); if wear::borrows(&o.orig.npc) { Some("They share their clothes with somebody else, so they can't be changed yet.") } else if c.game.outfits_from.contains_key(&o.key) { Some("SkyPatcher sets their clothes while the game runs, so they can't be changed here.") } else { None }
    }
    /// Give the open person these clothes; None: their own again.
    pub(super) fn wear(&mut self, gl: &glow::Context, frame: &mut eframe::Frame, w: Option<Vec<Key>>) { let Some(o) = &mut self.open else { return }; let mut n = o.now.clone(); n.wear = w; let b = std::mem::replace(&mut o.now, n); commit(o, b); self.redress(gl); self.keep(gl, frame); }
    /// What they wear now and the shields that go with it, once that is known.
    fn wearing(&self) -> Option<&Body> { self.whole.body_of(&self.open.as_ref()?.head) }
    fn stock(&self) -> Option<Arc<Stock>> { let o = self.open.as_ref()?; self.closet.stock.as_ref().filter(|s| s.0 == (o.head.race.key, o.now.female))?.1.clone() }
    /// Everything that a menu with clothes needs is there.
    pub(super) fn closet_ready(&self) -> bool { self.fixed_clothes().is_some() || self.wearing().is_some() && self.stock().is_some() }
    /// Read what there is to wear, once for everyone of a race and sex.
    pub(super) fn tend_closet(&mut self) {
        let Some(o) = self.open.as_ref().filter(|_| self.whole.listed) else { return }; let race = o.head.race.clone(); let who = (race.key, o.now.female); if self.closet.stock.as_ref().is_some_and(|s| s.0 == who) { return; } self.closet.stock = Some((who, None));
        self.push(Job::Task("clothes", Box::new(move |c, _| { let s = guard(|| Some(Stock::new(&c.game.db, &race, who.1))).unwrap_or_default();
            Box::new(move |a: &mut App, _: &glow::Context, _: &mut eframe::Frame| { a.letters.need_all(s.outfits.iter().chain(&s.pieces).map(|x| x.name.as_str())); if let Some(x) = a.closet.stock.as_mut().filter(|x| x.0 == who) { x.1 = Some(Arc::new(s)); } }) as Apply })));
    }
    /// What the menu of a place offers, with more about each thing. Only what can go with the rest: nothing that would take the clothes off the body.
    pub(super) fn clothes(&self, p: u8) -> Vec<(Key, String)> {
        let (Some(b), Some(s), None) = (self.wearing(), self.stock(), self.fixed_clothes()) else { return vec![] }; let db = &self.core.as_ref().unwrap().game.db;
        if p == ALL { return s.outfits.iter().map(|x| (x.key, npcstudio::outfit::title(db, x.items[0].0))).collect(); }
        let mut v: Vec<(Key, String)> = s.pieces.iter().filter(|x| place(x.items[0].1) == p && wear::put(&b.worn, x.items[0]).is_some()).map(|x| (x.key, x.name.clone())).collect();
        for w in b.worn.iter().filter(|w| place(w.1) == p) { if !v.iter().any(|x| x.0 == w.0) { v.push((w.0, npcstudio::outfit::title(db, w.0))); } } v
    }
    /// All the things in an outfit, for the menu of outfits.
    pub(super) fn contents(&self, k: Key) -> Option<(usize, String)> { self.stock()?.outfits.iter().find(|x| x.key == k).map(|x| (x.items.len(), x.name.clone())) }
    /// The clothes after something was picked in the menu of a place; None: nothing there.
    pub(super) fn dressed(&self, p: u8, pick: Option<Key>) -> Option<Vec<Key>> {
        let now = self.open.as_ref()?.now.wear.clone(); let (Some(b), Some(s)) = (self.wearing(), self.stock()) else { return now }; let find = |v: &[Choice], k: Key| v.iter().find(|x| x.key == k).map(|x| x.items.clone());
        let Some(k) = pick else { return if p == BODY || p == ALL { now } else { Some(b.worn.iter().filter(|w| place(w.1) != p).map(|w| w.0).chain(b.shields.iter().copied()).collect()) } };
        if p == ALL { return find(&s.outfits, k).map(|v| v.iter().map(|w| w.0).collect()).or(now); } if b.worn.iter().any(|w| w.0 == k) { return now; }
        find(&s.pieces, k).and_then(|v| wear::put(&b.worn, v[0])).map(|v| v.into_iter().chain(b.shields.iter().copied()).collect()).or(now)
    }
    /// What is marked in the menu of a place.
    pub(super) fn worn_at(&self, p: u8) -> Option<Key> {
        let b = self.wearing()?; if p != ALL { return b.worn.iter().find(|w| place(w.1) == p).map(|w| w.0); } let on: HashSet<Key> = b.worn.iter().map(|w| w.0).chain(b.shields.iter().copied()).collect();
        self.stock()?.outfits.iter().find(|x| x.items.len() == on.len() && x.items.iter().all(|i| on.contains(&i.0))).map(|x| x.key)
    }
}
/// The Outfit tab. `slot`: the menu that is open.
pub(super) fn outfit_tab(ui: &mut Ui, w: &mut whole::Worn, slot: Option<Slot>, pick: &mut Option<Slot>) {
    let small = |t: &str| Label::new(RichText::new(t).size(12.5).color(MUTED)).wrap(); ui.add_space(6.0);
    let Some(b) = &w.body else { ui.add(small("Looking at what they wear…")); return }; if let Some(t) = w.fixed { ui.add(small(t)); ui.add_space(4.0); } if b.random { return; }
    let can = w.can && w.fixed.is_none(); let mods = |i: usize| match w.origins.as_ref().and_then(|o| o.of.get(i)).cloned() { Some((Some(a), Some(t))) => format!("{a}, textures from {t}"), Some((Some(a), None)) => a, Some((None, Some(t))) => format!("textures from {t}"), _ => String::new() };
    let mut row = |ui: &mut Ui, p: u8, value: &str, from: Option<&str>| { ui.add_enabled_ui(can, |ui| if chooser(ui, value, from, slot == Some(Slot::Wear(p))) { *pick = Some(Slot::Wear(p)); }); };
    let by = if w.picked { "Picked by you".into() } else { w.origins.as_ref().and_then(|o| o.by.clone()).map(|t| { let t = t.strip_prefix("Outfit ").unwrap_or(&t).trim_end_matches('.').to_string(); t[..1].to_uppercase() + &t[1..] }).unwrap_or_default() };
    let names: Vec<&str> = b.worn.iter().zip(b.things.iter().skip(1)).filter(|x| place(x.0.1) == BODY).chain(b.worn.iter().zip(b.things.iter().skip(1)).filter(|x| place(x.0.1) != BODY)).map(|x| x.1.name.as_str()).collect();
    if section(ui, title(ALL), w.picked && can, true, |ui| { row(ui, ALL, &if names.is_empty() { "Nothing".into() } else { names.join(", ") }, Some(&by).filter(|t| !t.is_empty()).map(|t| t.as_str())); if b.example && !w.picked { ui.add(small("In game they can wear something else: their outfit is picked from a list.")); } }) { w.back = true; }
    section(ui, "Single pieces", false, true, |ui| { ui.spacing_mut().item_spacing.y = 4.0; for p in 0..ALL {
        let on: Vec<usize> = (0..b.worn.len()).filter(|i| place(b.worn[*i].1) == p).collect(); if on.is_empty() && (!w.offers[p as usize] || !b.allowed() && p != BODY) { continue; }
        ui.horizontal(|ui| { let (r, _) = ui.allocate_exact_size(vec2(50.0, if on.is_empty() { 36.0 } else { 48.0 }), Sense::hover()); ui.painter().text(r.left_center(), Align2::LEFT_CENTER, title(p), FontId::proportional(13.0), MUTED);
            let name = on.iter().filter_map(|i| b.things.get(i + 1)).map(|t| t.name.as_str()).collect::<Vec<_>>().join(", "); let from = on.first().map(|i| w.origins.as_ref().and_then(|o| o.of.get(i + 1)?.0.clone()).unwrap_or_default()); let all = ui.vertical(|ui| row(ui, p, if on.is_empty() { "None" } else { &name }, from.as_deref())).response; if let Some(i) = on.first() { all.on_hover_text(format!("{name}\nFrom {}", mods(i + 1))); } }); } });
    if let Some(on) = &mut w.hat { ui.add_space(4.0); whole::switch(ui, on, "Show headgear"); }
    let t = mods(0); if !t.is_empty() { ui.add_space(10.0); ui.add(small(&format!("Body from {t}"))); }
}
impl App {
    /// The places for which there is anything to wear.
    pub(super) fn offers(&self) -> [bool; PLACES.len()] { let mut v = [false; PLACES.len()]; if let Some(s) = self.stock() { for x in &s.pieces { v[place(x.items[0].1) as usize] = true; } } v }
}
