//! A small drawing surface: boxes, circles, pictures and text with smooth edges. No graphics card needed.
use crate::img;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Gdi::*;

pub type Color = (u8, u8, u8);

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    /// blue, green, red, alpha; colours already multiplied with alpha
    pub px: Vec<[u8; 4]>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        Canvas { w, h, px: vec![[0; 4]; (w * h) as usize] }
    }

    fn mix(&mut self, x: i32, y: i32, c: Color, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let a = (a.min(1.0) * 255.0 + 0.5) as u32;
        let p = &mut self.px[(y * self.w + x) as usize];
        for (o, s) in p.iter_mut().zip([c.2, c.1, c.0, 255]) {
            *o = ((s as u32 * a + *o as u32 * (255 - a) + 127) / 255) as u8;
        }
    }

    /// Box with round corners. `a` = 1 is solid.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color, a: f32) {
        for py in y.floor() as i32..(y + h).ceil() as i32 {
            for px in x.floor() as i32..(x + w).ceil() as i32 {
                let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                let dx = (x + r - cx).max(cx - (x + w - r));
                let dy = (y + r - cy).max(cy - (y + h - r));
                let d = if dx > 0.0 && dy > 0.0 { dx.hypot(dy) - r } else { dx.max(dy) - r };
                self.mix(px, py, c, (0.5 - d).clamp(0.0, 1.0) * a);
            }
        }
    }

    /// Box with a thin line around it.
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, line: f32, border: Color, fill: Color, a: f32) {
        self.rect(x, y, w, h, r, border, a);
        self.rect(x + line, y + line, w - 2.0 * line, h - 2.0 * line, (r - line).max(0.0), fill, 1.0);
    }

    /// Put another surface on top, only where this one is not empty. Both start at the same corner.
    pub fn cover(&mut self, top: &Canvas) {
        for (o, s) in self.px.iter_mut().zip(&top.px) {
            let (a, k) = (o[3] as u32, 255 - s[3] as u32);
            if s[3] > 0 && a > 0 {
                for (o, s) in o.iter_mut().zip(s) {
                    *o = ((*s as u32 * a + *o as u32 * k + 127) / 255).min(a) as u8;
                }
            }
        }
    }

    /// A line around the whole surface.
    pub fn outline(&mut self, r: f32, line: f32, c: Color) {
        let (w, h) = (self.w as f32, self.h as f32);
        for y in 0..self.h {
            for x in 0..self.w {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                if px > r && px < w - r && py > line + 1.0 && py < h - line - 1.0 && px > line + 1.0 && px < w - line - 1.0 {
                    continue;
                }
                let (dx, dy) = ((r - px).max(px - (w - r)), (r - py).max(py - (h - r)));
                let d = if dx > 0.0 && dy > 0.0 { dx.hypot(dy) - r } else { dx.max(dy) - r };
                let a = (0.5 - d).clamp(0.0, 1.0) - (0.5 - d - line).clamp(0.0, 1.0);
                self.mix(x, y, c, a);
            }
        }
    }

    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, c: Color) {
        self.rect(cx - r, cy - r, 2.0 * r, 2.0 * r, r, c, 1.0);
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, line: f32, c: Color) {
        for py in (cy - r - 1.0).floor() as i32..(cy + r + 1.0).ceil() as i32 {
            for px in (cx - r - 1.0).floor() as i32..(cx + r + 1.0).ceil() as i32 {
                let d = (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy);
                let a = (0.5 - (d - r)).clamp(0.0, 1.0) - (0.5 - (d - r + line)).clamp(0.0, 1.0);
                self.mix(px, py, c, a);
            }
        }
    }

    /// A straight line with round ends.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: Color) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let n = (dx * dx + dy * dy).max(1e-6);
        for py in (a.1.min(b.1) - w).floor() as i32..(a.1.max(b.1) + w).ceil() as i32 {
            for px in (a.0.min(b.0) - w).floor() as i32..(a.0.max(b.0) + w).ceil() as i32 {
                let (x, y) = (px as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                let t = ((x * dx + y * dy) / n).clamp(0.0, 1.0);
                let d = (x - t * dx).hypot(y - t * dy) - w / 2.0;
                self.mix(px, py, c, (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    pub fn picture(&mut self, p: &Picture, x: i32, y: i32, a: f32) {
        for j in 0..p.h {
            for i in 0..p.w {
                let (px, py) = (x + i, y + j);
                if px < 0 || py < 0 || px >= self.w || py >= self.h {
                    continue;
                }
                let s = p.px[(j * p.w + i) as usize];
                let o = &mut self.px[(py * self.w + px) as usize];
                let k = (a * 255.0) as u32;
                let sa = s[3] as u32 * k / 255;
                for (o, s) in o.iter_mut().zip(s) {
                    *o = (s as u32 * k / 255 + *o as u32 * (255 - sa) / 255).min(255) as u8;
                }
            }
        }
    }
}

/// The program's own picture: a gold rune on a dark disc.
pub fn app_icon(n: i32) -> Canvas {
    const GOLD: Color = (0xFA, 0xC7, 0x75);
    let s = n as f32;
    let mut c = Canvas::new(n, n);
    c.disc(s / 2.0, s / 2.0, s / 2.0, (0x17, 0x18, 0x1C));
    c.ring(s / 2.0, s / 2.0, s / 2.0, (s / 18.0).max(1.0), GOLD);
    // on small sizes the upright line has to stand on whole pixels
    let w = (s * 0.1).round().max(2.0);
    let x = (s * 0.39 - w / 2.0).round() + w / 2.0;
    let at = |u: f32, v: f32| (x + u * s, v * s);
    c.line(at(0.0, 0.25), at(0.0, 0.77), w, GOLD);
    c.line(at(0.0, 0.46), at(0.27, 0.27), w * 0.9, GOLD);
    c.line(at(0.0, 0.64), at(0.27, 0.45), w * 0.9, GOLD);
    c
}

/// A picture with transparency, same layout as the canvas.
#[derive(Clone)]
pub struct Picture {
    pub w: i32,
    pub h: i32,
    px: Vec<[u8; 4]>,
}

/// The 33 rune pictures at the wanted size.
pub fn rune_pictures(size: i32) -> Vec<Picture> {
    let (w, h, px) = img::read_png(include_bytes!("../assets/runes.png")).unwrap();
    let n = size as usize;
    (0..w / h)
        .map(|k| {
            let plane = |c: usize| -> Vec<u8> {
                let mut o = Vec::with_capacity(h * h);
                for y in 0..h {
                    for x in 0..h {
                        let p = &px[(y * w + k * h + x) * 4..][..4];
                        o.push(if c == 3 { p[3] } else { (p[c] as u32 * p[3] as u32 / 255) as u8 });
                    }
                }
                img::resize_plane(&o, h, h, n, n)
            };
            let (r, g, b, a) = (plane(0), plane(1), plane(2), plane(3));
            Picture { w: size, h: size, px: (0..n * n).map(|i| [b[i].min(a[i]), g[i].min(a[i]), r[i].min(a[i]), a[i]]).collect() }
        })
        .collect()
}

/// Writes text with the fonts of Windows.
pub struct Text {
    dc: HDC,
    bits: *mut u32,
    w: i32,
    h: i32,
    fonts: Vec<((i32, i32), HFONT)>,
    /// coverage to strength: thin light text on dark needs a little more
    lut: Vec<f32>,
}

/// Text is drawn this many times larger and averaged: smooth, with even letter spacing.
const F: i32 = 4;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

impl Text {
    pub fn new() -> Text {
        let (w, h) = (900 * F, 64 * F);
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut i: BITMAPINFO = std::mem::zeroed();
            i.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let b = CreateDIBSection(dc, &i, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            SelectObject(dc, b);
            SetTextColor(dc, 0xFFFFFF);
            SetBkColor(dc, 0);
            Text { dc, bits: bits as *mut u32, w, h, fonts: Vec::new(), lut: (0..=255 * F * F).map(|i| (i as f32 / (255 * F * F) as f32).powf(0.8)).collect() }
        }
    }

    fn font(&mut self, px: i32, weight: i32) {
        let f = match self.fonts.iter().find(|f| f.0 == (px, weight)) {
            Some(f) => f.1,
            None => {
                let f = unsafe {
                    CreateFontW(-px * F, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_TT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, ANTIALIASED_QUALITY as u32, 0, wide("Segoe UI").as_ptr())
                };
                self.fonts.push(((px, weight), f));
                f
            }
        };
        unsafe { SelectObject(self.dc, f) };
    }

    pub fn width(&mut self, s: &str, px: i32, weight: i32) -> i32 {
        self.font(px, weight);
        let t: Vec<u16> = s.encode_utf16().collect();
        let mut z = SIZE { cx: 0, cy: 0 };
        unsafe { GetTextExtentPoint32W(self.dc, t.as_ptr(), t.len() as i32, &mut z) };
        (z.cx + F / 2) / F
    }

    /// Shorten a text so that it fits.
    pub fn fit(&mut self, s: &str, px: i32, weight: i32, max: i32) -> String {
        if self.width(s, px, weight) <= max {
            return s.to_string();
        }
        let mut c: Vec<char> = s.chars().collect();
        while !c.is_empty() {
            c.pop();
            let t = format!("{}\u{2026}", c.iter().collect::<String>().trim_end());
            if self.width(&t, px, weight) <= max {
                return t;
            }
        }
        String::new()
    }

    /// Break a text into lines.
    pub fn wrap(&mut self, s: &str, px: i32, weight: i32, max: i32) -> Vec<String> {
        let mut o: Vec<String> = Vec::new();
        for w in s.split(' ') {
            match o.last_mut() {
                Some(l) if self.width(&format!("{l} {w}"), px, weight) <= max => {
                    l.push(' ');
                    l.push_str(w);
                }
                _ => o.push(w.to_string()),
            }
        }
        o
    }

    /// Draw a line of text; `y` is its middle. Returns where the text ends.
    pub fn draw(&mut self, c: &mut Canvas, x: i32, y: i32, s: &str, px: i32, weight: i32, color: Color) -> i32 {
        let w = self.width(s, px, weight).min(self.w / F - 4);
        let t: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let mut m: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(self.dc, &mut m);
            let h = m.tmHeight.min(self.h);
            let b = std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize);
            for l in b.chunks_exact_mut(self.w as usize).take(h as usize) {
                l[..((w + 4) * F) as usize].fill(0);
            }
            ExtTextOutW(self.dc, 2 * F, 0, 0, null(), t.as_ptr(), t.len() as u32, null());
            GdiFlush();
            // middle of the small letters' height, not of the whole line
            let up = (m.tmAscent + F / 2) / F;
            let top = y - up + (px as f32 * 0.36).round() as i32;
            // start so that the letters stand on a pixel edge
            let skip = m.tmAscent - up * F;
            let mut sum = vec![0i32; (w + 4) as usize];
            for j in 0..h / F {
                sum.fill(0);
                for q in 0..F {
                    let sy = j * F + q + skip;
                    if sy >= 0 && sy < h {
                        let l = &b[(sy * self.w) as usize..][..((w + 4) * F) as usize];
                        for (o, p) in sum.iter_mut().zip(l.chunks_exact(F as usize)) {
                            *o += p.iter().map(|v| (v & 255) as i32).sum::<i32>();
                        }
                    }
                }
                for (i, &v) in sum.iter().enumerate() {
                    if v > 0 {
                        c.mix(x + i as i32 - 2, top + j, color, self.lut[v as usize]);
                    }
                }
            }
        }
        x + w
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            for f in &self.fonts {
                DeleteObject(f.1);
            }
        }
    }
}
