//! Names beside a person in the big preview: which of their things can be seen from here, the point on each that its line goes to, and room for the names.
use crate::{dds, scene::{Head, Piece}};
use glam::{Mat4, Vec3};
use std::collections::HashMap;

/// The person is drawn this many points high, only to see what is in front.
const ROWS: usize = 400;
/// Fewer points than this are only the edge of something under other clothes.
const FEW: usize = 2;
/// A thing this far from the middle, for a person 1 wide, has its name on that side. Others go where fewer names are.
const ASIDE: f32 = 0.12;

/// `at`: a point of the thing that can be seen, in head space.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark { pub thing: usize, pub at: Vec3, pub left: bool }
pub struct Marks { /// from the top down
    pub all: Vec<Mark>, /// the points of the person farthest to the left and to the right
    pub ends: [Vec3; 2] }

/// Where a point is in the picture: 0, 0 is the top left and 1, 1 the bottom right. None: behind the eye.
pub fn on_picture(m: &Mat4, p: Vec3) -> Option<Vec3> { let c = *m * p.extend(1.0); (c.w > 1.0).then(|| Vec3::new((c.x / c.w + 1.0) / 2.0, (1.0 - c.y / c.w) / 2.0, c.z / c.w)) }

/// How solid a texture is, in a small size.
#[derive(Clone, PartialEq, Debug)]
pub struct Mask { w: usize, h: usize, a: Vec<u8> }
impl Mask {
    pub fn read(raw: &[u8]) -> Option<Mask> {
        const MOST: usize = 256; let mut d = dds::parse(raw)?; if d.cube { return None; } d.mips = d.held(); while d.mips > 1 && d.w.max(d.h) > MOST { d.data = d.data.get(d.fmt.size(d.w, d.h)..)?; (d.w, d.h) = ((d.w / 2).max(1), (d.h / 2).max(1)); d.mips -= 1; }
        let i = d.decode()?; Some(Mask { w: i.w, h: i.h, a: i.px.chunks_exact(4).map(|p| p[3]).collect() })
    }
    fn at(&self, u: f32, v: f32) -> u8 { let i = |t: f32, n: usize| ((t.rem_euclid(1.0) * n as f32) as usize).min(n.saturating_sub(1)); self.a.get(i(v, self.h) * self.w + i(u, self.w)).copied().unwrap_or(255) }
}
pub type Masks = HashMap<String, Option<Mask>>;
/// How solid a piece has to be at a point to be seen there and to hide what is behind it. None: it has no holes. Glass and veils (true) count when they are more than half solid, together with what the mesh says at its points.
fn solid(p: &Piece) -> Option<(f32, bool)> { let (f, t) = p.shape.alpha?; if f & 1 != 0 { Some((128.0, true)) } else if f & 0x200 != 0 { Some((t.max(1) as f32, false)) } else { None } }
/// How much each corner of a triangle counts at a point of the picture, where what is nearer takes more room. `w`: one divided by how far away each corner is.
fn share(v: f32, u: f32, w: [f32; 3]) -> [f32; 3] { let s = [(1.0 - v - u) * w[0], v * w[1], u * w[2]]; let all: f32 = s.iter().sum(); s.map(|x| x / all) }
/// The textures that `find` needs a mask of.
pub fn needed(h: &Head) -> Vec<&String> { let mut v: Vec<&String> = h.pieces.iter().filter(|p| p.shape.mat.is_some() && solid(p).is_some()).map(|p| &p.tex[0]).filter(|t| !t.is_empty()).collect(); v.sort(); v.dedup(); v }
/// `tags`: which thing each of the last pieces of `h` belongs to; those before them are the head. `wide`: width of the picture for a height of 1. `clear`: the part of the width that names can cover on each side, where no line ends if it can be helped. `masks`: where the textures have holes. None: nothing of the person is in the picture.
pub fn find(h: &Head, tags: &[usize], m: &Mat4, wide: f32, clear: f32, masks: &Masks) -> Option<Marks> {
    let cols = ((ROWS as f32 * wide) as usize).clamp(1, ROWS * 4); let size = Vec3::new(cols as f32, ROWS as f32, 1.0); let mut near = vec![(f32::MAX, None); cols * ROWS]; let first = h.pieces.len().saturating_sub(tags.len());
    for (i, p) in h.pieces.iter().enumerate() {
        let Some(mat) = &p.shape.mat else { continue }; let one_side = mat.flags2 & 0x10 == 0; let holes = solid(p).map(|s| (s, masks.get(&p.tex[0]).and_then(|m| m.as_ref()))).filter(|(s, m)| s.1 || m.is_some()); // drawn as in `render.rs`
        let uv = |i: u16| p.shape.uv.get(i as usize).copied().unwrap_or_default(); let faint = |i: u16| p.shape.col.get(i as usize).map_or(1.0, |c| c[3] as f32 / 255.0); let near_by = |i: u16| { let q: Vec3 = p.shape.pos[i as usize].into(); 1.0 / (*m * p.shape.view.map_or(q, |x| x.apply(q)).extend(1.0)).w };
        let tag = i.checked_sub(first).map(|i| tags[i]); let v: Vec<Option<Vec3>> = p.shape.pos.iter().map(|q| on_picture(m, p.shape.view.map_or((*q).into(), |x| x.apply((*q).into()))).map(|q| q * size)).collect();
        for t in &p.shape.tris { let [Some(a), Some(b), Some(c)] = t.map(|i| v.get(i as usize).copied().flatten()) else { continue }; let (lo, hi) = (a.min(b).min(c), a.max(b).max(c)); let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x); if area == 0.0 || !area.is_finite() || one_side && area > 0.0 { continue; } // seen from behind
            let range = |lo: f32, hi: f32, n: usize| (lo - 0.5).ceil().max(0.0) as usize..((hi - 0.5).floor() + 1.0).clamp(0.0, n as f32) as usize;
            for y in range(lo.y, hi.y, ROWS) { for x in range(lo.x, hi.x, cols) { let (px, py) = (x as f32 + 0.5, y as f32 + 0.5); let v = ((px - a.x) * (c.y - a.y) - (py - a.y) * (c.x - a.x)) / area; let w = ((b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x)) / area; if v < 0.0 || w < 0.0 || v + w > 1.0 { continue; }
                let z = a.z + (b.z - a.z) * v + (c.z - a.z) * w; let n = &mut near[y * cols + x]; if z < n.0 && holes.is_none_or(|((least, blend), mask)| { let s = share(v, w, t.map(near_by)); let sum = |f: &dyn Fn(u16) -> f32| (0..3).map(|k| s[k] * f(t[k])).sum::<f32>(); mask.map_or(255.0, |m| m.at(sum(&|i| uv(i)[0]), sum(&|i| uv(i)[1])) as f32) * if blend { sum(&faint) } else { 1.0 } >= least }) { *n = (z, tag); } } } }
    }
    let back = m.inverse(); let mut seen: Vec<Vec<Vec3>> = vec![]; let mut ends: Option<[Vec3; 2]> = None;
    for (i, (z, tag)) in near.into_iter().enumerate().filter(|n| n.1.0 < f32::MAX) { let p = Vec3::new((i % cols) as f32 + 0.5, (i / cols) as f32 + 0.5, z); let e = ends.get_or_insert([p; 2]); if p.x < e[0].x { e[0] = p; } if p.x > e[1].x { e[1] = p; } if let Some(t) = tag { if seen.len() <= t { seen.resize(t + 1, vec![]); } seen[t].push(p); } }
    let ends = ends?; let (middle, width) = ((ends[0].x + ends[1].x) / 2.0, (ends[1].x - ends[0].x).max(1.0)); let world = |p: Vec3| { let p = p / size; back.project_point3(Vec3::new(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, p.z)) }; let mean = |v: &[Vec3]| v.iter().sum::<Vec3>() / v.len() as f32;
    let mut found: Vec<(usize, Vec3, &Vec<Vec3>)> = seen.iter().enumerate().filter(|s| s.1.len() >= FEW).map(|(t, v)| (t, mean(v), v)).collect(); found.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    // those to one side first, so that the others can even it out
    let side = |x: f32| { let d = (x - middle) / width; (d.abs() > ASIDE).then_some(d < 0.0) }; let mut count = [0; 2]; for f in &found { if let Some(l) = side(f.1.x) { count[l as usize] += 1; } }
    let mut all: Vec<(f32, Mark)> = found.into_iter().map(|(thing, c, v)| { let left = side(c.x).unwrap_or_else(|| { let l = count[1] < count[0]; count[l as usize] += 1; l });
        // of a pair, such as boots, the one on that side
        let half: Vec<Vec3> = v.iter().filter(|p| if left { p.x <= c.x } else { p.x >= c.x }).copied().collect(); let free = |v: &[Vec3]| -> Vec<Vec3> { v.iter().filter(|p| p.x > clear * size.x && p.x < (1.0 - clear) * size.x).copied().collect() }; let half = [free(&half), free(v), half].into_iter().find(|v| !v.is_empty()).unwrap_or_else(|| v.clone()); let c = mean(&half); let far = |p: &Vec3| (p.x - c.x).powi(2) + (p.y - c.y).powi(2);
        let at = half.iter().copied().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap(); (at.y, Mark { thing, at: world(at), left }) }).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0)); Some(Marks { all: all.into_iter().map(|m| m.1).collect(), ends: ends.map(world) })
}
/// The top of each name in a column. `v`: where its line ends and how high it is, from the top down. They stay in order and don't cover each other, even when there is too little room.
pub fn stack(v: &[(f32, f32)], top: f32, bottom: f32, gap: f32) -> Vec<f32> {
    let mut y: Vec<f32> = vec![]; let mut at = top; for (want, h) in v { let t = (want - h / 2.0).max(at); y.push(t); at = t + h + gap; }
    let mut low = bottom; for (t, (_, h)) in y.iter_mut().zip(v).rev() { *t = t.min(low - h); low = *t - gap; }
    let mut at = top; for (t, (_, h)) in y.iter_mut().zip(v) { *t = t.max(at); at = *t + h + gap; } y
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{face::{Npc, Race}, nif::{Material, Shape}, render::Camera, scene};
    /// Squares that face the front: middle, half its size and how far forward.
    fn person(l: &[&[(f32, f32, f32, f32)]]) -> Head {
        let pieces = l.iter().map(|l| { let mut s = Shape::bare(); for (x, z, r, y) in *l { let n = s.pos.len() as u16; s.pos.extend([[x - r, *y, z - r], [x + r, *y, z - r], [x + r, *y, z + r], [x - r, *y, z + r]]); s.tris.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]); } s.mat = Some(Material { flags2: 0x10, ..Default::default() }); s.uv = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]].repeat(s.pos.len() / 4); scene::piece(s, None, true) }).collect();
        Head { npc: Npc::default(), race: Race::default(), race_morph: String::new(), exported: true, pieces, skin: None, notes: vec![], morphable: false, weighable: false, match_rms: None, mesh: None, paint: None, skin_ok: true, slots: vec![], keep: vec![], fix: None }
    }
    fn look(yaw: f32) -> Mat4 { Camera { yaw, pitch: 0.0, dist: 300.0, pan: [0.0, -40.0] }.matrix(1.0).0 }
    const HEAD: &[(f32, f32, f32, f32)] = &[(0.0, 0.0, 8.0, 0.0)]; const ROBE: &[(f32, f32, f32, f32)] = &[(0.0, -45.0, 30.0, 0.0)]; const BOOTS: &[(f32, f32, f32, f32)] = &[(-12.0, -90.0, 6.0, 0.0), (12.0, -90.0, 6.0, 0.0)];
    fn things(m: &Marks) -> Vec<usize> { let mut v: Vec<usize> = m.all.iter().map(|m| m.thing).collect(); v.sort(); v }
    #[test] fn only_what_is_seen() {
        let cape: &[_] = &[(0.0, -45.0, 28.0, -5.0)]; let shirt: &[_] = &[(0.0, -40.0, 10.0, -1.0)]; let h = person(&[HEAD, ROBE, BOOTS, cape, shirt]); let tags = [1, 2, 3, 4];
        assert_eq!(things(&find(&h, &tags, &look(0.0), 1.0, 0.0, &Masks::new()).unwrap()), [1, 2]); assert_eq!(things(&find(&h, &tags, &look(std::f32::consts::PI), 1.0, 0.0, &Masks::new()).unwrap()), [1, 2, 3]);
        // away from the camera, and an empty picture
        let far = Camera { pan: [900.0, 0.0], ..Default::default() }.matrix(1.0).0; assert!(find(&h, &tags, &far, 1.0, 0.0, &Masks::new()).is_none()); assert!(find(&person(&[]), &[], &look(0.0), 1.0, 0.0, &Masks::new()).is_none());
    }
    /// Helpers that are never drawn hide nothing and have no name, and neither has the back of something with one side.
    #[test] fn only_what_is_drawn() {
        let front: &[_] = &[(0.0, -45.0, 30.0, 9.0)]; let mut h = person(&[HEAD, ROBE, front]); let see = |h: &Head| things(&find(h, &[1, 2], &look(0.0), 1.0, 0.0, &Masks::new()).unwrap()); assert_eq!(see(&h), [2]);
        let mat = h.pieces[2].shape.mat.take(); assert_eq!(see(&h), [1]); h.pieces[2].shape.mat = mat; h.pieces[2].shape.mat.as_mut().unwrap().flags2 = 0; assert_eq!(see(&h), [1]); for t in &mut h.pieces[2].shape.tris { t.swap(1, 2); } assert_eq!(see(&h), [2]);
    }
    /// Through the left half of this cape the robe is seen, and each line ends where its thing is.
    #[test] fn holes() {
        let front: &[_] = &[(0.0, -45.0, 30.0, 9.0)]; let mut h = person(&[HEAD, ROBE, front]); h.pieces[2].tex[0] = "cape".into(); let masks: Masks = [("cape".to_string(), Some(Mask { w: 2, h: 1, a: vec![100, 200] }))].into(); let m = look(0.0);
        for (alpha, seen) in [(None, vec![2]), (Some((0x200, 90)), vec![2]), (Some((0x200, 150)), vec![1, 2]), (Some((0x200, 201)), vec![1]), (Some((1, 0)), vec![1, 2])] { h.pieces[2].shape.alpha = alpha; let f = find(&h, &[1, 2], &m, 1.0, 0.0, &masks).unwrap(); assert_eq!(things(&f), seen, "{alpha:?}"); assert_eq!(needed(&h).len(), alpha.is_some() as usize); if seen.len() == 2 { for k in &f.all { assert_eq!(k.at.x < 0.0, k.thing == 1, "{k:?}"); } } }
        // points of the mesh can be faint too, but that only counts for what is blended
        h.pieces[2].shape.col = [[255, 255, 255, 0], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 0]].into(); for (alpha, seen) in [((1, 0), vec![1, 2]), ((0x200, 90), vec![2])] { h.pieces[2].shape.alpha = Some(alpha); assert_eq!(things(&find(&h, &[1, 2], &m, 1.0, 0.0, &Masks::new()).unwrap()), seen); }
        for c in &mut h.pieces[2].shape.col { c[3] = 0; } h.pieces[2].shape.alpha = Some((1, 0)); assert_eq!(things(&find(&h, &[1, 2], &m, 1.0, 0.0, &Masks::new()).unwrap()), [1]); h.pieces[2].shape.col.clear();
        // a texture that could not be read has no holes
        assert_eq!(things(&find(&h, &[1, 2], &m, 1.0, 0.0, &Masks::new()).unwrap()), [2]);
    }
    /// The middle of a slanted triangle's side is not in the middle of the picture of it, but both corners count the same there.
    #[test] fn slanted() {
        let m = look(0.3); let c = [Vec3::new(-20.0, -150.0, -40.0), Vec3::new(20.0, 200.0, -40.0), Vec3::new(0.0, 0.0, 0.0)]; let w = c.map(|p| 1.0 / (m * p.extend(1.0)).w); let x = |p: Vec3| on_picture(&m, p).unwrap(); let (a, b, mid) = (x(c[0]), x(c[1]), x((c[0] + c[1]) / 2.0));
        let v = (mid - a).truncate().length() / (b - a).truncate().length(); assert!((v - 0.5).abs() > 0.1, "{v}"); let s = share(v, 0.0, w); assert!((s[0] - 0.5).abs() < 1e-3 && (s[1] - 0.5).abs() < 1e-3 && s[2] == 0.0, "{s:?}");
    }
    /// The line ends on the thing itself, not between two boots, and names are shared out between the sides.
    #[test] fn on_the_thing() {
        let glove: &[_] = &[(-45.0, -40.0, 5.0, 0.0)]; let other: &[_] = &[(45.0, -40.0, 5.0, 0.0)]; let h = person(&[HEAD, ROBE, BOOTS, glove, other]); let m = look(0.0); let f = find(&h, &[1, 2, 3, 4], &m, 1.0, 0.0, &Masks::new()).unwrap(); let of = |t| *f.all.iter().find(|m| m.thing == t).unwrap();
        for (t, l) in [(1, ROBE), (2, BOOTS), (3, glove), (4, other)] { let p = of(t).at; assert!(p.y.abs() < 0.2 && l.iter().any(|q| (p.x - q.0).abs() <= q.2 + 0.1 && (p.z - q.1).abs() <= q.2 + 0.1), "{t} {p}"); }
        let x = |p: Vec3| on_picture(&m, p).unwrap().x; assert!(of(3).left != of(4).left && of(1).left != of(2).left); for k in &f.all { assert_eq!(k.left, x(k.at) < 0.5, "{k:?}"); } assert!((x(f.ends[0]) - x(f.ends[1])).abs() > 0.5 && x(f.ends[0]) < x(f.ends[1]));
        // close by, no line ends under the names at the sides, unless there is nothing of the thing in between
        let near = Camera { yaw: 0.0, pitch: 0.0, dist: 230.0, pan: [0.0, -40.0] }.matrix(1.0).0; let x = |f: &Marks, t| on_picture(&near, f.all.iter().find(|m| m.thing == t).unwrap().at).unwrap().x; let (a, b) = (find(&h, &[1, 2, 3, 4], &near, 1.0, 0.0, &Masks::new()).unwrap(), find(&h, &[1, 2, 3, 4], &near, 1.0, 0.45, &Masks::new()).unwrap()); assert!((x(&a, 1) - 0.5).abs() > 0.1 && (x(&b, 1) - 0.5).abs() < 0.05 && x(&a, 3) == x(&b, 3));
    }
    #[test] fn names_in_a_column() {
        assert_eq!(stack(&[(50.0, 20.0), (100.0, 20.0)], 0.0, 200.0, 5.0), [40.0, 90.0]); assert_eq!(stack(&[(50.0, 20.0), (52.0, 20.0)], 0.0, 200.0, 5.0), [40.0, 65.0]); assert_eq!(stack(&[(5.0, 20.0), (190.0, 20.0), (199.0, 20.0)], 10.0, 200.0, 5.0), [10.0, 155.0, 180.0]);
        assert_eq!(stack(&[(5.0, 20.0), (9.0, 20.0)], 0.0, 30.0, 5.0), [0.0, 25.0]); assert!(stack(&[], 0.0, 9.0, 5.0).is_empty());
    }
}
