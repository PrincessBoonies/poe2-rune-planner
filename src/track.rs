//! Which Remnant is this? Keeps one entry per Remnant over several key presses.
//!
//! The Remnant icons on the map overlay work as name tags: their pattern is the same in every picture, only shifted
//! by how far the player walked. The runes on the bars are extra evidence. If two answers are about equally good,
//! the reading is refused and the player is asked to press again: never guess.
use crate::reader::Slot;
use std::collections::HashMap;

/// A bar must stand this close to its icon (map pixels at 1440p).
const LINK: f64 = 16.0;
/// An icon may be this far off.
const TOL: f64 = 3.6;
/// Evidence needed for the best answer, and its lead over the second best.
const NEED: f64 = 2.0;
const GAP: f64 = 1.0;

/// From a place on the screen (1440p, x from the middle of the screen) to the map overlay, relative to the player's mark.
const FIT_H: f64 = -1525.0;
const FIT_P: f64 = 204.44117697611568;
const FIT_Q: f64 = -402768.70937237627;
const FIT_R: f64 = 157.58225345533126;
/// The player's mark on the map overlay, below the top of a 1440 pixel high screen.
pub const PLAYER_Y: f64 = 699.0;

pub fn on_map(x: f64, y: f64) -> (f64, f64) {
    let d = 1.0 / (y - FIT_H);
    (FIT_R * x * d, FIT_P + FIT_Q * d)
}

fn on_screen(mx: f64, my: f64) -> (f64, f64) {
    if my >= FIT_P - 1.0 {
        return (1e9, 1e9);
    }
    let y = FIT_H + FIT_Q / (my - FIT_P);
    (mx * (y - FIT_H) / FIT_R, y)
}

/// What stands on a bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Runes {
    pub slots: Vec<Slot>,
    /// bit i = slot i has a crown
    pub crowns: u16,
    /// Some(true) = rerolled, None = the sign was not visible
    pub rerolled: Option<bool>,
}

impl Runes {
    pub fn lit(&self) -> usize {
        self.slots.iter().filter(|s| **s != Slot::Empty).count()
    }
    pub fn open(&self) -> bool {
        self.slots.contains(&Slot::Empty)
    }
}

/// One bar in the current picture.
#[derive(Clone, Debug)]
pub struct Seen {
    /// middle of the bar: pixels from the middle of the screen, pixels from the top (1440p)
    pub x: f64,
    pub y: f64,
    pub runes: Runes,
    /// only partly visible: never changes the list
    pub cut: bool,
}

/// One Remnant.
#[derive(Clone, Debug)]
pub struct Place {
    /// on the map overlay, relative to where the player stood at the first reading
    pub x: f64,
    pub y: f64,
    /// the place comes from the icon itself, not only from the bar
    pub icon: bool,
    /// best likeness of the icon and in how many pictures it was found
    pub best: f64,
    pub times: u32,
    pub runes: Option<Runes>,
    /// number in the list, in the order of reading (0 = not read yet)
    pub no: u32,
    /// the runes changed since the first reading (reroll)
    pub replaced: bool,
}

fn same(a: &[Slot], b: &[Slot]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y || *x == Slot::Unknown || *y == Slot::Unknown)
}

/// Can entry `e` have become bar `r` without a reroll?
pub fn grows(e: &Runes, r: &Runes) -> bool {
    if same(&e.slots, &r.slots) {
        return e.crowns == r.crowns;
    }
    if e.open() && e.lit() == 1 && !r.open() && r.slots.len() <= e.slots.len() {
        // a recipe was chosen; it may be shorter than the bar, then the crowns behind its end are gone
        let i = e.slots.iter().position(|s| *s != Slot::Empty).unwrap();
        let keep = (1u32 << r.slots.len()) as u16 - 1;
        return i < r.slots.len() && (r.slots[i] == e.slots[i] || r.slots[i] == Slot::Unknown) && r.crowns == e.crowns & keep;
    }
    false
}

/// A partly visible bar against a complete one.
fn agrees(part: &Runes, full: &Runes) -> bool {
    let (a, b) = (&part.slots, &full.slots);
    let fits = |x: &Slot, y: &Slot| *x == Slot::Unknown || x == y;
    b.len() >= a.len() && (a.iter().zip(b).all(|(x, y)| fits(x, y)) || a.iter().rev().zip(b.iter().rev()).all(|(x, y)| fits(x, y)))
}

/// A rectangle on the screen: x from the middle, y from the top (1440p)
pub type Area = (f64, f64, f64, f64);

/// Everything one picture says about Remnants.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub bars: Vec<Seen>,
    /// map icons: x from the middle of the screen, y from the top (1440p), likeness
    pub icons: Vec<(f64, f64, f64)>,
    /// half of the screen width at 1440p
    pub half_w: f64,
    /// parts of the screen covered by windows of the game
    pub covered: Vec<Area>,
}

impl View {
    /// A bar standing here could not have been missed.
    fn clear(&self, x: f64, y: f64) -> bool {
        let w = self.half_w;
        x.abs() < w - 260.0
            && 130.0 < y
            && y < 1110.0
            && !(x > w - 480.0 && y < 720.0)
            && !(x < 800.0 - w && y < 260.0)
            && !self.covered.iter().any(|a| a.0 - 260.0 < x && x < a.2 + 260.0 && a.1 - 40.0 < y && y < a.3 + 40.0)
    }
}

#[derive(Clone, Debug)]
pub enum Linked {
    /// for every bar the index of its Remnant (None = only partly visible and unknown), and how the map moved
    Yes { bars: Vec<Option<usize>>, shift: (f64, f64) },
    /// could not tell safely which Remnants these are; nothing was changed
    Unsure,
}

#[derive(Clone, Debug, Default)]
pub struct Tracker {
    pub places: Vec<Place>,
    /// evidence of the last reading: best, second best (for the log file)
    pub evidence: (f64, f64),
    next: u32,
}

impl Tracker {
    pub fn read_count(&self) -> usize {
        self.places.iter().filter(|p| p.runes.is_some()).count()
    }

    /// Remnants known from the map. A single weak find does not count: bright snow can look a little like the icon.
    pub fn known_count(&self) -> usize {
        self.places.iter().filter(|p| p.runes.is_some() || p.icon && (p.times >= 2 || p.best >= 0.88)).count()
    }

    fn score(&self, mut c: (f64, f64), v: &View, icons: &[(f64, f64, f64)], spots: &[(f64, f64)]) -> (f64, (f64, f64)) {
        let mut hit: Vec<(usize, usize)> = Vec::new();
        for _ in 0..2 {
            hit.clear();
            for (a, i) in icons.iter().enumerate() {
                for (b, p) in self.places.iter().enumerate() {
                    if p.icon && (i.0 - p.x - c.0).abs() <= TOL && (i.1 - p.y - c.1).abs() <= TOL {
                        hit.push((a, b));
                    }
                }
            }
            let (mut w, mut x, mut y) = (0.0, 0.0, 0.0);
            for &(a, b) in &hit {
                let k = (icons[a].2 - 0.6).max(0.05);
                w += k;
                x += k * (icons[a].0 - self.places[b].x);
                y += k * (icons[a].1 - self.places[b].y);
            }
            if w > 0.0 {
                c = (x / w, y / w);
            }
        }
        let mut s: f64 = hit.iter().map(|&(a, _)| ((icons[a].2 - 0.62) * 3.0).clamp(0.15, 1.0)).sum();
        let mut used = vec![false; self.places.len()];
        for (r, m) in v.bars.iter().zip(spots) {
            let (x, y) = (m.0 - c.0, m.1 - c.1);
            let near = (0..used.len()).filter(|&k| !used[k]).map(|k| ((x - self.places[k].x).hypot(y - self.places[k].y), k)).min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((d, k)) = near.filter(|n| n.0 <= 14.0) else { continue };
            used[k] = true;
            let near = 1.0 - d / 28.0;
            s += match &self.places[k].runes {
                e if r.cut => 0.3 * near * e.as_ref().is_some_and(|e| agrees(&r.runes, e)) as u8 as f64,
                None => 0.4 * near,
                Some(e) if grows(e, &r.runes) => near * if r.runes.lit() > 1 { 1.6 } else { 1.1 },
                // rerolled since: other runes are expected
                Some(e) if r.runes.rerolled == Some(true) && e.rerolled != Some(true) => 0.3 * near,
                Some(_) => -1.2,
            };
        }
        for (k, p) in self.places.iter().enumerate() {
            if !used[k] && p.runes.is_some() {
                let (x, y) = on_screen(p.x + c.0, p.y + c.1);
                if v.clear(x, y) {
                    s -= 0.9;
                }
            }
        }
        (s, c)
    }

    /// Find how far the map moved since the first reading: (best, second best, shift)
    fn align(&self, v: &View, icons: &[(f64, f64, f64)], spots: &[(f64, f64)]) -> Option<(f64, f64, (f64, f64))> {
        let mut votes: HashMap<(i32, i32), f64> = HashMap::new();
        for i in icons {
            for p in self.places.iter().filter(|p| p.icon) {
                let (a, b) = (((i.0 - p.x) / 3.0).round() as i32, ((i.1 - p.y) / 3.0).round() as i32);
                let w = (i.2 - 0.6).max(0.05);
                for u in -1..=1 {
                    for z in -1..=1 {
                        *votes.entry((a + u, b + z)).or_default() += if u == 0 && z == 0 { w } else { w / 2.0 };
                    }
                }
            }
        }
        let mut votes: Vec<((i32, i32), f64)> = votes.into_iter().collect();
        votes.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut cand: Vec<(f64, f64)> = votes.iter().take(14).map(|(k, _)| (k.0 as f64 * 3.0, k.1 as f64 * 3.0)).collect();
        for (r, m) in v.bars.iter().zip(spots).filter(|(r, _)| !r.cut) {
            for p in &self.places {
                if p.runes.as_ref().is_some_and(|e| grows(e, &r.runes)) {
                    cand.push((m.0 - p.x, m.1 - p.y));
                }
            }
        }
        let mut l: Vec<(f64, (f64, f64))> = cand.into_iter().map(|c| self.score(c, v, icons, spots)).collect();
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        let b = *l.first()?;
        let second = l.iter().find(|z| (z.1 .0 - b.1 .0).hypot(z.1 .1 - b.1 .1) > 7.0).map_or(0.0, |z| z.0);
        Some((b.0, second, b.1))
    }

    /// Take over one picture.
    pub fn press(&mut self, v: &View) -> Linked {
        let icons: Vec<(f64, f64, f64)> = v.icons.iter().map(|i| (i.0, i.1 - PLAYER_Y, i.2)).collect();
        let spots: Vec<(f64, f64)> = v.bars.iter().map(|b| on_map(b.x, b.y)).collect();
        let mut o = (0.0, 0.0);
        if self.places.iter().any(|p| p.runes.is_some()) {
            let Some((best, second, shift)) = self.align(v, &icons, &spots) else {
                self.evidence = (0.0, 0.0);
                return Linked::Unsure;
            };
            self.evidence = (best, second);
            if best < NEED || best - second.max(0.0) < GAP {
                return Linked::Unsure;
            }
            o = shift;
        } else {
            // nothing read so far: start afresh
            self.places.clear();
        }
        for i in &icons {
            let w = (i.0 - o.0, i.1 - o.1);
            let near = self.places.iter_mut().map(|p| ((p.x - w.0).hypot(p.y - w.1), p)).min_by(|a, b| a.0.total_cmp(&b.0));
            match near {
                Some((d, p)) if p.icon && d <= TOL => {
                    p.times += 1;
                    p.best = p.best.max(i.2);
                }
                Some((d, p)) if !p.icon && d <= 14.0 => {
                    (p.x, p.y, p.icon, p.times, p.best) = (w.0, w.1, true, 1, i.2);
                }
                n => {
                    if i.2 >= 0.80 && n.is_none_or(|n| n.0 > 6.0) {
                        self.places.push(Place { x: w.0, y: w.1, icon: true, best: i.2, times: 1, runes: None, no: 0, replaced: false });
                    }
                }
            }
        }
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for (x, (r, m)) in v.bars.iter().zip(&spots).enumerate() {
            for (y, p) in self.places.iter().enumerate() {
                let d = (m.0 - o.0 - p.x).hypot(m.1 - o.1 - p.y);
                if d <= LINK {
                    let known = p.runes.as_ref().is_some_and(|e| grows(e, &r.runes));
                    pairs.push((d + if p.icon { 0.0 } else { 2.0 } - if known { 4.0 } else { 0.0 }, x, y));
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut link: Vec<Option<usize>> = vec![None; v.bars.len()];
        let mut taken = vec![false; self.places.len()];
        for (_, x, y) in pairs {
            if link[x].is_none() && !taken[y] {
                link[x] = Some(y);
                taken[y] = true;
            }
        }
        for (x, r) in v.bars.iter().enumerate() {
            if r.cut {
                continue;
            }
            let k = link[x].unwrap_or_else(|| {
                self.places.push(Place { x: spots[x].0 - o.0, y: spots[x].1 - o.1, icon: false, best: 0.0, times: 0, runes: None, no: 0, replaced: false });
                self.places.len() - 1
            });
            link[x] = Some(k);
            let p = &mut self.places[k];
            let mut n = r.runes.clone();
            if let Some(e) = &p.runes {
                if n.slots.contains(&Slot::Unknown) && same(&e.slots, &n.slots) {
                    n.slots = e.slots.clone();
                }
                if grows(e, &r.runes) {
                    if n.rerolled.is_none() {
                        n.rerolled = e.rerolled;
                    }
                } else {
                    p.replaced = true;
                }
            }
            p.runes = Some(n);
            if p.no == 0 {
                self.next += 1;
                p.no = self.next;
            }
        }
        Linked::Yes { bars: link, shift: o }
    }
}
