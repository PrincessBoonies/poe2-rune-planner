//! Which Remnant is this? Keeps one entry per Remnant over several key presses.
//!
//! First by place: the Remnant icons and the outline on the map overlay are the same in every picture, only shifted
//! by how far the player walked. If the map does not help, the rules of the game do: a bar with empty slots was never
//! rerolled, so it is a Remnant that was read before with the same runes, or a new one. It does not matter whether any
//! other Remnant is on the screen. Only a rerolled bar that nobody knows can be either: then the player decides.
use crate::outline::{Chart, Fit, Outline};
use crate::reader::{Slot, SP};
use std::collections::HashMap;

/// A bar must stand this close to its icon (map pixels at 1440p).
const LINK: f64 = 16.0;
/// An icon may be this far off.
const TOL: f64 = 3.6;
/// Evidence needed for the best answer, and its lead over the second best.
const NEED: f64 = 2.0;
const GAP: f64 = 1.0;
/// Evidence of a certain match of the outline: it outweighs another Remnant with the same runes.
const OUTLINE: f64 = 4.0;
/// With this many cells of the outline the map is open for sure, and the same place would be recognised.
const PLENTY: usize = 600;
/// An icon that looks at least this much like one is one. Less: something may cover a part of it.
pub const CLEAR_ICON: f64 = 0.45;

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

pub fn on_screen(mx: f64, my: f64) -> (f64, f64) {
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
    /// Never rerolled, for sure.
    pub fn first(&self) -> bool {
        self.open() || self.rerolled == Some(false)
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
    /// on the map overlay, relative to where the player stood at the first reading of this part
    pub x: f64,
    pub y: f64,
    /// Places in the same part of the map: the way between them is known.
    pub part: usize,
    /// the place comes from the icon itself, not only from the bar
    pub icon: bool,
    /// best likeness of the icon and in how many pictures it was found
    pub best: f64,
    pub times: u32,
    pub runes: Option<Runes>,
    /// the last reading that showed the bar
    pub read: u32,
    /// number in the list, in the order of reading (0 = not read yet)
    pub no: u32,
    /// the runes changed since the first reading (reroll)
    pub replaced: bool,
}

impl Place {
    /// The same Remnant as another entry: this one does not count any more. It stays, so that the others keep their index.
    fn drop(&mut self) {
        (self.runes, self.icon, self.part, self.no) = (None, false, usize::MAX, 0);
    }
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

/// How much it says that entry `e` and bar `r` go together. Two Remnants of a dig can have the same single rune in the
/// same slot, but hardly the same five runes.
fn alike(e: &Runes, r: &Runes) -> f64 {
    match (grows(e, r), same(&e.slots, &r.slots)) {
        (false, _) => 0.0,
        (true, true) if r.lit() > 1 => 1.6,
        (true, true) => 1.2,
        (true, false) => 0.9,
    }
}

/// A partly visible bar against a complete one.
fn agrees(part: &Runes, full: &Runes) -> bool {
    let (a, b) = (&part.slots, &full.slots);
    let fits = |x: &Slot, y: &Slot| *x == Slot::Unknown || x == y;
    b.len() >= a.len() && (a.iter().zip(b).all(|(x, y)| fits(x, y)) || a.iter().rev().zip(b.iter().rev()).all(|(x, y)| fits(x, y)))
}

/// A rectangle on the screen: x from the middle, y from the top (1440p)
pub type Area = (f64, f64, f64, f64);

/// The part of the screen that a bar covers.
pub fn bar_area(x: f64, y: f64, slots: usize) -> Area {
    let side = (slots as f64 / 2.0 + 1.0) * SP * 4.0 / 3.0;
    (x - side, y - 46.0, x + side, y + 46.0)
}

/// Everything one picture says about Remnants.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub bars: Vec<Seen>,
    /// map icons: x from the middle of the screen, y from the top (1440p), likeness
    pub icons: Vec<(f64, f64, f64)>,
    /// the outline of the map
    pub outline: Outline,
    /// half of the screen width at 1440p
    pub half_w: f64,
    /// parts of the screen covered by windows of the game
    pub covered: Vec<Area>,
}

impl View {
    /// The map overlay is open.
    pub fn map(&self) -> bool {
        !self.icons.is_empty() || self.outline.len() >= 400
    }

    /// A bar standing here could not have been missed.
    fn bar_clear(&self, x: f64, y: f64) -> bool {
        let w = self.half_w;
        x.abs() < w - 260.0
            && 130.0 < y
            && y < 1110.0
            && !(x > w - 480.0 && y < 720.0)
            && !(x < 800.0 - w && y < 260.0)
            && !self.covered.iter().any(|a| a.0 - 260.0 < x && x < a.2 + 260.0 && a.1 - 40.0 < y && y < a.3 + 40.0)
    }

    /// An icon standing here could not have been missed.
    fn icon_clear(&self, x: f64, y: f64) -> bool {
        let w = self.half_w;
        let bars = self.bars.iter().map(|b| bar_area(b.x, b.y, b.runes.slots.len()));
        x.abs() < w - 40.0
            && 40.0 < y
            && y < 1120.0
            && !(x > w - 440.0 && y < 720.0)
            && !(x < 900.0 - w && y < 130.0)
            && !self.covered.iter().copied().chain(bars).any(|a| a.0 - 16.0 < x && x < a.2 + 16.0 && a.1 - 16.0 < y && y < a.3 + 16.0)
    }
}

#[derive(Clone, Debug)]
pub enum Linked {
    /// for every bar the index of its Remnant (None = only partly visible and unknown), and how the map moved
    Yes { bars: Vec<Option<usize>>, shift: Option<(f64, f64)> },
    /// A rerolled bar that can be a known Remnant or a new one. Nothing was changed. The same bar again: it is new.
    Which,
}

#[derive(Clone, Debug, Default)]
pub struct Tracker {
    pub places: Vec<Place>,
    /// the outline of every part of the map
    charts: Vec<Chart>,
    /// the part where the player is
    now: usize,
    /// the last reading: how the map had moved, and which bar stood where on the screen
    shift: (f64, f64),
    stood: Vec<(usize, f64, f64)>,
    /// bars that the player was asked about
    asked: Vec<Runes>,
    /// evidence of the last reading: best, second best (for the log file)
    pub evidence: (f64, f64),
    /// number of readings
    count: u32,
    next: u32,
}

/// One picture, prepared for the comparison with one part of the map.
struct Facts<'a> {
    v: &'a View,
    /// icons relative to the player's mark
    icons: Vec<(f64, f64, f64)>,
    /// bars as places on the map
    spots: Vec<(f64, f64)>,
    /// where the outline fits into every part of the map
    fit: Vec<Fit>,
}

type Shift = (f64, f64);

/// One answer: how well it fits, how far the map moved, and whether that is exact (by an icon or the outline)
/// or only rough (by a bar, which does not stand exactly on its icon).
#[derive(Clone, Copy, Debug)]
struct Answer {
    s: f64,
    c: Shift,
    exact: bool,
}

impl Tracker {
    pub fn read_count(&self) -> usize {
        self.places.iter().filter(|p| p.runes.is_some()).count()
    }

    /// Remnants known from the map. A single weak find does not count.
    pub fn known_count(&self) -> usize {
        let sure = |p: &Place| p.icon && p.part == self.now && (p.times >= 2 || p.best >= CLEAR_ICON);
        self.places.iter().filter(|p| p.runes.is_some() || sure(p)).count()
    }

    /// The way from the player to this Remnant is known.
    pub fn near(&self, p: &Place) -> bool {
        p.part == self.now
    }

    /// The map was open at some reading: an open map can tell where the player is.
    pub fn mapped(&self) -> bool {
        self.charts.iter().any(|c| !c.is_empty()) || self.places.iter().any(|p| p.icon && p.runes.is_some())
    }

    /// The last reading could not be connected with the others: more than one part.
    pub fn parts(&self) -> usize {
        (0..self.charts.len()).filter(|&k| self.places.iter().any(|p| p.part == k && p.runes.is_some())).count()
    }

    /// How well a picture fits if the map moved by `c` since the first reading of this part.
    fn score(&self, part: usize, mut c: Shift, f: &Facts, outline: (f64, Shift)) -> Answer {
        let here = || self.places.iter().enumerate().filter(move |(_, p)| p.part == part);
        let mut hit: Vec<(usize, usize)> = Vec::new();
        for _ in 0..2 {
            hit.clear();
            for (b, p) in here().filter(|(_, p)| p.icon) {
                let off = |i: &(f64, f64, f64)| ((i.0 - p.x - c.0).abs(), (i.1 - p.y - c.1).abs());
                let near = f.icons.iter().enumerate().filter(|(_, i)| off(i).0 <= TOL && off(i).1 <= TOL);
                hit.extend(near.map(|(a, _)| (a, b)));
            }
            let (mut w, mut x, mut y) = (0.0, 0.0, 0.0);
            for &(a, b) in &hit {
                let k = f.icons[a].2;
                w += k;
                x += k * (f.icons[a].0 - self.places[b].x);
                y += k * (f.icons[a].1 - self.places[b].y);
            }
            if w > 0.0 {
                c = (x / w, y / w);
            }
        }
        let icons: f64 = hit.iter().map(|&(a, _)| ((f.icons[a].2 - 0.1) * 2.5).clamp(0.2, 1.0)).sum();
        // icons that should be there but are not
        let lost = here().filter(|(k, p)| {
            p.icon && (p.times >= 2 || p.best >= CLEAR_ICON) && !hit.iter().any(|h| h.1 == *k) && f.v.icon_clear(p.x + c.0, p.y + c.1 + PLAYER_Y)
        });
        let line = if (outline.1 .0 - c.0).abs() <= 7.0 && (outline.1 .1 - c.1).abs() <= 7.0 { outline.0 } else { 0.0 };
        let mut s = icons + OUTLINE * line - (lost.count() as f64 * 0.3).min(1.0);
        if self.elsewhere(part, -c.0, -c.1, f) {
            s -= 3.0;
        }
        // the bars: which entry stands nearest to each of them?
        let near = |c: Shift| {
            let mut used = vec![false; self.places.len()];
            let pair = |m: &(f64, f64)| {
                let (x, y) = (m.0 - c.0, m.1 - c.1);
                let near = here().filter(|(k, _)| !used[*k]).map(|(k, p)| ((x - p.x).hypot(y - p.y), k)).min_by(|a, b| a.0.total_cmp(&b.0));
                let near = near.filter(|n| n.0 <= 14.0);
                near.iter().for_each(|n| used[n.1] = true);
                near
            };
            (f.spots.iter().map(pair).collect::<Vec<_>>(), used)
        };
        let (mut pairs, mut used) = near(c);
        if hit.is_empty() {
            // only bars: their average is better than one of them
            let same: Vec<Shift> = (f.v.bars.iter().zip(&f.spots).zip(&pairs))
                .filter_map(|((r, m), n)| n.filter(|n| !r.cut && self.places[n.1].runes.as_ref().is_some_and(|e| grows(e, &r.runes))).map(|n| (m.0 - self.places[n.1].x, m.1 - self.places[n.1].y)))
                .collect();
            if same.len() > 1 {
                let n = same.len() as f64;
                c = (same.iter().map(|s| s.0).sum::<f64>() / n, same.iter().map(|s| s.1).sum::<f64>() / n);
                (pairs, used) = near(c);
            }
        }
        for (r, n) in f.v.bars.iter().zip(&pairs) {
            let close = n.map_or(0.0, |n| 1.0 - n.0 / 28.0);
            let e = n.and_then(|n| self.places[n.1].runes.as_ref());
            let fits = e.map_or(0.0, |e| alike(e, &r.runes));
            s += match e {
                e if r.cut => 0.3 * close * e.is_some_and(|e| agrees(&r.runes, e)) as u8 as f64,
                _ if fits > 0.0 => fits * close,
                // rerolled since: other runes are expected
                Some(e) if r.runes.rerolled == Some(true) && e.rerolled != Some(true) => 0.3 * close,
                Some(_) => -1.2,
                // a new bar, but another entry near here has the same runes
                None => 0.4 * close - 0.7 * here().filter_map(|(_, p)| p.runes.as_ref()).map(|e| alike(e, &r.runes)).fold(0.0, f64::max),
            };
        }
        // the player did not walk: bars stand exactly where they stood
        if part == self.now && (c.0 - self.shift.0).abs() <= 2.0 && (c.1 - self.shift.1).abs() <= 2.0 && f.v.bars.iter().any(|r| self.stood(r).is_some()) {
            s += 1.0;
        }
        for (k, p) in here().filter(|(_, p)| p.runes.is_some()) {
            let (x, y) = on_screen(p.x + c.0, p.y + c.1);
            if !used[k] && f.v.bar_clear(x, y) {
                s -= 0.9;
            }
        }
        Answer { s, c, exact: icons >= 0.5 || line >= 0.5 }
    }

    /// The entry whose bar stood at exactly this place of the screen at the last reading.
    fn stood(&self, r: &Seen) -> Option<usize> {
        self.stood.iter().find(|s| !r.cut && (s.1 - r.x).abs() < 16.0 && (s.2 - r.y).abs() < 16.0 && self.places[s.0].part == self.now).map(|s| s.0)
    }

    /// How far the map moved if bar `m` belongs to this entry: exact by the icon beside the bar, or rough by the bar alone.
    fn by_bar<'a>(p: &'a Place, m: (f64, f64), f: &'a Facts) -> impl Iterator<Item = Shift> + 'a {
        let beside = f.icons.iter().filter(move |i| p.icon && (i.0 - m.0).hypot(i.1 - m.1) <= LINK);
        beside.map(|i| (i.0 - p.x, i.1 - p.y)).chain([(m.0 - p.x, m.1 - p.y)])
    }

    /// By place: how far did the map move since the first reading of this part? Also the second best evidence.
    fn align(&self, part: usize, f: &Facts) -> Option<(Answer, f64)> {
        let here = || self.places.iter().filter(move |p| p.part == part);
        here().next()?;
        let mut votes: HashMap<(i32, i32), f64> = HashMap::new();
        for i in &f.icons {
            for p in here().filter(|p| p.icon) {
                let (a, b) = (((i.0 - p.x) / 3.0).round() as i32, ((i.1 - p.y) / 3.0).round() as i32);
                for (u, z) in (0..9).map(|k| (k % 3 - 1, k / 3 - 1)) {
                    *votes.entry((a + u, b + z)).or_default() += if u == 0 && z == 0 { i.2 } else { i.2 / 2.0 };
                }
            }
        }
        let mut votes: Vec<((i32, i32), f64)> = votes.into_iter().collect();
        votes.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut cand: Vec<Shift> = votes.iter().take(14).map(|(k, _)| (k.0 as f64 * 3.0, k.1 as f64 * 3.0)).collect();
        for (r, m) in f.v.bars.iter().zip(&f.spots).filter(|(r, _)| !r.cut) {
            let known = here().filter(|p| p.runes.as_ref().is_some_and(|e| grows(e, &r.runes)));
            known.for_each(|p| cand.extend(Self::by_bar(p, *m, f)));
        }
        if part == self.now {
            cand.push(self.shift);
        }
        let o = f.fit[part];
        let outline = (o.sure(), o.shift);
        if outline.0 > 0.0 {
            cand.push(o.shift);
        }
        let mut l: Vec<Answer> = cand.into_iter().map(|c| self.score(part, c, f, outline)).collect();
        l.sort_by(|a, b| b.s.total_cmp(&a.s));
        let b = *l.first()?;
        // answers beside an exact one that only come from the bars mean the same
        let other = |z: &&Answer| (z.c.0 - b.c.0).hypot(z.c.1 - b.c.1) > if z.exact && b.exact { 7.0 } else { LINK };
        let second = l.iter().find(other).map_or(0.0, |z| z.s);
        Some((b, second.max(0.0)))
    }

    /// The map is open and shows another place than this one.
    fn elsewhere(&self, part: usize, x: f64, y: f64, f: &Facts) -> bool {
        f.v.outline.len() >= PLENTY && f.fit[part].sure() == 0.0 && self.charts[part].around(x, y) >= PLENTY
    }

    /// The runes of an entry that can be in this picture: the outline does not say that the player is somewhere else.
    fn here<'a>(&self, p: &'a Place, f: &Facts) -> Option<&'a Runes> {
        p.runes.as_ref().filter(|_| !self.elsewhere(p.part, p.x, p.y, f))
    }

    /// By the rules of the game: the part and the shift, if a bar is known. Else Err(true) = all bars are new for sure.
    fn by_runes(&self, f: &Facts) -> Result<(usize, Answer), bool> {
        let whole = || f.v.bars.iter().zip(&f.spots).filter(|(r, _)| !r.cut);
        let all: Vec<(&Place, &Runes)> = self.places.iter().filter_map(|p| self.here(p, f).map(|e| (p, e))).collect();
        let can = |e: &Runes| e.rerolled != Some(true);
        let mut best: Option<(usize, Answer)> = None;
        for (r, m) in whole() {
            for (p, _) in all.iter().filter(|(_, e)| grows(e, &r.runes)) {
                for c in Self::by_bar(p, *m, f) {
                    let mut a = self.score(p.part, c, f, (0.0, (0.0, 0.0)));
                    // the part where the player was is more likely
                    a.s += if p.part == self.now { 0.1 } else { 0.0 };
                    if best.is_none_or(|b| a.s > b.1.s) {
                        best = Some((p.part, a));
                    }
                }
            }
        }
        if let Some(b) = best {
            return Ok(b);
        }
        // rerolled while the player stood still
        if whole().any(|(r, _)| !r.runes.first() && self.stood(r).and_then(|k| self.here(&self.places[k], f)).is_some_and(can)) {
            return Ok((self.now, Answer { s: 0.0, c: self.shift, exact: false }));
        }
        Err(whole().all(|(r, _)| r.runes.first()) || !all.iter().any(|(_, e)| can(e)))
    }

    /// Two parts of the map are in one picture, moved by `sa` and `sb`: now the way between them is known.
    fn join(&mut self, a: usize, sa: Shift, b: usize, sb: Shift) {
        let d = (sb.0 - sa.0, sb.1 - sa.1);
        let other = std::mem::take(&mut self.charts[b]);
        self.charts[a].absorb(&other, d);
        let old: Vec<usize> = (0..self.places.len()).filter(|&k| self.places[k].part == a).collect();
        for k in 0..self.places.len() {
            if self.places[k].part != b {
                continue;
            }
            let p = &mut self.places[k];
            (p.x, p.y, p.part) = (p.x + d.0, p.y + d.1, a);
            let p = self.places[k].clone();
            let far = |q: &Place| (p.x - q.x).hypot(p.y - q.y) / if p.icon && q.icon { 7.0 } else { 14.0 };
            let twin = old.iter().copied().filter(|&j| self.places[j].part == a && far(&self.places[j]) <= 1.0).min_by(|&i, &j| far(&self.places[i]).total_cmp(&far(&self.places[j])));
            let Some(j) = twin else { continue };
            // keep the one that was read last, with the icon's place
            let (keep, gone) = if p.read > self.places[j].read { (k, j) } else { (j, k) };
            let g = self.places[gone].clone();
            let q = &mut self.places[keep];
            if g.icon && (!q.icon || g.best > q.best) {
                (q.x, q.y) = (g.x, g.y);
            }
            q.icon |= g.icon;
            (q.best, q.times) = (q.best.max(g.best), q.times + g.times);
            if g.runes.is_some() {
                (q.no, q.replaced) = (q.no.min(g.no), true);
            }
            self.places[gone].drop();
        }
    }

    /// Take over one picture.
    pub fn press(&mut self, v: &View) -> Linked {
        let f = Facts {
            v,
            icons: v.icons.iter().map(|i| (i.0, i.1 - PLAYER_Y, i.2)).collect(),
            spots: v.bars.iter().map(|b| on_map(b.x, b.y)).collect(),
            fit: self.charts.iter().map(|c| c.locate(&v.outline)).collect(),
        };
        let unclear: Vec<Runes> = v.bars.iter().filter(|b| !b.cut && !b.runes.first()).map(|b| b.runes.clone()).collect();
        // the player was asked about these bars and pressed the key again
        let asked = std::mem::take(&mut self.asked);
        let answer = unclear.iter().all(|u| asked.iter().any(|a| same(&a.slots, &u.slots)));
        self.evidence = (0.0, 0.0);
        if self.read_count() == 0 {
            // nothing read so far: start afresh
            self.places.clear();
            self.charts = vec![Chart::default()];
            return self.take(0, (0.0, 0.0), true, &f);
        }
        let mut fits: Vec<(usize, Answer, f64)> = (0..self.charts.len()).filter_map(|k| self.align(k, &f).map(|a| (k, a.0, a.1))).collect();
        fits.sort_by(|a, b| b.1.s.total_cmp(&a.1.s));
        if let Some(b) = fits.first() {
            self.evidence = (b.1.s, b.2);
        }
        fits.retain(|f| f.1.s >= NEED && f.1.s - f.2 >= GAP);
        if let Some(&(part, a, _)) = fits.first() {
            for o in fits[1..].iter().filter(|o| a.exact && o.1.exact) {
                self.join(part, a.c, o.0, o.1.c);
            }
            return self.take_or_ask(part, a, &f, unclear, answer);
        }
        if v.bars.iter().all(|b| b.cut) {
            return Linked::Yes { bars: vec![None; v.bars.len()], shift: None };
        }
        match self.by_runes(&f) {
            Ok((part, a)) => self.take_or_ask(part, a, &f, unclear, answer),
            Err(new) => {
                if !new && !answer {
                    self.asked = unclear;
                    return Linked::Which;
                }
                self.charts.push(Chart::default());
                self.take(self.charts.len() - 1, (0.0, 0.0), true, &f)
            }
        }
    }

    /// A rerolled bar where nothing was read yet can be a Remnant of another part of the map.
    fn take_or_ask(&mut self, part: usize, a: Answer, f: &Facts, unclear: Vec<Runes>, answer: bool) -> Linked {
        let known = |r: &Seen, m: &(f64, f64)| {
            self.places.iter().filter_map(|p| self.here(p, f).map(|e| (p, e))).any(|(p, e)| grows(e, &r.runes) || p.part == part && (m.0 - a.c.0 - p.x).hypot(m.1 - a.c.1 - p.y) <= LINK)
        };
        let lost = self.places.iter().any(|p| p.part != part && self.here(p, f).is_some_and(|e| e.rerolled != Some(true)));
        if lost && !answer && f.v.bars.iter().zip(&f.spots).any(|(r, m)| !r.cut && !r.runes.first() && !known(r, m)) {
            self.asked = unclear;
            return Linked::Which;
        }
        self.take(part, a.c, a.exact, f)
    }

    /// The picture belongs to this part of the map, which moved by `o` since its first reading.
    fn take(&mut self, part: usize, o: Shift, exact: bool, f: &Facts) -> Linked {
        // a bar that was read in another part, where nothing was read before: the two parts belong together
        for (r, m) in f.v.bars.iter().zip(&f.spots).filter(|(r, _)| !r.cut) {
            let taken = self.places.iter().any(|p| p.part == part && p.runes.is_some() && (m.0 - o.0 - p.x).hypot(m.1 - o.1 - p.y) <= LINK);
            let known = |p: &&Place| p.part != part && self.here(p, f).is_some_and(|e| grows(e, &r.runes));
            let other = self.places.iter().find(known).map(|p| (p.part, (m.0 - p.x, m.1 - p.y)));
            if let (false, Some((other, shift))) = (taken, other) {
                self.join(part, o, other, shift);
            }
        }
        // icons that were stored at a slightly wrong place would count twice later
        let exact = exact || !self.places.iter().any(|p| p.part == part && p.icon);
        for i in f.icons.iter().filter(|_| exact) {
            let w = (i.0 - o.0, i.1 - o.1);
            let near = self.places.iter_mut().filter(|p| p.part == part).map(|p| ((p.x - w.0).hypot(p.y - w.1), p)).min_by(|a, b| a.0.total_cmp(&b.0));
            match near {
                Some((d, p)) if p.icon && d <= TOL => {
                    p.times += 1;
                    p.best = p.best.max(i.2);
                }
                Some((d, p)) if !p.icon && d <= 14.0 => {
                    (p.x, p.y, p.icon, p.times, p.best) = (w.0, w.1, true, 1, i.2);
                }
                n => {
                    if n.is_none_or(|n| n.0 > 6.0) {
                        self.places.push(Place { x: w.0, y: w.1, part, icon: true, best: i.2, times: 1, runes: None, read: 0, no: 0, replaced: false });
                    }
                }
            }
        }
        if exact {
            self.charts[part].add(&f.v.outline, o);
        }
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for (x, (r, m)) in f.v.bars.iter().zip(&f.spots).enumerate() {
            for (y, p) in self.places.iter().enumerate().filter(|(_, p)| p.part == part) {
                let d = (m.0 - o.0 - p.x).hypot(m.1 - o.1 - p.y);
                if d <= LINK {
                    let known = p.runes.as_ref().is_some_and(|e| grows(e, &r.runes));
                    pairs.push((d + if p.icon { 0.0 } else { 2.0 } - if known { 4.0 } else { 0.0 }, x, y));
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut link: Vec<Option<usize>> = vec![None; f.v.bars.len()];
        let mut taken = vec![false; self.places.len()];
        for (_, x, y) in pairs {
            if link[x].is_none() && !taken[y] {
                link[x] = Some(y);
                taken[y] = true;
            }
        }
        self.count += 1;
        for (x, r) in f.v.bars.iter().enumerate() {
            if r.cut {
                continue;
            }
            let k = link[x].unwrap_or_else(|| {
                let (x, y) = (f.spots[x].0 - o.0, f.spots[x].1 - o.1);
                self.places.push(Place { x, y, part, icon: false, best: 0.0, times: 0, runes: None, read: 0, no: 0, replaced: false });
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
            p.read = self.count;
            if p.no == 0 {
                self.next += 1;
                p.no = self.next;
            }
        }
        (self.now, self.shift) = (part, o);
        self.stood = link.iter().zip(&f.v.bars).filter_map(|(l, b)| l.map(|l| (l, b.x, b.y))).collect();
        Linked::Yes { bars: link, shift: Some(o) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar as text: numbers are runes, "-" = empty. `sign`: o = was never rerolled, r = rerolled, ? = the sign is not visible
    fn bar(text: &str, sign: char) -> Runes {
        let slots = text.split('/').map(|s| s.parse().map_or(Slot::Empty, Slot::Rune)).collect();
        Runes { slots, crowns: 1, rerolled: match sign { 'o' => Some(false), 'r' => Some(true), _ => None } }
    }

    /// What the player sees from place `me`. Bars and icons stand at places on the map; the map may be closed.
    fn view(me: (f64, f64), bars: &[((f64, f64), Runes)], icons: &[(f64, f64)], line: &[(f64, f64)]) -> View {
        let bars = bars.iter().map(|(p, r)| {
            let (x, y) = on_screen(p.0 - me.0, p.1 - me.1);
            Seen { x, y, runes: r.clone(), cut: false }
        });
        let cell = |p: &(f64, f64)| (((p.0 - me.0) / 2.0).round() as i16, ((p.1 - me.1) / 2.0).round() as i16);
        View { bars: bars.collect(), icons: icons.iter().map(|p| (p.0 - me.0, p.1 - me.1 + PLAYER_Y, 0.8)).collect(), outline: line.iter().map(cell).collect(), half_w: 1280.0, covered: vec![] }
    }

    /// The numbers of the Remnants in the picture, or None if the player was asked.
    fn press(t: &mut Tracker, v: &View) -> Option<Vec<u32>> {
        match t.press(v) {
            Linked::Yes { bars, .. } => Some(bars.iter().map(|b| t.places[b.unwrap()].no).collect()),
            Linked::Which => None,
        }
    }

    /// A crooked line around the whole dig.
    fn coast() -> Vec<(f64, f64)> {
        let at = |k: i32| {
            let a = k as f64 / 1500.0 * std::f64::consts::TAU;
            let r = 1.0 + 0.15 * (3.0 * a + 1.0).sin() + 0.1 * (7.0 * a).sin() + 0.05 * (16.0 * a + 2.0).sin();
            (420.0 * r * a.cos(), 260.0 * r * a.sin())
        };
        (0..1500).map(at).collect()
    }

    #[test]
    fn a_remnant_alone_on_the_screen_is_added() {
        // the map is closed and no two pictures show the same Remnant
        let mut t = Tracker::default();
        let all = [((0.0, 0.0), bar("-/1/-", 'o')), ((400.0, 30.0), bar("-/-/2/-", 'o')), ((-300.0, 80.0), bar("3/4/5", 'o'))];
        for (k, b) in all.iter().enumerate() {
            assert_eq!(press(&mut t, &view((b.0 .0 + 20.0, b.0 .1 + 10.0), &[b.clone()], &[], &[])), Some(vec![k as u32 + 1]));
        }
        // back at the first one, which got a recipe in the meantime
        let picked = (all[0].0, bar("7/1/8", 'o'));
        assert_eq!(press(&mut t, &view((-30.0, 20.0), &[picked], &[], &[])), Some(vec![1]));
        assert_eq!(t.read_count(), 3);
    }

    #[test]
    fn the_two_pictures_of_the_report() {
        // From a real game: one icon of the three is half covered, the second Remnant is at the upper edge of the
        // screen and the first one behind the flasks. Before, both readings were refused.
        let a = Runes { slots: bar("-/-/-/-/-/1", 'o').slots, crowns: 0b10000, rerolled: Some(false) };
        let b = Runes { slots: bar("2/3/4/5/6", '?').slots, crowns: 0b100, rerolled: None };
        let first = View { bars: vec![Seen { x: 556.0, y: 582.7, runes: a, cut: false }], icons: vec![(41.0, 712.0, 0.63), (75.0, 603.0, 0.60), (133.0, 711.0, 0.35)], half_w: 1280.0, ..Default::default() };
        let part = Runes { slots: bar("7/8/1", 'r').slots, crowns: 0b10, rerolled: Some(true) };
        let bars = vec![Seen { x: -334.4, y: 1317.3, runes: part, cut: true }, Seen { x: 32.5, y: 33.3, runes: b, cut: false }];
        let second = View { bars, icons: vec![(-33.0, 764.0, 0.62), (1.0, 655.0, 0.61), (59.0, 763.0, 0.34)], half_w: 1280.0, ..Default::default() };
        let mut t = Tracker::default();
        assert_eq!(press(&mut t, &first), Some(vec![1]));
        assert_eq!(press(&mut t, &second), Some(vec![1, 2]));
        assert_eq!((t.read_count(), t.known_count()), (2, 3));
    }

    #[test]
    fn rerolled_while_standing_still() {
        let mut t = Tracker::default();
        let p = (50.0, -40.0);
        assert_eq!(press(&mut t, &view((0.0, 0.0), &[(p, bar("1/2/3", 'o'))], &[], &[])), Some(vec![1]));
        assert_eq!(press(&mut t, &view((0.0, 0.0), &[(p, bar("4/5/6/7", 'r'))], &[], &[])), Some(vec![1]));
        assert!(t.read_count() == 1 && t.places[0].replaced);
    }

    #[test]
    fn asks_only_about_an_unknown_rerolled_one() {
        let mut t = Tracker::default();
        assert_eq!(press(&mut t, &view((0.0, 0.0), &[((50.0, 0.0), bar("1/2/3", 'o'))], &[], &[])), Some(vec![1]));
        // known or new? The map is closed: nobody can tell
        let other = view((600.0, 0.0), &[((660.0, 30.0), bar("4/5/6", 'r'))], &[], &[]);
        assert_eq!(press(&mut t, &other), None);
        // the same key again: it is new. That one rune is covered now does not matter
        let mut again = other.clone();
        again.bars[0].runes.slots[1] = Slot::Unknown;
        assert_eq!(press(&mut t.clone(), &again), Some(vec![2]));
        assert_eq!(press(&mut t, &other), Some(vec![2]));
        // from now on it is known
        assert_eq!(press(&mut t, &view((640.0, 20.0), &[((660.0, 30.0), bar("4/5/6", 'r'))], &[], &[])), Some(vec![2]));
        // a Remnant can be rerolled only once: if the known ones all were, another one must be new
        assert_eq!(press(&mut t, &view((40.0, 0.0), &[((50.0, 0.0), bar("1/2/3", 'r'))], &[], &[])), Some(vec![1]));
        assert_eq!(press(&mut t, &view((-500.0, 0.0), &[((-520.0, 30.0), bar("7/8", 'r'))], &[], &[])), Some(vec![3]));
    }

    #[test]
    fn the_outline_tells_where_the_player_is() {
        let (mut t, line) = (Tracker::default(), coast());
        let (a, b) = ((60.0, 20.0), (-150.0, 40.0));
        assert_eq!(press(&mut t, &view((0.0, 0.0), &[(a, bar("1/2/3", 'o'))], &[], &line)), Some(vec![1]));
        // rerolled, and seen from somewhere else, without any icon
        assert_eq!(press(&mut t, &view((90.0, -14.0), &[(a, bar("4/5/6/7", 'r'))], &[], &line)), Some(vec![1]));
        // the same runes at another place: another Remnant
        assert_eq!(press(&mut t, &view((-170.0, 10.0), &[(b, bar("4/5/6/7", 'r'))], &[], &line)), Some(vec![2]));
        assert_eq!(press(&mut t, &view((-40.0, 30.0), &[(a, bar("4/5/6/7", 'r')), (b, bar("4/5/6/7", 'r'))], &[], &line)), Some(vec![1, 2]));
    }

    #[test]
    fn another_map_is_not_mixed_up() {
        let (mut t, line) = (Tracker::default(), coast());
        let a = (60.0, 20.0);
        let other: Vec<(f64, f64)> = line.iter().map(|p| (p.1 * 1.3 + 40.0, p.0 * 0.7)).collect();
        assert_eq!(press(&mut t, &view((0.0, 0.0), &[(a, bar("-/2/-", 'o'))], &[], &line)), Some(vec![1]));
        // the same bar at the same place of the screen, but the map around it is another one
        assert_eq!(press(&mut t, &view((0.0, 0.0), &[(a, bar("-/2/-", 'o'))], &[], &other)), Some(vec![2]));
        // and a rerolled one there cannot be the old one
        assert_eq!(press(&mut t, &view((-90.0, 20.0), &[((-130.0, 50.0), bar("7/8", 'r'))], &[], &other)), Some(vec![3]));
        // back in the first map
        assert_eq!(press(&mut t, &view((20.0, 5.0), &[(a, bar("1/2", 'o'))], &[], &line)), Some(vec![1]));
    }

    #[test]
    fn icons_tell_where_the_player_is() {
        let icons = [(60.0, 20.0), (-150.0, 40.0), (-20.0, -130.0), (210.0, 110.0)];
        let mut t = Tracker::default();
        assert_eq!(press(&mut t, &view((0.0, 0.0), &[(icons[0], bar("1/2/3", 'o'))], &icons, &[])), Some(vec![1]));
        assert_eq!(press(&mut t, &view((80.0, -20.0), &[(icons[0], bar("4/5", 'r'))], &icons, &[])), Some(vec![1]));
        assert_eq!(press(&mut t, &view((-170.0, 10.0), &[(icons[1], bar("4/5", 'r'))], &icons, &[])), Some(vec![2]));
        assert_eq!((t.read_count(), t.known_count()), (2, 4));
    }

    #[test]
    fn parts_of_the_map_are_joined() {
        let (mut t, line) = (Tracker::default(), coast());
        let (a, b) = ((60.0, 20.0), (-250.0, 40.0));
        // the first one is read with the map closed, the second one with the map open
        assert_eq!(press(&mut t, &view((0.0, 0.0), &[(a, bar("1/2/3", 'o'))], &[], &[])), Some(vec![1]));
        assert_eq!(press(&mut t, &view((-230.0, 10.0), &[(b, bar("-/9", 'o'))], &[], &line)), Some(vec![2]));
        assert_eq!(t.parts(), 2);
        // the first one again, now with the map: the way between them is known
        assert_eq!(press(&mut t, &view((40.0, 0.0), &[(a, bar("1/2/3", 'o'))], &[], &line)), Some(vec![1]));
        assert_eq!(t.parts(), 1);
        // so a rerolled one is recognised from anywhere
        assert_eq!(press(&mut t, &view((-270.0, 20.0), &[(b, bar("4/5", 'r'))], &[], &line)), Some(vec![2]));
        assert_eq!(press(&mut t, &view((30.0, 50.0), &[(a, bar("6/7/8", 'r'))], &[], &line)), Some(vec![1]));
        assert_eq!(t.read_count(), 2);
    }
}
