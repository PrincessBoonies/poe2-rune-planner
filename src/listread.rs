//! Reads the game's recipe list ("Runeshape Combinations") when it is open at the left side of the screen.
//! Works on a picture with a height of 1440 pixels. The rows are found by their rune tiles, so a scrolled list works too.
use crate::img::{par, read_png, Img};
use crate::reader::dot;
use crate::recipes::Table;

/// middle of the first tile column, distance between columns
const X0: f64 = 98.0;
const DX: f64 = 54.0;
/// the rows are visible between these lines
const TOP: i32 = 222;
const BOTTOM: i32 = 896;
/// the window of the game that holds the list: left, top, right, bottom
pub const PANEL: (f64, f64, f64, f64) = (0.0, 50.0, 785.0, 1035.0);
/// tiles are compared as 22 x 22 pictures
const N: usize = 22;
const RADIUS: f32 = 9.4;

/// The runes as ink drawings.
pub struct Ink {
    t: Vec<Vec<f32>>,
    /// two runes are drawn embossed: Opulent in gold, Wisdom in silver (rune, drawing)
    metal: Vec<(usize, Vec<f32>)>,
}

/// Average 0 and length 1 inside a circle, 0 outside (there is the frame of the tile).
fn inside(mut v: Vec<f32>) -> Vec<f32> {
    let far = |i: usize| {
        let c = (N - 1) as f32 / 2.0;
        ((i % N) as f32 - c).hypot((i / N) as f32 - c) > RADIUS
    };
    let k: Vec<usize> = (0..N * N).filter(|&i| !far(i)).collect();
    let m = k.iter().map(|&i| v[i]).sum::<f32>() / k.len() as f32;
    let n = k.iter().map(|&i| (v[i] - m) * (v[i] - m)).sum::<f32>().sqrt().max(1e-6);
    for i in 0..N * N {
        v[i] = if far(i) { 0.0 } else { (v[i] - m) / n };
    }
    v
}

impl Default for Ink {
    fn default() -> Self {
        Self::new()
    }
}

impl Ink {
    pub fn new() -> Ink {
        let (w, h, px) = read_png(include_bytes!("../assets/runes.png")).unwrap();
        let t = (0..w / h)
            .map(|k| {
                // brightness of the picture on black, averaged over the cells
                let (mut v, mut c) = (vec![0f32; N * N], vec![0f32; N * N]);
                const F: usize = 4;
                for y in 0..h * F {
                    for x in 0..h * F {
                        let i = (y / F * w + k * h + x / F) * 4;
                        let o = y * N / (h * F) * N + x * N / (h * F);
                        v[o] += px[i..i + 3].iter().max().copied().unwrap() as f32 * px[i + 3] as f32 / 255.0;
                        c[o] += 1.0;
                    }
                }
                inside(v.iter().zip(&c).map(|(a, b)| a / b).collect())
            })
            .collect();
        // made with: check ink
        let metal = [("Opulent", &include_bytes!("../assets/opulent_gold.bin")[..]), ("Wisdom", &include_bytes!("../assets/wisdom_silver.bin")[..])]
            .map(|(n, b)| (Table::new().rune_named(n).unwrap() as usize, b.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()))
            .into();
        Ink { t, metal }
    }

    /// How dark is every cell compared with the wood around it?
    pub fn look(m: &Img, cx: f64, cy: f64, size: f64) -> Vec<f32> {
        let st = size / N as f64;
        let px = |c: f64, k: usize, max: usize| ((c - size / 2.0 + (k as f64 + 0.5) * st / 2.0 - 0.5).round() as i64).clamp(0, max as i64 - 1) as usize;
        let xs: Vec<usize> = (0..N * 2).map(|k| px(cx, k, m.w)).collect();
        let mut v = vec![0f32; N * N];
        for j in 0..N * 2 {
            let row = px(cy, j, m.h) * m.w;
            for (i, x) in xs.iter().enumerate() {
                let (r, g, b) = (m.r[row + x], m.g[row + x], m.b[row + x]);
                // purple and gold ink count as dark too
                v[j / 2 * N + i / 2] += if (b as i32) < r as i32 + 12 { r.min(g).min(b) } else { g } as f32 / 4.0;
            }
        }
        let mut z = v.clone();
        let wood = *z.select_nth_unstable_by(N * N * 7 / 10, f32::total_cmp).1;
        inside(v.iter().map(|x| (wood - x).max(0.0)).collect())
    }

    /// Likeness of every rune, each at its best place within `near` pixels.
    pub fn scores(&self, m: &Img, cx: f64, cy: f64, near: i32, sizes: &[f64]) -> Vec<f64> {
        let mut best = vec![-1f64; self.t.len()];
        for &s in sizes {
            for a in -near..=near {
                for b in -near..=near {
                    let v = Ink::look(m, cx + a as f64, cy + b as f64, s);
                    for (o, t) in best.iter_mut().zip(&self.t) {
                        *o = o.max(dot(&v, t));
                    }
                    for (k, t) in &self.metal {
                        best[*k] = best[*k].max(dot(&v, t));
                    }
                }
            }
        }
        best
    }

    fn best(&self, m: &Img, cx: f64, cy: f64) -> f64 {
        self.scores(m, cx, cy, 0, &[47.0]).into_iter().fold(-1.0, f64::max)
    }
}

#[derive(Clone, Debug)]
pub struct ListRow {
    /// middle of the rune tiles
    pub y: f64,
    /// index in the recipe table
    pub recipe: usize,
    /// average likeness of the tiles, and lead over the next best recipe of the same length
    pub score: f64,
    pub lead: f64,
}

#[derive(Clone, Debug)]
pub struct ListRead {
    pub rows: Vec<ListRow>,
    /// slot and rune that the Remnant came with (blue frame)
    pub pre: Option<(usize, u8)>,
    /// bit i = slot i has a crown (gold frame)
    pub crowns: u16,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Frame {
    Plain,
    Pre,
    Crown,
}

/// Colour of the frame around a tile.
fn frame(m: &Img, x: f64, y: f64) -> Frame {
    let (x, y) = (x as i32, y as i32);
    let (mut gold, mut blue, mut n) = (0, 0, 0);
    for d in 19..=25 {
        // the strongest colour across the frame line, along all four sides
        for t in (-16i32..=16).step_by(2) {
            for (px, py) in [(x + t, y + d), (x + t, y - d), (x + d, y + t), (x - d, y + t)] {
                if px < 0 || py < 0 || px >= m.w as i32 || py >= m.h as i32 {
                    continue;
                }
                let i = py as usize * m.w + px as usize;
                let (r, g, b) = (m.r[i] as i32, m.g[i] as i32, m.b[i] as i32);
                n += 1;
                gold += (r.min(g) - b > 75 && g > 120) as i32;
                blue += (b - r > 22) as i32;
            }
        }
    }
    if gold * 100 > n * 7 {
        Frame::Crown
    } else if blue * 100 > n * 7 {
        Frame::Pre
    } else {
        Frame::Plain
    }
}

pub fn read(m: &Img, ink: &Ink, t: &Table) -> Option<ListRead> {
    if m.w < 800 {
        return None;
    }
    // 1. every second line: does a rune stand in the first column here?
    let n = ((BOTTOM - TOP) / 2 + 1) as usize;
    let look = |y: f64| {
        let a = ink.best(m, X0, y);
        if a < 0.42 { a } else { a.min(ink.best(m, X0 + DX, y) + 0.1) }
    };
    let s: Vec<f64> = par(n, |i| look((TOP + 2 * i as i32) as f64));
    let mut ys: Vec<f64> = Vec::new();
    let mut order: Vec<usize> = (0..n).filter(|&i| s[i] >= 0.42).collect();
    order.sort_by(|&a, &b| s[b].total_cmp(&s[a]));
    for i in order {
        let y = (TOP + 2 * i as i32) as f64;
        if ys.iter().all(|v| (v - y).abs() > 40.0) {
            ys.push(y);
        }
    }
    ys.sort_by(f64::total_cmp);
    if ys.is_empty() {
        return None;
    }
    // 2. read the tiles of every row; only real recipes count
    let rows: Vec<Option<(ListRow, Vec<Frame>)>> = par(ys.len(), |k| {
        let y = ys[k];
        let mut tiles: Vec<Vec<f64>> = Vec::new();
        for c in 0..10 {
            let v = ink.scores(m, X0 + DX * c as f64, y, 2, &[46.0, 48.0]);
            if v.iter().cloned().fold(-1.0, f64::max) < 0.52 {
                break;
            }
            tiles.push(v);
        }
        if tiles.len() < 2 {
            return None;
        }
        let mut l: Vec<(f64, usize)> = t
            .list
            .iter()
            .enumerate()
            .filter(|(_, r)| r.runes.len() == tiles.len())
            .map(|(i, r)| (r.runes.iter().zip(&tiles).map(|(&x, v)| v[x as usize]).sum::<f64>() / tiles.len() as f64, i))
            .collect();
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        let b = *l.first()?;
        let lead = b.0 - l.get(1).map_or(0.0, |x| x.0);
        let f = (0..tiles.len()).map(|c| frame(m, X0 + DX * c as f64, y)).collect();
        (b.0 >= 0.62 && lead >= 0.06).then_some((ListRow { y, recipe: b.1, score: b.0, lead }, f))
    });
    let rows: Vec<(ListRow, Vec<Frame>)> = rows.into_iter().flatten().collect();
    if rows.is_empty() {
        return None;
    }
    // 3. which slot was filled from the start, which slots have crowns: the same in every row, so let the rows vote
    let mut pre = None;
    let mut crowns = 0u16;
    for c in 0..10 {
        let f: Vec<Frame> = rows.iter().filter_map(|r| r.1.get(c).copied()).collect();
        let part = |k: Frame| f.iter().filter(|x| **x == k).count() * 2 > f.len();
        if part(Frame::Crown) {
            crowns |= 1 << c;
        }
        let mut r: Vec<u8> = rows.iter().filter_map(|r| t.list[r.0.recipe].runes.get(c).copied()).collect();
        r.dedup();
        if part(Frame::Pre) && r.len() == 1 {
            pre = Some((c, r[0]));
        }
    }
    if pre.is_none() {
        // frame colour not clear: the slot that holds the same rune in every row
        let same: Vec<(usize, u8)> = (0..10)
            .filter_map(|c| {
                let mut r = rows.iter().map(|r| t.list[r.0.recipe].runes.get(c).copied());
                let a = r.next()??;
                (rows.len() > 1 && r.all(|b| b == Some(a))).then_some((c, a))
            })
            .collect();
        if same.len() == 1 {
            pre = Some(same[0]);
        }
    }
    Some(ListRead { rows: rows.into_iter().map(|r| r.0).collect(), pre, crowns })
}
