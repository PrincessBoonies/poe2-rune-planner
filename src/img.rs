//! Pictures: separate colour planes, a brightness plane, and resizing.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub struct Img {
    pub w: usize,
    pub h: usize,
    pub r: Vec<u8>,
    pub g: Vec<u8>,
    pub b: Vec<u8>,
    /// brightness, 0..255
    pub l: Vec<f32>,
}

/// A few threads only: the game needs the rest of the CPU.
pub fn threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).div_ceil(3).clamp(2, 8)
}

/// Run `f` for 0..n on a few threads and return the results in order.
pub fn par<T: Send, F: Fn(usize) -> T + Sync>(n: usize, f: F) -> Vec<T> {
    let k = threads().min(n);
    if k <= 1 {
        return (0..n).map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..k)
            .map(|_| {
                s.spawn(|| {
                    let mut o = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        if i >= n {
                            return o;
                        }
                        o.push((i, f(i)));
                    }
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

/// Split `out` into bands of whole rows and fill every band on its own thread: f(first row, band).
pub fn par_rows<T: Send, F: Fn(usize, &mut [T]) + Sync>(out: &mut [T], w: usize, f: F) {
    let h = out.len() / w;
    let band = h.div_ceil(threads()).max(1);
    std::thread::scope(|s| {
        for (i, c) in out.chunks_mut(band * w).enumerate() {
            let f = &f;
            s.spawn(move || f(i * band, c));
        }
    });
}

/// Weights of an antialiased Lanczos filter: for every output pixel the first input pixel and its weights.
fn lanczos(inp: usize, out: usize) -> Vec<(usize, Vec<i32>)> {
    let sinc = |x: f64| if x == 0.0 { 1.0 } else { (x * std::f64::consts::PI).sin() / (x * std::f64::consts::PI) };
    let scale = inp as f64 / out as f64;
    let fs = scale.max(1.0);
    let sup = 3.0 * fs;
    (0..out)
        .map(|i| {
            let c = (i as f64 + 0.5) * scale;
            let a = ((c - sup + 0.5).max(0.0)) as usize;
            let b = ((c + sup + 0.5) as usize).min(inp);
            let w: Vec<f64> = (a..b)
                .map(|x| {
                    let t = (x as f64 - c + 0.5) / fs;
                    if t.abs() < 3.0 { sinc(t) * sinc(t / 3.0) } else { 0.0 }
                })
                .collect();
            let s: f64 = w.iter().sum();
            let q: Vec<i32> = w.iter().map(|v| (v / s * 16384.0).round() as i32).collect();
            // the ends are often zero: leave them out
            let n = q.iter().position(|&v| v != 0).unwrap_or(0);
            let e = q.iter().rposition(|&v| v != 0).map_or(q.len(), |i| i + 1);
            (a + n, q[n..e].to_vec())
        })
        .collect()
}

/// One row, every output pixel from exactly T input pixels (so the compiler can use wide instructions).
fn row<const T: usize>(src: &[u8], out: &mut [u8], w: &[(usize, Vec<i32>)]) {
    for (o, (a, ws)) in out.iter_mut().zip(w) {
        let s: &[u8; T] = src[*a..][..T].try_into().unwrap();
        let q: &[i32; T] = ws[..].try_into().unwrap();
        let mut v = 0;
        for k in 0..T {
            v += s[k] as i32 * q[k];
        }
        *o = fix(v);
    }
}

fn fix(v: i32) -> u8 {
    ((v + 8192) >> 14).clamp(0, 255) as u8
}

/// Weights for the rows: the same number everywhere, rounded up to a multiple of 8.
fn across(w: usize, nw: usize) -> (Vec<(usize, Vec<i32>)>, usize) {
    let mut wx = lanczos(w, nw);
    let taps = wx.iter().map(|x| x.1.len()).max().unwrap().next_multiple_of(8).min(w);
    for (a, ws) in &mut wx {
        let shift = (*a + taps).saturating_sub(w);
        *a -= shift;
        ws.splice(0..0, std::iter::repeat_n(0, shift));
        ws.resize(taps, 0);
    }
    (wx, taps)
}

/// The output rows from `y0` on, as many as fit in `out`. First across, then down.
fn resize_band(p: &[u8], w: usize, y0: usize, (wx, taps): &(Vec<(usize, Vec<i32>)>, usize), wy: &[(usize, Vec<i32>)], out: &mut [u8]) {
    let nw = wx.len();
    let need = &wy[y0..y0 + out.len() / nw];
    let first = need.iter().map(|x| x.0).min().unwrap();
    let last = need.iter().map(|x| x.0 + x.1.len()).max().unwrap();
    let mut mid = vec![0u8; (last - first) * nw];
    for (k, o) in mid.chunks_mut(nw).enumerate() {
        let src = &p[(first + k) * w..][..w];
        match taps {
            _ if nw == w => o.copy_from_slice(src),
            8 => row::<8>(src, o, wx),
            16 => row::<16>(src, o, wx),
            24 => row::<24>(src, o, wx),
            _ => {
                for (o, (a, ws)) in o.iter_mut().zip(wx) {
                    *o = fix(src[*a..][..*taps].iter().zip(ws).map(|(&v, &q)| v as i32 * q).sum());
                }
            }
        }
    }
    let mut acc = vec![0i32; nw];
    for (row, (a, ws)) in out.chunks_mut(nw).zip(need) {
        acc.fill(0);
        for (j, &q) in ws.iter().enumerate() {
            for (s, &v) in acc.iter_mut().zip(&mid[(a - first + j) * nw..][..nw]) {
                *s += v as i32 * q;
            }
        }
        for (o, &s) in row.iter_mut().zip(&acc) {
            *o = fix(s);
        }
    }
}

pub fn resize_plane(p: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    let (wx, wy) = (across(w, nw), lanczos(h, nh));
    let mut out = vec![0u8; nw * nh];
    par_rows(&mut out, nw, |y0, band| resize_band(p, w, y0, &wx, &wy, band));
    out
}

fn brightness(r: &[u8], g: &[u8], b: &[u8], l: &mut [f32]) {
    for (((o, &r), &g), &b) in l.iter_mut().zip(r).zip(g).zip(b) {
        *o = 0.3 * r as f32 + 0.59 * g as f32 + 0.11 * b as f32;
    }
}

impl Img {
    pub fn from_planes(w: usize, h: usize, r: Vec<u8>, g: Vec<u8>, b: Vec<u8>) -> Img {
        let mut l = vec![0f32; w * h];
        par_rows(&mut l, w, |y0, band| {
            let a = y0 * w..y0 * w + band.len();
            brightness(&r[a.clone()], &g[a.clone()], &b[a], band);
        });
        Img { w, h, r, g, b, l }
    }

    /// From screen memory: 4 bytes per pixel, blue first.
    pub fn from_bgra(px: &[u8], w: usize, h: usize) -> Img {
        let n = w * h;
        let (mut r, mut g, mut b) = (vec![0u8; n], vec![0u8; n], vec![0u8; n]);
        std::thread::scope(|s| {
            for (k, p) in [&mut b, &mut g, &mut r].into_iter().enumerate() {
                s.spawn(move || p.iter_mut().zip(px.chunks_exact(4)).for_each(|(o, c)| *o = c[k]));
            }
        });
        Img::from_planes(w, h, r, g, b)
    }

    pub fn from_png(bytes: &[u8]) -> Result<Img, String> {
        let (w, h, px) = read_png(bytes)?;
        let n = w * h;
        let (mut r, mut g, mut b) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
        for c in px.chunks_exact(4) {
            r.push(c[0]);
            g.push(c[1]);
            b.push(c[2]);
        }
        Ok(Img::from_planes(w, h, r, g, b))
    }

    /// Paint over a part of the picture (left, top, right, bottom), so that nothing is read there.
    pub fn blank(&mut self, a: [i32; 4]) {
        let lim = |v: i32, n: usize| v.clamp(0, n as i32) as usize;
        let (x0, x1) = (lim(a[0], self.w), lim(a[2], self.w));
        for y in lim(a[1], self.h)..lim(a[3], self.h) {
            let (i, j) = (y * self.w + x0, y * self.w + x1.max(x0));
            for p in [&mut self.r, &mut self.g, &mut self.b] {
                p[i..j].fill(24);
            }
            self.l[i..j].fill(24.0);
        }
    }

    pub fn resized(&self, nw: usize, nh: usize) -> Img {
        if (nw, nh) == (self.w, self.h) {
            return Img { w: nw, h: nh, r: self.r.clone(), g: self.g.clone(), b: self.b.clone(), l: self.l.clone() };
        }
        // every thread makes a band of all planes: few threads, small buffers
        let (wx, wy) = (&across(self.w, nw), &lanczos(self.h, nh));
        let n = nw * nh;
        let (mut r, mut g, mut b, mut l) = (vec![0u8; n], vec![0u8; n], vec![0u8; n], vec![0f32; n]);
        let band = nh.div_ceil(threads()).max(1);
        std::thread::scope(|s| {
            let cut = band * nw;
            for (i, (((r, g), b), l)) in r.chunks_mut(cut).zip(g.chunks_mut(cut)).zip(b.chunks_mut(cut)).zip(l.chunks_mut(cut)).enumerate() {
                s.spawn(move || {
                    resize_band(&self.r, self.w, i * band, wx, wy, r);
                    resize_band(&self.g, self.w, i * band, wx, wy, g);
                    resize_band(&self.b, self.w, i * band, wx, wy, b);
                    brightness(r, g, b, l);
                });
            }
        });
        Img { w: nw, h: nh, r, g, b, l }
    }

    /// Same picture with a screen height of `h` pixels.
    pub fn to_height(&self, h: usize) -> Img {
        self.resized((self.w as f64 * h as f64 / self.h as f64).round() as usize, h)
    }

    /// Brightness at half size, with 32 spare values at the end so that wide loads never run past it.
    pub fn half(&self) -> (Vec<f32>, usize, usize) {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut o = vec![0f32; w * h + 32];
        for y in 0..h {
            let a = &self.l[2 * y * self.w..][..2 * w];
            let b = &self.l[(2 * y + 1) * self.w..][..2 * w];
            for (x, v) in o[y * w..][..w].iter_mut().enumerate() {
                *v = (a[2 * x] + a[2 * x + 1] + b[2 * x] + b[2 * x + 1]) / 4.0;
            }
        }
        (o, w, h)
    }
}

/// Any 8-bit PNG as RGBA.
pub fn read_png(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("picture too large")?];
    let i = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(i.buffer_size());
    let px = match i.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        t => return Err(format!("unexpected PNG type {t:?}")),
    };
    Ok((i.width as usize, i.height as usize, px))
}

/// Fast PNG without transparency, for the saved "last reads".
pub fn write_png(path: &std::path::Path, w: usize, h: usize, rgb: &[u8]) -> Result<(), String> {
    let f = std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?);
    let mut e = png::Encoder::new(f, w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    e.write_header().and_then(|mut w| w.write_image_data(rgb)).map_err(|e| e.to_string())
}
