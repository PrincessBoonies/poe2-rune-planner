//! Finds the small Remnant icons on the map overlay. They are the name tags that tell which Remnant is which.
//! Works on a picture with a height of 1440 pixels.
use crate::img::{par, Img};
use crate::reader::strongest;

const R: i32 = 11;
const W: usize = 23;
const LANES: usize = 32;

/// One version of the icon. Values are fixed point (x 64) so that the comparison runs on whole numbers.
struct Shape {
    /// per row and colour: template values, 0 outside the mask
    t: Vec<[i16; LANES]>,
    mask: Vec<[i16; LANES]>,
    n: f64,
    tn: f64,
}

/// How strict the search is. `SCREEN` is for the real screen, `VIDEO` only for testing with compressed video pictures.
#[derive(Clone, Copy)]
pub struct Limits {
    gain: (f64, f64),
    first: f64,
    blue: u8,
    over_red: i32,
    contrast: f32,
}
pub const SCREEN: Limits = Limits { gain: (0.7, 1.3), first: 0.5, blue: 150, over_red: 25, contrast: 0.45 };
pub const VIDEO: Limits = Limits { gain: (0.4, 1.4), first: 0.4, blue: 110, over_red: 10, contrast: 0.25 };

pub struct MapIcons {
    /// the icon itself and 8 copies moved by half a pixel (the game draws it between pixels)
    shapes: Vec<Shape>,
    /// brightest and darkest places of the icon, for a quick first look
    bright: Vec<(i32, i32)>,
    dark: Vec<(i32, i32)>,
    contrast: f32,
}

impl Shape {
    fn new(t: &[Vec<f32>; 3], ok: &[bool]) -> Shape {
        let n = ok.iter().filter(|&&o| o).count() as f64 * 3.0;
        let m = (0..W * W).filter(|&i| ok[i]).map(|i| (t[0][i] + t[1][i] + t[2][i]) as f64).sum::<f64>() / n;
        let mut s = Shape { t: vec![[0; LANES]; W * 3], mask: vec![[0; LANES]; W], n, tn: 0.0 };
        for j in 0..W {
            for i in 0..W {
                if ok[j * W + i] {
                    s.mask[j][i] = -1;
                    for q in 0..3 {
                        let v = ((t[q][j * W + i] as f64 - m) * 64.0).round();
                        s.t[j * 3 + q][i] = v as i16;
                        s.tn += v * v / 4096.0;
                    }
                }
            }
        }
        s.tn = s.tn.sqrt();
        s
    }

    /// likeness at a place; -1 if the strength is wrong (the icon is always drawn equally strong)
    fn at(&self, m: &Img, x: i32, y: i32, gain_ok: (f64, f64)) -> f64 {
        let (mut c, mut s, mut q) = (0i32, 0i32, 0i32);
        for j in 0..W {
            let a = (y - R) as usize * m.w + j * m.w + (x - R) as usize;
            let mk = &self.mask[j];
            for (k, p) in [&m.r, &m.g, &m.b].into_iter().enumerate() {
                let (px, t) = (&p[a..a + LANES], &self.t[j * 3 + k]);
                for i in 0..LANES {
                    let v = (px[i] as i16) & mk[i];
                    c += v as i32 * t[i] as i32;
                    q += v as i32 * v as i32;
                    s += v as i32;
                }
            }
        }
        let (c, s, q) = (c as f64 / 64.0, s as f64, q as f64);
        let d = q - s * s / self.n;
        let gain = c / (self.tn * self.tn);
        if d < 1.0 || gain < gain_ok.0 || gain > gain_ok.1 { -1.0 } else { c / (self.tn * d.sqrt()) }
    }
}

impl Default for MapIcons {
    fn default() -> Self {
        Self::new()
    }
}

impl MapIcons {
    pub fn new() -> MapIcons {
        let v: Vec<f32> = include_bytes!("../assets/mapicon.bin").chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let t: [Vec<f32>; 3] = std::array::from_fn(|q| (0..W * W).map(|i| v[i * 4 + q]).collect());
        let ok: Vec<bool> = (0..W * W).map(|i| v[i * 4 + 3] > 0.5).collect();
        let mut shapes = vec![Shape::new(&t, &ok)];
        for dy in [0i32, 1, -1] {
            for dx in [0i32, 1, -1] {
                if (dx, dy) == (0, 0) {
                    continue;
                }
                let mut t2: [Vec<f32>; 3] = std::array::from_fn(|_| vec![0.0; W * W]);
                let mut ok2 = vec![false; W * W];
                for j in 0..W as i32 {
                    for i in 0..W as i32 {
                        let (x, y) = (i + dx, j + dy);
                        if x < 0 || y < 0 || x >= W as i32 || y >= W as i32 {
                            continue;
                        }
                        let at = |x: i32, y: i32| y as usize * W + x as usize;
                        let four = [at(i, j), at(x, j), at(i, y), at(x, y)];
                        if four.iter().all(|&k| ok[k]) {
                            ok2[at(i, j)] = true;
                            for q in 0..3 {
                                t2[q][at(i, j)] = four.iter().map(|&k| t[q][k]).sum::<f32>() / 4.0;
                            }
                        }
                    }
                }
                shapes.push(Shape::new(&t2, &ok2));
            }
        }
        let lum = |i: usize| 0.3 * t[0][i] + 0.59 * t[1][i] + 0.11 * t[2][i];
        let mut o: Vec<usize> = (0..W * W).filter(|&i| ok[i]).collect();
        o.sort_by(|&a, &b| lum(a).total_cmp(&lum(b)));
        let place = |i: &usize| ((i % W) as i32 - R, (i / W) as i32 - R);
        let (lo, hi) = (&o[..12], &o[o.len() - 12..]);
        let contrast = (hi.iter().map(|&i| lum(i)).sum::<f32>() - lo.iter().map(|&i| lum(i)).sum::<f32>()) / 12.0;
        MapIcons { bright: hi.iter().map(place).collect(), dark: lo.iter().map(place).collect(), contrast, shapes }
    }

    /// (x, y, likeness) of every icon. Real icons score .80 to 1, look-alikes up to .78.
    pub fn find(&self, m: &Img, min: f64, lim: Limits) -> Vec<(f64, f64, f64)> {
        let (x1, y1) = (m.w as i32 - LANES as i32, m.h as i32 - R - 1);
        const ROWS: i32 = 16;
        let mut c: Vec<(f64, i32, i32)> = par(((y1 - R) as usize).div_ceil(ROWS as usize), |k| {
            let mut o = Vec::new();
            for y in R + k as i32 * ROWS..(R + (k as i32 + 1) * ROWS).min(y1) {
                let row = y as usize * m.w;
                for x in R..x1 {
                    let i = row + x as usize;
                    if m.b[i] < lim.blue || (m.b[i] as i32 - m.r[i] as i32) < lim.over_red {
                        continue;
                    }
                    let sum = |l: &[(i32, i32)]| l.iter().map(|&(dx, dy)| m.l[(i as i32 + dy * m.w as i32 + dx) as usize]).sum::<f32>();
                    if sum(&self.bright) - sum(&self.dark) < 12.0 * lim.contrast * self.contrast {
                        continue;
                    }
                    let mut s = self.shapes[0].at(m, x, y, lim.gain);
                    if s < lim.first {
                        continue;
                    }
                    for v in &self.shapes[1..] {
                        s = s.max(v.at(m, x, y, lim.gain));
                    }
                    if s > min {
                        o.push((s, x, y));
                    }
                }
            }
            o
        })
        .concat();
        strongest(&mut c, 8).into_iter().map(|(s, x, y)| (x as f64, y as f64, s)).collect()
    }
}
