//! Finds the rune bars above Remnants and reads runes and crowns.
//! Works on a picture with a height of 1080 pixels (other sizes are scaled first).
//! It compares small pictures, there is no text reading.
use crate::img::{par, Img};
use crate::recipes::{Starts, Table};
use std::f64::consts::PI;

/// distance between two slots
pub const SP: f64 = 56.8;
/// from the last slot to the list button at the right end
const OFF: f64 = 60.5;
/// runes are compared as 22 x 22 pictures
const N: usize = 22;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Empty,
    /// there is a rune, but it is covered or unclear
    Unknown,
    Rune(u8),
}

#[derive(Clone, Debug)]
pub struct Bar {
    /// middle of the bar
    pub cx: f64,
    pub cy: f64,
    pub slots: Vec<Slot>,
    /// bit i = slot i (from the left) has a crown and passes its rune on
    pub crowns: u16,
    /// best and second best match per slot, for checking
    pub score: Vec<(f32, f32)>,
    /// how well the Liquid Verisium picture above the bar matches
    pub liquid: f64,
    /// Some(true) = was rerolled, Some(false) = can still be rerolled, None = cannot tell
    pub rerolled: Option<bool>,
    /// touches the edge of the screen or something covers it, so a part may be missing
    pub cut: bool,
    /// the buttons at both ends are visible, so nothing is missing (only filled bars have both)
    pub ends: bool,
    pub how: &'static str,
}

struct Tpl {
    w: usize,
    h: usize,
    /// values minus their average, rows padded to whole blocks of 8
    t: Vec<[f32; 8]>,
    /// 1 inside the template, 0 in the padding
    m: Vec<[f32; 8]>,
    n: f32,
}

impl Tpl {
    fn new(l: &[f32], lw: usize, x0: usize, y0: usize, w: usize, h: usize) -> Tpl {
        let px = |x: usize, y: usize| l[(y0 + y) * lw + x0 + x];
        let all: Vec<f32> = (0..h).flat_map(|y| (0..w).map(move |x| px(x, y))).collect();
        let m = all.iter().sum::<f32>() / all.len() as f32;
        let n = all.iter().map(|v| (v - m) * (v - m)).sum::<f32>().sqrt();
        let blocks = || (0..h).flat_map(|y| (0..w.div_ceil(8)).map(move |k| (k * 8, y)));
        let t = blocks().map(|(x, y)| std::array::from_fn(|i| if x + i < w { px(x + i, y) - m } else { 0.0 })).collect();
        let mask = blocks().map(|(x, _)| std::array::from_fn(|i| (x + i < w) as u8 as f32)).collect();
        Tpl { w, h, t, m: mask, n }
    }

    /// likeness of the picture at (x0, y0): 1 = same, 0 = unrelated
    fn at(&self, m: &Img, x0: i32, y0: i32) -> f64 {
        if x0 < 0 || y0 < 0 || x0 as usize + self.w > m.w || y0 as usize + self.h > m.h {
            return -1.0;
        }
        let k = self.w.div_ceil(8);
        let (mut c, mut s, mut q) = ([0f32; 8], [0f32; 8], [0f32; 8]);
        for y in 0..self.h {
            let a = (y0 as usize + y) * m.w + x0 as usize;
            for b in 0..k {
                let (t, mk) = (&self.t[y * k + b], &self.m[y * k + b]);
                let v: [f32; 8] = match m.l.get(a + 8 * b..a + 8 * b + 8) {
                    Some(v) => v.try_into().unwrap(),
                    None => std::array::from_fn(|i| m.l.get(a + 8 * b + i).copied().unwrap_or(0.0)),
                };
                for i in 0..8 {
                    let v = v[i] * mk[i];
                    c[i] = v.mul_add(t[i], c[i]);
                    q[i] = v.mul_add(v, q[i]);
                    s[i] += v;
                }
            }
        }
        let sum = |v: [f32; 8]| v.iter().map(|&x| x as f64).sum::<f64>();
        let (c, s, q) = (sum(c), sum(s), sum(q));
        let d = q - s * s / (self.w * self.h) as f64;
        if d < 1.0 { -1.0 } else { c / (self.n as f64 * d.sqrt()) }
    }
}

pub struct Reader {
    /// list button at half size and full size (empty bar, filled bar)
    list_half: [Fast<16>; 2],
    list_full: [Tpl; 2],
    /// i button, half and full size
    info_half: [Fast<16>; 1],
    info_full: [Tpl; 1],
    /// Liquid Verisium picture above the bar, half and full size
    liquid_half: [Fast<24>; 1],
    liquid_full: [Tpl; 1],
    ring: Vec<f32>,
    runes: Vec<Vec<f32>>,
    /// the kinds of bars that exist in the game
    starts: Starts,
}

fn normed(mut v: Vec<f32>) -> Vec<f32> {
    let m = v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64;
    let mut s = 0f64;
    for x in &mut v {
        *x -= m as f32;
        s += (*x * *x) as f64;
    }
    let s = if s.sqrt() < 1e-6 { 1.0 } else { s.sqrt() } as f32;
    v.iter_mut().for_each(|x| *x /= s);
    v
}

pub fn dot(a: &[f32], b: &[f32]) -> f64 {
    let mut acc = [0f32; 8];
    let (ca, cb) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f32 = ca.remainder().iter().zip(cb.remainder()).map(|(x, y)| x * y).sum();
    for (x, y) in ca.zip(cb) {
        for k in 0..8 {
            acc[k] += x[k] * y[k];
        }
    }
    (acc.iter().sum::<f32>() + rest) as f64
}

fn bil(m: &Img, x: f64, y: f64) -> f32 {
    let (a, b) = (x.floor(), y.floor());
    if a < 0.0 || b < 0.0 || a as usize + 1 >= m.w || b as usize + 1 >= m.h {
        return 0.0;
    }
    let (u, v) = ((x - a) as f32, (y - b) as f32);
    let i = b as usize * m.w + a as usize;
    (m.l[i] * (1.0 - u) + m.l[i + 1] * u) * (1.0 - v) + (m.l[i + m.w] * (1.0 - u) + m.l[i + m.w + 1] * u) * v
}

/// brightness along the lower half of a slot's ring (the crown sits on the upper half)
fn ring_line(m: &Img, cx: f64, cy: f64) -> Vec<f32> {
    let mut o = Vec::with_capacity(275);
    for r in 12..=22 {
        for a in 0..=24 {
            let t = PI * (0.08 + 0.84 * a as f64 / 24.0);
            o.push(bil(m, cx + r as f64 * t.cos(), cy + r as f64 * t.sin()));
        }
    }
    normed(o)
}

/// how many bright pixels are inside a slot
fn lit(m: &Img, cx: f64, cy: f64) -> i32 {
    let mut k = 0;
    for y in -15i32..=15 {
        for x in -15i32..=15 {
            let (px, py) = (cx as i32 + x, cy as i32 + y);
            if x * x + y * y > 225 || px < 0 || py < 0 || px >= m.w as i32 || py >= m.h as i32 {
                continue;
            }
            let i = py as usize * m.w + px as usize;
            k += (m.r[i].max(m.g[i]).max(m.b[i]) > 125) as i32;
        }
    }
    k
}

/// contrast inside a slot: an empty slot is nearly flat
fn spread(m: &Img, cx: f64, cy: f64) -> f64 {
    let (mut a, mut q, mut n) = (0f64, 0f64, 0f64);
    for y in -13i32..=13 {
        for x in -13i32..=13 {
            if x * x + y * y > 169 {
                continue;
            }
            let (px, py) = (cx as i32 + x, cy as i32 + y);
            if px < 0 || py < 0 || px >= m.w as i32 || py >= m.h as i32 {
                return 99.0;
            }
            let v = m.l[py as usize * m.w + px as usize] as f64;
            a += v;
            q += v * v;
            n += 1.0;
        }
    }
    (q / n - a * a / n / n).max(0.0).sqrt()
}

/// gold on the upper half of the ring = crown
fn crown(m: &Img, cx: f64, cy: f64) -> f64 {
    let (mut s, mut n) = (0f64, 0);
    for r in 18..=25 {
        for a in 0..=24 {
            let t = -PI * (0.12 + 0.76 * a as f64 / 24.0);
            let (x, y) = ((cx + r as f64 * t.cos()).round_ties_even() as i32, (cy + r as f64 * t.sin()).round_ties_even() as i32);
            if x < 0 || y < 0 || x >= m.w as i32 || y >= m.h as i32 {
                continue;
            }
            let i = y as usize * m.w + x as usize;
            s += (m.r[i].min(m.g[i]) as i32 - m.b[i] as i32).max(0) as f64;
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { s / n as f64 }
}

/// A rune as a 22 x 22 picture of "how different from the background", so that colour does not matter.
fn strength(m: &Img, cx: f64, cy: f64, size: f64) -> Vec<f32> {
    let st = size / N as f64;
    let px = |c: f64, i: usize, u: usize, max: usize| {
        ((c - size / 2.0 + (i as f64 + 0.25 + 0.5 * u as f64) * st - 0.5).round_ties_even() as i64).clamp(0, max as i64 - 1) as usize
    };
    let xs: Vec<usize> = (0..N * 2).map(|k| px(cx, k / 2, k % 2, m.w)).collect();
    let ys: Vec<usize> = (0..N * 2).map(|k| px(cy, k / 2, k % 2, m.h)).collect();
    let mut c = [[0u16; N * N]; 3];
    for (q, p) in [&m.r, &m.g, &m.b].into_iter().enumerate() {
        for j in 0..N {
            let (ra, rb) = (&p[ys[2 * j] * m.w..][..m.w], &p[ys[2 * j + 1] * m.w..][..m.w]);
            for i in 0..N {
                let (a, b) = (xs[2 * i], xs[2 * i + 1]);
                c[q][j * N + i] = ra[a] as u16 + ra[b] as u16 + rb[a] as u16 + rb[b] as u16;
            }
        }
    }
    let md: Vec<f32> = c
        .iter()
        .map(|v| {
            let mut z = *v;
            *z.select_nth_unstable(N * N / 2).1 as f32 / 4.0
        })
        .collect();
    let mut o = vec![0f32; N * N];
    for j in 0..N {
        for i in 0..N {
            let (a, b) = (i as f64 - (N - 1) as f64 / 2.0, j as f64 - (N - 1) as f64 / 2.0);
            if (a * a + b * b).sqrt() <= N as f64 * 0.47 {
                o[j * N + i] = (0..3).map(|q| (c[q][j * N + i] as f32 / 4.0 - md[q]).powi(2)).sum::<f32>().sqrt();
            }
        }
    }
    normed(o)
}

/// Sums of brightness and squared brightness, for any rectangle in four steps.
struct Sums {
    w: usize,
    s: Vec<f64>,
    q: Vec<f64>,
}

impl Sums {
    fn new(p: &[f32], w: usize, h: usize) -> Sums {
        let (mut s, mut q) = (vec![0f64; (w + 1) * (h + 1)], vec![0f64; (w + 1) * (h + 1)]);
        for y in 0..h {
            let (mut a, mut b) = (0f64, 0f64);
            for x in 0..w {
                let v = p[y * w + x] as f64;
                a += v;
                b += v * v;
                s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1] + a;
                q[(y + 1) * (w + 1) + x + 1] = q[y * (w + 1) + x + 1] + b;
            }
        }
        Sums { w: w + 1, s, q }
    }
    /// n * variance of the rectangle
    fn var(&self, x: usize, y: usize, w: usize, h: usize) -> f64 {
        let (a, b) = (y * self.w + x, (y + h) * self.w + x);
        let f = |v: &[f64]| v[b + w] - v[b] - v[a + w] + v[a];
        let s = f(&self.s);
        f(&self.q) - s * s / (w * h) as f64
    }
}

/// A template for the fast search: rows padded to C values so that the comparison runs on whole blocks.
struct Fast<const C: usize> {
    w: usize,
    h: usize,
    t: Vec<[f32; C]>,
    n: f32,
}

impl<const C: usize> Fast<C> {
    fn new(t: &Tpl) -> Self {
        let k = t.w.div_ceil(8);
        Fast { w: t.w, h: t.h, t: t.t.chunks(k).map(|r| std::array::from_fn(|i| r[i / 8][i % 8])).collect(), n: t.n }
    }
    #[inline(always)]
    fn at(&self, p: &[f32], w: usize, x: usize, y: usize) -> f32 {
        let mut acc = [0f32; C];
        for (j, t) in self.t.iter().enumerate() {
            let a: &[f32; C] = p[(y + j) * w + x..][..C].try_into().unwrap();
            for k in 0..C {
                acc[k] = a[k].mul_add(t[k], acc[k]);
            }
        }
        acc.iter().sum::<f32>() / self.n
    }
}

/// All places in the half-size picture that look like one of the templates.
/// Every second place is tried first; its neighbours only if it looks a little like the template (`first`).
/// Measured on 135 true places: one step away they still score at least .60 (list button), .46 (i button), .61 (picture).
fn search<const C: usize>(p: &[f32], w: usize, h: usize, sums: &Sums, tpl: &[Fast<C>], first: f64, min: f64) -> Vec<(f64, i32, i32)> {
    let (tw, th) = (tpl[0].w, tpl[0].h);
    let flat = (tw * th) as f64 * 121.0;
    let like = |x: usize, y: usize| {
        let d = sums.var(x, y, tw, th);
        if d < flat { -1.0 } else { tpl.iter().map(|t| t.at(p, w, x, y)).fold(-1e9, f32::max) as f64 / d.sqrt() }
    };
    const ROWS: usize = 6;
    let (ny, nx) = ((h - th).div_ceil(2), (w - tw).div_ceil(2));
    let mut c: Vec<(f64, i32, i32)> = par(ny.div_ceil(ROWS), |k| {
        let mut o = Vec::new();
        for y in k * ROWS..((k + 1) * ROWS).min(ny) {
            for x in 0..nx {
                let (x, y) = (2 * x, 2 * y);
                if like(x, y) < first {
                    continue;
                }
                for (y, x) in (y.saturating_sub(1)..=y + 1).flat_map(|y| (x.saturating_sub(1)..=x + 1).map(move |x| (y, x))) {
                    if x < w - tw && y < h - th {
                        let s = like(x, y);
                        if s > min {
                            o.push((s, x as i32, y as i32));
                        }
                    }
                }
            }
        }
        o
    })
    .concat();
    strongest(&mut c, 12)
}

/// Keep the best hit of every neighbourhood.
pub fn strongest(c: &mut [(f64, i32, i32)], near: i32) -> Vec<(f64, i32, i32)> {
    c.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut o: Vec<(f64, i32, i32)> = Vec::new();
    for h in c.iter() {
        if !o.iter().any(|u| (u.1 - h.1).abs() < near && (u.2 - h.2).abs() < near) {
            o.push(*h);
        }
    }
    o
}

/// Exact place of a hit in the full-size picture.
fn fine(m: &Img, tpl: &[Tpl], hit: (f64, i32, i32)) -> (f64, i32, i32) {
    let mut b = (-1f64, 0, 0);
    for dy in -2..=3 {
        for dx in -2..=3 {
            let (x, y) = (hit.1 * 2 + dx, hit.2 * 2 + dy);
            for t in tpl {
                let s = t.at(m, x, y);
                if s > b.0 {
                    b = (s, x, y);
                }
            }
        }
    }
    b
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl Reader {
    pub fn new() -> Reader {
        // e = part of a frame with an empty bar, f = part of a frame with a filled bar
        let e = Img::from_png(include_bytes!("../assets/bar_empty.png")).unwrap();
        let f = Img::from_png(include_bytes!("../assets/bar_filled.png")).unwrap();
        let (eh, ew, _) = e.half();
        let (fh, fw, _) = f.half();
        let runes = include_bytes!("../assets/runes.bin")
            .chunks_exact(N * N * 4)
            .map(|c| c.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
            .collect();
        Reader {
            list_half: [Fast::new(&Tpl::new(&eh, ew, 104, 37, 16, 18)), Fast::new(&Tpl::new(&fh, fw, 186, 23, 16, 18))],
            list_full: [Tpl::new(&e.l, e.w, 208, 74, 32, 36), Tpl::new(&f.l, f.w, 372, 46, 32, 36)],
            info_half: [Fast::new(&Tpl::new(&fh, fw, 12, 24, 15, 16))],
            info_full: [Tpl::new(&f.l, f.w, 24, 48, 30, 32)],
            liquid_half: [Fast::new(&Tpl::new(&eh, ew, 14, 8, 21, 19))],
            liquid_full: [Tpl::new(&e.l, e.w, 28, 15, 42, 40)],
            ring: ring_line(&e, 49.5, 90.5),
            runes,
            starts: Table::new().starts,
        }
    }

    /// 0 = no slot here, 1 = empty slot, 2 = slot with a rune
    fn kind(&self, m: &Img, x: f64, y: f64) -> u8 {
        if x < 22.0 || x > m.w as f64 - 22.0 {
            return 0;
        }
        let sd = spread(m, x, y);
        if sd > 52.0 && lit(m, x, y) >= 230 {
            return 2;
        }
        if sd < 14.0 {
            let mut best = -1f64;
            for dx in -2..=2 {
                for dy in -2..=2 {
                    best = best.max(dot(&ring_line(m, x + dx as f64, y + dy as f64), &self.ring));
                }
            }
            return (best >= 0.45) as u8;
        }
        0
    }

    /// Count slots from a known end. One covered slot does not end the bar.
    fn walk(&self, m: &Img, x0: f64, y: f64, dir: f64, max: usize) -> Vec<u8> {
        let (mut k, mut n) = (Vec::new(), 0);
        for i in 0..max {
            let t = self.kind(m, x0 + dir * i as f64 * SP, y);
            k.push(t);
            if t > 0 {
                n = i + 1;
            } else if i > n {
                break;
            }
        }
        k.truncate(n);
        k
    }

    fn add(&self, m: &Img, bars: &mut Vec<Bar>, x0: f64, y: f64, dir: f64, how: &'static str) {
        let mut k = self.walk(m, x0, y, dir, 10);
        let filled = k.iter().filter(|&&t| t == 2).count();
        if filled >= 2 {
            k.truncate(k.iter().rposition(|&t| t == 2).unwrap() + 1);
        }
        if k.len() < 2 || filled == 0 {
            return;
        }
        let cx = x0 + dir * (k.len() - 1) as f64 * SP / 2.0;
        if bars.iter().any(|b| (b.cx - cx).abs() < 40.0 && (b.cy - y).abs() < 20.0) {
            return;
        }
        let next = x0 + dir * k.len() as f64 * SP;
        if dir < 0.0 {
            k.reverse();
        }
        bars.push(Bar {
            cx,
            cy: y,
            slots: k.iter().map(|&t| if t == 1 { Slot::Empty } else { Slot::Unknown }).collect(),
            crowns: 0,
            score: vec![(0.0, 0.0); k.len()],
            liquid: -1.0,
            rerolled: None,
            cut: next < 22.0 || next > m.w as f64 - 22.0,
            ends: false,
            how,
        });
    }

    /// Best matching rune at a place: (rune, likeness, lead over the second best).
    /// `size` is the width of the rune picture in pixels.
    pub fn rune(&self, m: &Img, cx: f64, cy: f64, size: f64, scales: &[f64]) -> (usize, f64, f64) {
        let s = self.rune_scores(m, cx, cy, size, scales);
        let x = (0..s.len()).fold(0, |b, k| if s[k] > s[b] { k } else { b });
        let second = (0..s.len()).filter(|&k| k != x).map(|k| s[k]).fold(-1.0, f64::max);
        (x, s[x], s[x] - second)
    }

    /// Likeness of every rune, each at its best place within 2 pixels.
    pub fn rune_scores(&self, m: &Img, cx: f64, cy: f64, size: f64, scales: &[f64]) -> Vec<f64> {
        let mut best = vec![-1f64; self.runes.len()];
        for s in scales {
            for a in -2..=2 {
                for b in -2..=2 {
                    let v = strength(m, cx + a as f64, cy + b as f64, size * s);
                    for (o, t) in best.iter_mut().zip(&self.runes) {
                        *o = o.max(dot(&v, t));
                    }
                }
            }
        }
        best
    }

    /// Bright ground beside an open bar can look like more slots at its left end, with something in them that is no rune.
    /// A bar comes with one rune, so the kinds of bars in the game tell which slots are real. Not sure = `cut`.
    fn trim(&self, m: &Img, b: &mut Bar) {
        let lit: Vec<usize> = (0..b.slots.len()).filter(|&i| b.slots[i] != Slot::Empty).collect();
        let extra = b.slots.iter().take_while(|s| **s == Slot::Unknown).count();
        let (Some(&at), true) = (lit.last(), extra > 0 && lit.len() == extra + 1 && lit.len() < b.slots.len()) else { return };
        let Slot::Rune(r) = b.slots[at] else { return };
        let kinds: Vec<usize> = (0..=extra).filter(|&k| self.starts.has(b.slots.len() - k, at - k, r)).collect();
        let k = match kinds[..] {
            [] => return,
            [k] => k,
            // the Liquid Verisium picture stands over the middle
            _ => match kinds.iter().copied().filter(|&k| self.liquid(m, b.cx + k as f64 * SP / 2.0, b.cy) >= 0.6).collect::<Vec<_>>()[..] {
                [k] => k,
                _ => {
                    b.cut = true;
                    return;
                }
            },
        };
        b.slots.drain(..k);
        b.slots[..extra - k].fill(Slot::Empty);
        b.score.drain(..k);
        b.crowns >>= k;
        b.cx += k as f64 * SP / 2.0;
    }

    /// likeness of the Liquid Verisium picture over the middle of a bar
    fn liquid(&self, m: &Img, cx: f64, cy: f64) -> f64 {
        let at = |dx, dy| self.liquid_full[0].at(m, cx as i32 - 21 + dx, cy as i32 - 75 + dy);
        (-4..=4).flat_map(|dy| (-4..=4).map(move |dx| (dx, dy))).map(|(dx, dy)| at(dx, dy)).fold(-1.0, f64::max)
    }

    /// Every rune bar in a picture that is 1080 pixels high.
    pub fn read(&self, m: &Img) -> Vec<Bar> {
        let (p, w, h) = m.half();
        let sums = Sums::new(&p, w, h);
        let mut bars = Vec::new();
        // three independent signs of a bar: list button (right end), i button (left end), Liquid Verisium picture (middle)
        for c in search(&p, w, h, &sums, &self.list_half, 0.45, 0.55) {
            let (s, x, y) = fine(m, &self.list_full, c);
            if s >= 0.80 {
                self.add(m, &mut bars, x as f64 + 15.5 - OFF, y as f64 + 17.0, -1.0, "list button");
            }
        }
        for c in search(&p, w, h, &sums, &self.info_half, 0.35, 0.60) {
            let (s, x, y) = fine(m, &self.info_full, c);
            if s >= 0.80 {
                self.add(m, &mut bars, x as f64 + 14.5 + 62.5, y as f64 + 15.5, 1.0, "i button");
            }
        }
        for c in search(&p, w, h, &sums, &self.liquid_half, 0.45, 0.60) {
            let (s, x, y) = fine(m, &self.liquid_full, c);
            if s < 0.66 {
                continue;
            }
            let (cx, cy) = (x as f64 + 21.0, y as f64 + 76.0);
            // the picture stands over the middle: on a slot (odd count) or between two (even count)
            let odd = self.kind(m, cx, cy) > 0;
            let (l, r) = if odd { (cx, cx) } else { (cx - SP / 2.0, cx + SP / 2.0) };
            if !odd && self.kind(m, l, cy) == 0 && self.kind(m, r, cy) == 0 {
                continue;
            }
            let half = self.walk(m, r, cy, 1.0, 6).len().max(self.walk(m, l, cy, -1.0, 6).len());
            let n = if odd { (2 * half).saturating_sub(1) } else { 2 * half };
            if (2..=10).contains(&n) {
                self.add(m, &mut bars, cx + (n - 1) as f64 * SP / 2.0, cy, -1.0, "picture above the bar");
            }
        }
        // read every slot
        let jobs: Vec<(usize, usize)> = bars.iter().enumerate().flat_map(|(q, b)| (0..b.slots.len()).map(move |i| (q, i))).collect();
        let size = 33.0 / 47.35 * SP;
        let got = par(jobs.len(), |k| {
            let b = &bars[jobs[k].0];
            let x = b.cx + (jobs[k].1 as f64 - (b.slots.len() - 1) as f64 / 2.0) * SP;
            let rune = (b.slots[jobs[k].1] != Slot::Empty).then(|| {
                let r = self.rune(m, x, b.cy, size, &[1.0]);
                if r.1 < 0.80 || r.2 < 0.08 { self.rune(m, x, b.cy, size, &[0.9, 0.95, 1.0, 1.05, 1.1]) } else { r }
            });
            (crown(m, x, b.cy), rune)
        });
        for (&(q, i), (c, rune)) in jobs.iter().zip(got) {
            let b = &mut bars[q];
            b.crowns |= ((c > 10.0) as u16) << i;
            if let Some((r, s, lead)) = rune {
                b.score[i] = (s as f32, lead as f32);
                b.slots[i] = if s >= 0.75 { Slot::Rune(r as u8) } else { Slot::Unknown };
            }
        }
        for b in &mut bars {
            self.trim(m, b);
            b.liquid = self.liquid(m, b.cx, b.cy);
            if b.liquid < 0.6 && b.cy >= 112.0 {
                // the picture stands over the middle of the whole bar: if it is beside ours, slots are covered
                let beside = |k: i32| self.liquid(m, b.cx + k as f64 * SP / 2.0, b.cy) >= 0.7;
                b.cut |= (1..=4).any(|k| beside(k) || beside(-k));
            }
            let side = (b.slots.len() - 1) as f64 / 2.0 * SP;
            let button = |t: &[Tpl], x: f64, y: f64| (-3..=3).any(|dy| (-3..=3).any(|dx| t.iter().any(|t| t.at(m, x.round() as i32 + dx, y.round() as i32 + dy) >= 0.65)));
            b.ends = button(&self.info_full, b.cx - side - 77.0, b.cy - 15.5) && button(&self.list_full, b.cx + side + OFF - 15.5, b.cy - 17.0);
            let open = b.slots.contains(&Slot::Empty);
            b.rerolled = if b.liquid >= 0.6 || open {
                Some(false)
            } else if b.cy < 112.0 {
                None
            } else {
                Some(true)
            };
        }
        bars.sort_by(|a, b| a.cx.total_cmp(&b.cx));
        bars
    }
}
