//! The thin outline of the area on the map overlay. It only slides along while the player walks, so it tells how far
//! the player went between two key presses, even if no Remnant is in both pictures.
//! One cell is 2 x 2 pixels of a 1440 pixel high screen.
use crate::img::{par, par_rows, Img};
use crate::track::{Area, PLAYER_Y};

const CELL: f64 = 2.0;
/// a whole dig: cells to each side of the place where the player stood at the first reading
const MID: (i32, i32) = (1152, 896);
const WORDS: usize = MID.0 as usize * 2 / 64;
const ROWS: usize = MID.1 as usize * 2;
/// cells of the first, rough search are this much larger
const ROUGH: i32 = 4;
/// more cells than this: forget those that were seen only once
const FULL: usize = 9000;

/// The outline in one picture: cells relative to the player's mark.
pub type Outline = Vec<(i16, i16)>;

/// The outline in a picture with a height of 1440 pixels. `covered`: windows and rune bars, x from the middle of the screen.
pub fn find(m: &Img, covered: &[Area]) -> Outline {
    let (w, h) = (m.w / 2, m.h / 2);
    let sum = |p: &[u8], x: usize, y: usize| {
        let a = 2 * y * m.w + 2 * x;
        p[a] as i32 + p[a + 1] as i32 + p[a + m.w] as i32 + p[a + m.w + 1] as i32
    };
    // how purple a cell is: red and blue above green
    let mut purple = vec![0i16; w * h];
    par_rows(&mut purple, w, |y0, band| {
        for (y, o) in band.chunks_mut(w).enumerate() {
            let (a, b) = (2 * (y0 + y) * m.w, (2 * (y0 + y) + 1) * m.w);
            let (ra, rb, ga, gb, ba, bb) = (&m.r[a..a + 2 * w], &m.r[b..b + 2 * w], &m.g[a..a + 2 * w], &m.g[b..b + 2 * w], &m.b[a..a + 2 * w], &m.b[b..b + 2 * w]);
            for (x, o) in o.iter_mut().enumerate() {
                let s = |p: &[u8], q: &[u8]| p[2 * x] as i16 + p[2 * x + 1] as i16 + q[2 * x] as i16 + q[2 * x + 1] as i16;
                *o = s(ra, rb) + 2 * s(ba, bb) - 3 * s(ga, gb);
            }
        }
    });
    // The line is half transparent and always has the same colour: how it looks follows from the ground on both sides.
    let line = |x: usize, y: usize, step: isize| {
        let i = (y * w + x) as isize;
        let (a, b) = ((i + step) as usize, (i - step) as usize);
        if purple[i as usize] - purple[a].max(purple[b]) < 60 {
            return false;
        }
        let (mut ed, mut dd, mut ee) = (0, 0, 0);
        for (p, full) in [(&m.r, 336), (&m.g, 268), (&m.b, 368)] {
            let (c, a, b) = (sum(p, x, y), sum(p, a % w, a / w), sum(p, b % w, b / w));
            if (a - b).abs() > 130 {
                return false;
            }
            let ground = (a + b) / 2;
            let (e, d) = (c - ground, full - ground * 27 / 64);
            ed += e * d;
            dd += d * d;
            ee += e * e;
        }
        let part = ed * 64 / dd.max(1);
        (26..80).contains(&part) && ee - part * (ed / 64) < 3 * 52 * 52
    };
    const BAND: usize = 16;
    let hits = par(h.div_ceil(BAND), |k| {
        let mut o = Vec::new();
        for y in (k * BAND).max(4)..((k + 1) * BAND).min(h - 4) {
            for x in 4..w - 4 {
                let s = w as isize;
                if purple[y * w + x] > 60 && [4, 4 * s, 3 * s + 3, 3 * s - 3].into_iter().any(|step| line(x, y, step)) {
                    o.push((x, y));
                }
            }
        }
        o
    });
    let mut on = vec![false; w * h];
    hits.iter().flatten().for_each(|&(x, y)| on[y * w + x] = true);
    let half = w as f64;
    let mut hide = |x0: f64, y0: f64, x1: f64, y1: f64| {
        let lim = |v: f64, n: usize| (v / CELL).clamp(0.0, n as f64) as usize;
        for y in lim(y0, h)..lim(y1, h) {
            on[y * w + lim(x0 + half, w)..y * w + lim(x1 + half, w).max(lim(x0 + half, w))].fill(false);
        }
    };
    // fixed parts of the game's screen, and the player's own figure: they always stand at the same place
    for a in [(-half, 0.0, 900.0 - half, 110.0), (half - 420.0, 0.0, half, 720.0), (-half, 1140.0, half, 1440.0), (-130.0, 430.0, 130.0, 740.0)].iter().chain(covered) {
        hide(a.0, a.1, a.2, a.3);
    }
    // only long, crooked pieces belong to the outline
    let mut o = Outline::new();
    let (mut todo, mut piece) = (Vec::new(), Vec::new());
    let (cx, cy) = (w as i32 / 2, (PLAYER_Y / CELL) as i32);
    for &(x, y) in hits.iter().flatten() {
        if !std::mem::take(&mut on[y * w + x]) {
            continue;
        }
        todo.push((x, y));
        piece.clear();
        let (mut x0, mut x1, mut y0, mut y1) = (x, x, y, y);
        while let Some((x, y)) = todo.pop() {
            piece.push(((x as i32 - cx) as i16, (y as i32 - cy) as i16));
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            for v in y - 2..y + 3 {
                for u in x - 2..x + 3 {
                    if std::mem::take(&mut on[v * w + u]) {
                        todo.push((u, v));
                    }
                }
            }
        }
        // the frames of boxes are perfectly straight, and a spot of colour is full inside
        let (a, b) = (x1 - x0, y1 - y0);
        if a.max(b) >= 10 && a.min(b) >= 2 && (piece.len() <= 4 * (a + b) || piece.len() * 8 <= a * b) {
            o.extend(&piece);
        }
    }
    o
}

/// Cells of a whole dig, one bit each.
struct Bits(Vec<u64>);

impl Bits {
    fn new(cells: impl Iterator<Item = (i32, i32)>) -> Bits {
        let mut b = Bits(vec![0; WORDS * ROWS]);
        for (w, k) in cells.filter_map(|(x, y)| Bits::at(x, y)) {
            b.0[w] |= 1 << k;
        }
        b
    }
    fn at(x: i32, y: i32) -> Option<(usize, u32)> {
        let (x, y) = (x + MID.0, y + MID.1);
        (x >= 0 && y >= 0 && x < MID.0 * 2 && y < MID.1 * 2).then(|| (y as usize * WORDS + x as usize / 64, x as u32 % 64))
    }
    fn has(&self, x: i32, y: i32) -> bool {
        Bits::at(x, y).is_some_and(|(w, k)| self.0[w] >> k & 1 == 1)
    }
    fn near(&self, x: i32, y: i32) -> bool {
        (-1..=1).any(|v| (-1..=1).any(|u| self.has(x + u, y + v)))
    }
}

/// The outline of everything seen so far, and how often every cell was seen.
#[derive(Clone, Debug, Default)]
pub struct Chart {
    cells: Vec<(i16, i16, u8)>,
}

/// How an outline fits into a chart.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fit {
    /// how far the map moved, in pixels
    pub shift: (f64, f64),
    /// pairs of cells at this place, and at the best of all other places
    pub hits: u32,
    pub other: u32,
}

impl Fit {
    /// 0 = says nothing, 1 = certain. In 90 pairs of real pictures the right place had 480 to 2700 hits and 1.4 to 5.9
    /// times as many as any other. Things on the ground that look like the line reached 330.
    pub fn sure(&self) -> f64 {
        let (amount, lead) = ((self.hits as f64 - 250.0) / 350.0, (self.hits as f64 / self.other.max(1) as f64 - 1.2) / 0.5);
        amount.clamp(0.0, 1.0) * lead.clamp(0.0, 1.0)
    }
}

fn cells(shift: (f64, f64)) -> (i32, i32) {
    ((shift.0 / CELL).round() as i32, (shift.1 / CELL).round() as i32)
}

impl Chart {
    /// Nothing of the map was seen so far.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// How much of the map is known around a place: everything that a picture taken there shows.
    pub fn around(&self, x: f64, y: f64) -> usize {
        let (x, y) = cells((x, y));
        self.cells.iter().filter(|c| (c.0 as i32 - x).abs() < 300 && (c.1 as i32 - y).abs() < 200).count()
    }

    /// Add the outline of a picture. The map moved by `shift` pixels since the first reading.
    pub fn add(&mut self, o: &Outline, shift: (f64, f64)) {
        let d = cells(shift);
        self.merge(o.iter().map(|&(x, y)| (x as i32 - d.0, y as i32 - d.1, 1)).collect());
    }

    /// Add another chart that is shifted by `d` pixels.
    pub fn absorb(&mut self, o: &Chart, d: (f64, f64)) {
        let d = cells(d);
        self.merge(o.cells.iter().map(|&(x, y, n)| (x as i32 + d.0, y as i32 + d.1, n)).collect());
    }

    fn merge(&mut self, new: Vec<(i32, i32, u8)>) {
        if new.is_empty() {
            return;
        }
        let (old, fresh) = (Bits::new(self.cells.iter().map(|c| (c.0 as i32, c.1 as i32))), Bits::new(new.iter().map(|c| (c.0, c.1))));
        for c in &mut self.cells {
            c.2 = c.2.saturating_add(fresh.near(c.0 as i32, c.1 as i32) as u8);
        }
        if self.cells.len() + new.len() > FULL {
            self.cells.retain(|c| c.2 > 1);
        }
        self.cells.extend(new.into_iter().filter(|&(x, y, _)| !old.near(x, y) && Bits::at(x, y).is_some()).map(|(x, y, n)| (x as i16, y as i16, n)));
    }

    /// Where does this outline fit best?
    pub fn locate(&self, o: &Outline) -> Fit {
        if o.len() < 100 || self.cells.len() < 100 {
            return Fit::default();
        }
        // rough search over everything: count pairs of large cells
        let rough = |l: &mut dyn Iterator<Item = (i16, i16)>| {
            let mut l: Vec<(i32, i32)> = l.map(|(x, y)| ((x as i32).div_euclid(ROUGH), (y as i32).div_euclid(ROUGH))).collect();
            l.sort_unstable();
            l.dedup();
            l
        };
        let (known, new) = (rough(&mut self.cells.iter().map(|c| (c.0, c.1))), rough(&mut o.iter().copied()));
        const R: i32 = 110;
        const N: i32 = 2 * R + 1;
        let votes = par(8, |k| {
            let mut v = vec![0u16; (N * N) as usize];
            for &(x, y) in new.iter().skip(k).step_by(8) {
                for &(u, w) in &known {
                    let (dx, dy) = (x - u + R, y - w + R);
                    if (0..N).contains(&dx) && (0..N).contains(&dy) {
                        v[(dy * N + dx) as usize] += 1;
                    }
                }
            }
            v
        });
        let all: Vec<u32> = (0..(N * N) as usize).map(|i| votes.iter().map(|v| v[i] as u32).sum()).collect();
        // the best places, one per neighbourhood
        let mut order: Vec<i32> = (0..N * N).collect();
        order.sort_unstable_by_key(|&i| (std::cmp::Reverse(all[i as usize]), i));
        let mut best: Vec<(i32, i32)> = Vec::new();
        for i in order {
            let p = (i % N - R, i / N - R);
            if best.iter().all(|q| (q.0 - p.0).abs() > 1 || (q.1 - p.1).abs() > 1) {
                best.push(p);
                if best.len() == 24 {
                    break;
                }
            }
        }
        // exact search around them
        let bits = Bits::new(self.cells.iter().map(|c| (c.0 as i32, c.1 as i32)));
        let fine: Vec<(u32, (i32, i32))> = par(best.len(), |k| {
            let c = (best[k].0 * ROUGH, best[k].1 * ROUGH);
            let near = |(dx, dy): (i32, i32), step: usize| {
                let count = |i: i32| o.iter().step_by(step).filter(|&&(x, y)| bits.has(x as i32 - dx - i % 3 + 1, y as i32 - dy - i / 3 + 1)).count() as u32;
                (0..9).map(count).sum::<u32>()
            };
            let around = (-ROUGH..=ROUGH).flat_map(|v| (-ROUGH..=ROUGH).map(move |u| (c.0 + u, c.1 + v)));
            let b = around.map(|d| (near(d, 4), d)).max().unwrap().1;
            (near(b, 1), b)
        });
        let b = *fine.iter().max().unwrap();
        let other = fine.iter().filter(|f| (f.1 .0 - b.1 .0).abs() > 5 || (f.1 .1 - b.1 .1).abs() > 5).map(|f| f.0).max().unwrap_or(0);
        Fit { shift: (b.1 .0 as f64 * CELL, b.1 .1 as f64 * CELL), hits: b.0, other }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map overlay on rough ground: crooked purple lines, half transparent, as the game draws them.
    fn picture(seed: usize, me: (i32, i32), ground: [i32; 3]) -> Img {
        let (w, h) = (2560usize, 1440usize);
        let noise = |x: usize, y: usize| ((x / 9 * 31 + y / 9 * 57) * 7919 % 41) as i32 - 20 + ((x * 3 + y * 5) % 7) as i32;
        let mut p: [Vec<u8>; 3] = std::array::from_fn(|q| (0..w * h).map(|i| (ground[q] + noise(i % w, i / w)).clamp(0, 255) as u8).collect());
        let mut on = vec![false; w * h];
        for k in 0..9 {
            let (cx, cy, size) = (((seed + k) * 733 % 1500) as f64 - 750.0, ((seed + k) * 419 % 800) as f64 - 450.0, 40.0 + ((seed + k) * 97 % 90) as f64);
            for s in 0..3000 {
                let a = s as f64 / 3000.0 * std::f64::consts::TAU;
                let r = size * (1.0 + 0.2 * (3.0 * a + k as f64).sin() + 0.12 * (5.0 * a + seed as f64).sin());
                let (x, y) = ((cx + r * a.cos()) as i32 - me.0 + 1280, (cy + r * a.sin() * 0.8) as i32 - me.1 + PLAYER_Y as i32);
                for (u, v) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    if (0..w as i32).contains(&(x + u)) && (0..h as i32).contains(&(y + v)) {
                        on[(y + v) as usize * w + (x + u) as usize] = true;
                    }
                }
            }
        }
        for (q, full) in [84, 67, 92].into_iter().enumerate() {
            (0..w * h).filter(|&i| on[i]).for_each(|i| p[q][i] = (p[q][i] as i32 * 58 / 100 + full).min(255) as u8);
        }
        let [r, g, b] = p;
        Img::from_planes(w, h, r, g, b)
    }

    #[test]
    fn tells_how_far_the_player_went() {
        for ground in [[30, 32, 38], [150, 125, 95]] {
            let (mut chart, a) = (Chart::default(), find(&picture(3, (0, 0), ground), &[]));
            assert!(a.len() > 400, "{} cells", a.len());
            chart.add(&a, (0.0, 0.0));
            let b = find(&picture(3, (74, -52), ground), &[]);
            let f = chart.locate(&b);
            assert!(f.shift == (-74.0, 52.0) && f.sure() == 1.0, "{f:?}");
            // another map fits nowhere
            let c = chart.locate(&find(&picture(100, (0, 0), ground), &[]));
            assert!(c.sure() < 0.2, "{c:?}");
        }
        // nothing but ground
        assert!(find(&Img::from_planes(2560, 1440, vec![90; 2560 * 1440], vec![80; 2560 * 1440], vec![100; 2560 * 1440]), &[]).is_empty());
    }
}
