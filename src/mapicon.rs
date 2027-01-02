//! Finds the small Remnant icons on the map overlay. They are the name tags that tell which Remnant is which.
//! Works on a picture with a height of 1440 pixels.
use crate::img::{par, Img};
use crate::reader::strongest;

const R: i32 = 11;
const W: usize = 23;
const LANES: usize = 32;
/// a pixel cannot be more wrong than this (sum of the squares of three colours): something may cover it
const MOST: i32 = 3 * 40 * 40;

/// One version of the icon. Only its solid inside: there the colours do not depend on the ground behind it.
struct Shape {
    /// per row: red, green, blue, and -1 (all bits) where the icon is solid
    row: Vec<[[i32; LANES]; 4]>,
    /// the error of a plain patch in the average colour of the icon
    plain: f64,
}

pub struct MapIcons {
    /// the icon itself and 8 copies moved by half a pixel (the game draws it between pixels)
    shapes: Vec<Shape>,
    /// brightest and darkest places of the icon, for a quick first look
    bright: Vec<(i32, i32)>,
    dark: Vec<(i32, i32)>,
    contrast: f32,
}

impl Shape {
    /// The icon moved by half a pixel to the side `u` and `v` (-1, 0 or 1).
    fn new(px: &[u8], u: i32, v: i32) -> Shape {
        let mut s = Shape { row: vec![[[0; LANES]; 4]; W], plain: 0.0 };
        let at = |x: i32, y: i32| {
            let inside = x >= 0 && y >= 0 && x < W as i32 && y < W as i32;
            inside.then(|| &px[(y as usize * W + x as usize) * 4..][..4]).filter(|p| p[3] == 1)
        };
        let mut all = Vec::new();
        for j in 0..W {
            for i in 0..W {
                let (x, y) = (i as i32, j as i32);
                let (Some(a), Some(b), Some(c), Some(d)) = (at(x, y), at(x + u, y), at(x, y + v), at(x + u, y + v)) else { continue };
                let p: [i32; 3] = std::array::from_fn(|q| (a[q] as i32 + b[q] as i32 + c[q] as i32 + d[q] as i32 + 2) / 4);
                (0..3).for_each(|q| s.row[j][q][i] = p[q]);
                s.row[j][3][i] = -1;
                all.push(p);
            }
        }
        let mean: [i32; 3] = std::array::from_fn(|q| all.iter().map(|p| p[q]).sum::<i32>() / all.len() as i32);
        s.plain = all.iter().map(|p| (0..3).map(|q| (p[q] - mean[q]).pow(2)).sum::<i32>().min(MOST) as f64).sum();
        s
    }

    /// Likeness at a place: 1 = exactly the icon, 0 = not better than a plain patch.
    fn at(&self, m: &Img, x: i32, y: i32) -> f64 {
        let mut e = 0i32;
        for (j, [r, g, b, on]) in self.row.iter().enumerate() {
            let a = (y - R) as usize * m.w + j * m.w + (x - R) as usize;
            let (pr, pg, pb) = (&m.r[a..a + LANES], &m.g[a..a + LANES], &m.b[a..a + LANES]);
            for i in 0..LANES {
                let (dr, dg, db) = (pr[i] as i32 - r[i], pg[i] as i32 - g[i], pb[i] as i32 - b[i]);
                e += (dr * dr + dg * dg + db * db).min(MOST) & on[i];
            }
        }
        1.0 - e as f64 / self.plain
    }
}

impl Default for MapIcons {
    fn default() -> Self {
        Self::new()
    }
}

impl MapIcons {
    pub fn new() -> MapIcons {
        // red, green, blue, solid: measured on 60 icons in real screenshots, on dark and on bright ground
        let px = include_bytes!("../assets/mapicon.bin");
        let shapes = [0, 1, -1].into_iter().flat_map(|v| [0, 1, -1].map(|u| Shape::new(px, u, v))).collect();
        let lum = |i: usize| 0.3 * px[i * 4] as f32 + 0.59 * px[i * 4 + 1] as f32 + 0.11 * px[i * 4 + 2] as f32;
        let mut o: Vec<usize> = (0..W * W).filter(|&i| px[i * 4 + 3] == 1).collect();
        o.sort_by(|&a, &b| lum(a).total_cmp(&lum(b)));
        let place = |i: &usize| ((i % W) as i32 - R, (i / W) as i32 - R);
        let (lo, hi) = (&o[..16], &o[o.len() - 16..]);
        let contrast = hi.iter().map(|&i| lum(i)).sum::<f32>() - lo.iter().map(|&i| lum(i)).sum::<f32>();
        MapIcons { bright: hi.iter().map(place).collect(), dark: lo.iter().map(place).collect(), contrast, shapes }
    }

    /// (x, y, likeness) of every icon.
    pub fn find(&self, m: &Img, min: f64) -> Vec<(f64, f64, f64)> {
        let (x1, y1) = (m.w as i32 - LANES as i32, m.h as i32 - R - 1);
        const ROWS: i32 = 16;
        let mut c: Vec<(f64, i32, i32)> = par(((y1 - R) as usize).div_ceil(ROWS as usize), |k| {
            let mut o = Vec::new();
            for y in R + k as i32 * ROWS..(R + (k as i32 + 1) * ROWS).min(y1) {
                let row = y as usize * m.w;
                for x in R..x1 {
                    // the middle is light blue
                    let i = row + x as usize;
                    if m.b[i] < 150 || (m.b[i] as i32 - m.r[i] as i32) < 25 {
                        continue;
                    }
                    let sum = |l: &[(i32, i32)]| l.iter().map(|&(dx, dy)| m.l[(i as i32 + dy * m.w as i32 + dx) as usize]).sum::<f32>();
                    if sum(&self.bright) - sum(&self.dark) < 0.45 * self.contrast {
                        continue;
                    }
                    let mut s = self.shapes[0].at(m, x, y);
                    if s < min - 0.35 {
                        continue;
                    }
                    for v in &self.shapes[1..] {
                        s = s.max(v.at(m, x, y));
                    }
                    if s >= min {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_on_any_ground_and_half_covered() {
        let px = include_bytes!("../assets/mapicon.bin");
        let eyes = MapIcons::new();
        // night, bright sand, snow: before, icons on bright ground were missed
        for ground in [[18, 20, 24], [205, 172, 128], [232, 238, 250]] {
            let (w, h) = (640, 300);
            let mut p: [Vec<u8>; 3] = std::array::from_fn(|q| (0..w * h).map(|i| (ground[q] as i32 + (i * 7919 % 23) as i32 - 11).clamp(0, 255) as u8).collect());
            let at = [(100, 80, 0), (300, 150, 0), (500, 200, 9)];
            for (cx, cy, hidden) in at {
                for i in (0..W * W).filter(|&i| px[i * 4 + 3] == 1) {
                    for q in 0..3 {
                        // something yellow covers the upper rows
                        let yellow = [230, 200, 60][q];
                        p[q][(cy + i / W - 11) * w + cx + i % W - 11] = if i / W < hidden { yellow } else { px[i * 4 + q] };
                    }
                }
            }
            let [r, g, b] = p;
            let mut l = eyes.find(&Img::from_planes(w, h, r, g, b), 0.25);
            l.sort_by(|a, b| a.0.total_cmp(&b.0));
            let places: Vec<(f64, f64)> = l.iter().map(|i| (i.0, i.1)).collect();
            assert_eq!(places, [(100.0, 80.0), (300.0, 150.0), (500.0, 200.0)], "{ground:?}");
            assert!(l[0].2 > 0.95 && l[1].2 > 0.95, "{l:?}");
        }
    }
}
