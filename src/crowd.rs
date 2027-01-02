//! High poly heads for everyone in the list: the line above the list, the question before it, and how far it is. Undo is that of a reset.
use super::{*, choose::{older, place_of, Crowd, Step}};
use npcstudio::high::{self, Made};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// The largest group, as for restyling.
const MOST: usize = 300;
#[derive(Default)]
struct Work { at: AtomicUsize, stop: AtomicBool }
pub struct Many { keys: Vec<Key>, work: Option<Arc<Work>>, /// what came of it, first line as the title
    said: Option<Vec<String>> }

impl App {
    /// Something that changes many people is running: nothing else can be done until it is over.
    pub(super) fn converting(&self) -> bool { self.crowd.as_ref().is_some_and(|m| m.work.is_some()) }
    /// At the end of the line with the number of people. Nothing without High Poly Head. How much room it takes there.
    pub(super) fn crowd_line(&mut self, ui: &mut Ui, rect: Rect) -> f32 {
        let c = self.core.clone().unwrap(); if c.game.high.is_empty() || !c.store.own_folder || self.list.len() < 2 || self.saving.is_some() || self.finer.making() || self.group.as_ref().is_some_and(|g| g.editing()) { return 0.0; }
        let t = "Make high poly"; let wide = ui.painter().layout_no_wrap(t.into(), FontId::proportional(12.0), MUTED).size().x + 14.0; let many = self.list.len() > MOST * 2;
        let keys: Vec<Key> = if many { vec![] } else { self.list.iter().map(|i| c.people[*i].key).filter(|k| !self.faceless.contains(k) && !c.store.pick(*k).filter(|p| p.is_face()).is_some_and(|p| high::name_of(&p.from).is_some())).collect() };
        if many || keys.len() > MOST { let r = ui.interact(Rect::from_min_max(pos2(rect.right() - wide + 14.0, rect.top()), rect.max), Id::unique("many heads off"), Sense::hover()); ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, t, FontId::proportional(12.0), Color32::from_rgb(96, 104, 110)); r.on_hover_text(format!("Pick a mod, a location or a hairstyle above first. This works for up to {MOST} people at once.")); return wide; }
        if keys.is_empty() { return 0.0; } if grouping::word(ui, Id::unique("many heads"), rect.right_center(), t, 12.0, "Put everyone in this list on the smoother head of High Poly Head. You are asked first.").1 { self.crowd = Some(Many { keys, work: None, said: None }); } wide
    }
    /// The question, and how far it is.
    pub(super) fn crowd_asks(&mut self, ctx: &Context) {
        let Some(m) = &self.crowd else { return }; let n = m.keys.len(); let (mut go, mut no) = (false, false);
        Modal::new(Id::unique("high poly question")).frame(Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(8).inner_margin(20)).show(ctx, |ui| { ui.set_width(420.0); ui.spacing_mut().item_spacing.y = 8.0; let title = |ui: &mut Ui, t: String| ui.label(RichText::new(t).font(display(19.0)).color(Color32::WHITE));
            if let Some(t) = &m.said { title(ui, t[0].clone()); for t in &t[1..] { ui.label(t); } ui.add_space(4.0); no = ui.add(Button::new(RichText::new("OK").color(BG).strong()).fill(ICE)).clicked(); return; }
            if let Some(w) = &m.work { title(ui, "Making high poly heads".into()); let at = w.at.load(Relaxed).min(n); ui.label(format!("{at} of {n}")); ui.add(ProgressBar::new(at as f32 / n.max(1) as f32).desired_height(6.0).fill(ICE)); if ui.add_enabled(!w.stop.load(Relaxed), Button::new("Stop")).on_hover_text("Nobody is changed").clicked() { w.stop.store(true, Relaxed); } ctx.request_repaint_after(std::time::Duration::from_millis(80)); return; }
            title(ui, format!("High poly heads for {}?", finish::people(n))); ui.label("Everyone in the list keeps their face, and what you changed on it. Only the head gets smoother."); ui.label(RichText::new("People whose head has no high poly version stay as they are. In game you need High Poly Head for this. You can undo it until you save.").color(MUTED)); ui.add_space(4.0);
            ui.horizontal(|ui| { go = ui.add(Button::new(RichText::new("Make high poly heads").color(BG).strong()).fill(ICE)).clicked(); no = ui.button("Cancel").clicked(); }); });
        if go { self.crowd_go(); } else if no { self.crowd = None; }
    }
    fn crowd_go(&mut self) {
        if self.saving.is_some() { self.crowd = None; return; } let Some(m) = &self.crowd else { return }; let w = Arc::new(Work::default()); let c = self.core.clone().unwrap(); let ctx = self.ctx.clone();
        let who: Vec<(Key, Option<Npc>, String)> = m.keys.iter().map(|k| (*k, c.look(*k), self.head_from(&c, *k))).collect(); if let Some(m) = &mut self.crowd { m.work = Some(w.clone()); }
        self.push(Job::Task("high poly heads", Box::new(move |c, _| { let v = high::many(&c.game, &c.cache, &c.store, who, &|| { w.at.fetch_add(1, Relaxed); ctx.request_repaint(); !w.stop.load(Relaxed) }); let stopped = w.stop.load(Relaxed);
            Box::new(move |a: &mut App, gl: &glow::Context, _: &mut eframe::Frame| { a.crowd = None; if !stopped { a.crowd_done(gl, v); } }) as Apply })));
    }
    fn crowd_done(&mut self, gl: &glow::Context, v: Vec<(Key, Made)>) {
        let c = self.core.clone().unwrap(); let st = &c.store; let (mut steps, mut had_one, mut none, mut failed) = (vec![], 0, 0, 0);
        for (k, m) in v { let (p, base) = match m { Made::Done(p, n) => (*p, Npc { wear: c.look(k).and_then(|n| n.wear), ..*n }), Made::Fine => { had_one += 1; continue } Made::No => { none += 1; continue } Made::Failed(e) => { failed += 1; log(&format!("high poly head for {}: {e}", c.game.db.edid(k))); continue } };
            let was = c.pending.lock().unwrap().get(&k).cloned(); let had = c.saved.lock().unwrap().get(&k).cloned(); let (pick, look) = (st.pick(k), c.look(k)); let here = (k, place_of(&pick, older(&c, k)));
            match was.clone().or(if st.pick_moved(k) { None } else { had.clone() }) { Some(n) => { self.faced.looks.insert(here, n); } None => { self.faced.looks.remove(&here); } }
            let old = st.choose(k, p); self.faced.looks.remove(&(k, place_of(&st.pick(k), older(&c, k)))); let next = Some(base).filter(|n| st.pick_moved(k) || had.as_ref().is_none_or(|h| !same_look(h, n))); let after = next.clone().or(had);
            self.wait_for(k, next); self.finer.before.insert(k, (pick, look)); self.misfits.retain(|x| *x != k); self.forget(gl, k); let past = self.open.as_mut().filter(|o| o.key == k).map(|o| std::mem::take(&mut o.undo)).unwrap_or_default(); steps.push(Step { key: k, pick: old, look: was, after, past, all: Some(Crowd::High) }); }
        let mut t = vec![match steps.len() { 0 => "Nobody got a high poly head".to_string(), 1 => "1 person got a high poly head".into(), n => format!("{n} people got a high poly head") }]; if had_one > 0 { t.push(format!("{} already had one.", finish::people(had_one))); } if none > 0 { t.push(format!("{} stayed as they were, because there is no high poly version of their head.", finish::people(none))); } if failed > 0 { t.push(format!("It didn't work for {}. The log says who.", finish::people(failed))); }
        log(&format!("high poly heads: {} made, {had_one} had one, {none} without, {failed} failed", steps.len())); self.message = None; self.crowd = Some(Many { keys: vec![], work: None, said: Some(t) }); let open = self.target().filter(|k| steps.iter().any(|s| s.key == *k)); if !steps.is_empty() { self.faced.undo.push(steps); } self.faced.past = None; self.dirty = true; if let Some(k) = open { self.reopened(k); }
    }
}
