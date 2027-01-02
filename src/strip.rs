//! Draws the strip, the small labels and the program's own window. Gives back where the buttons are.
use crate::app::{App, Tag, Tone};
use crate::draw::{app_icon, rune_pictures, Canvas, Color, Picture, Text};
use crate::plan::{gain, runes_of, Row, State};
use crate::reader::Slot;
use crate::recipes::NO_GROUP;

const BACK: Color = (0x17, 0x18, 0x1C);
const EDGE: Color = (0x44, 0x44, 0x44);
const LINE: Color = (0x2C, 0x2C, 0x2C);
const WHITE: Color = (0xEF, 0xEF, 0xEF);
const GREY: Color = (0xB3, 0xB3, 0xB3);
const DIM: Color = (0x87, 0x87, 0x87);
const GOLD: Color = (0xFA, 0xC7, 0x75);
const GOLD_BACK: Color = (0x41, 0x24, 0x02);
const BLUE: Color = (0x85, 0xB7, 0xEB);
const PURPLE: Color = (0xAF, 0xA9, 0xEC);
const ORANGE: Color = (0xF5, 0xA2, 0x5D);
const BUTTON: Color = (0x2B, 0x2D, 0x34);
const GREEN: Color = (0x7C, 0xC4, 0x8A);

const NORMAL: i32 = 400;
const BOLD: i32 = 600;

/// Something that can be clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Drag,
    Undo,
    New,
    Settings,
    HowTo,
    Exit,
    /// details of a Remnant
    Open(usize),
    Skip(usize),
    Last(usize),
    Back,
    Forget,
    Auto,
    Slot(usize),
    Crown(usize),
    Rune(u8),
    Pick(usize),
    Star(usize),
    Page(i32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Detail {
    pub place: usize,
    pub page: usize,
    pub slot: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Look {
    pub clickable: bool,
    pub detail: Option<Detail>,
    /// names of the keys: read, show, click
    pub keys: [String; 3],
}

pub struct Drawn {
    pub canvas: Canvas,
    /// left, top, right, bottom
    pub hits: Vec<([i32; 4], Hit)>,
}

pub struct Painter {
    text: Text,
    icons: Vec<Picture>,
    /// pixels per point
    u: f32,
}

/// The part of the strip that is being drawn.
struct Page {
    c: Canvas,
    hits: Vec<([i32; 4], Hit)>,
    y: i32,
}

type Piece = (String, Color);

impl Painter {
    pub fn new(u: f32) -> Painter {
        Painter { text: Text::new(), icons: rune_pictures((28.0 * u).round() as i32), u }
    }

    /// Without the rune pictures, for the program's window.
    pub fn plain(u: f32) -> Painter {
        Painter { text: Text::new(), icons: Vec::new(), u }
    }

    fn s(&self, v: f32) -> i32 {
        (v * self.u).round() as i32
    }

    /// Colour of a rune on a bar: nearly as in the game.
    fn color(app: &App, r: u8) -> Color {
        if app.table.rune[r as usize] == "Opulent" {
            GOLD
        } else if app.table.rare[r as usize] {
            PURPLE
        } else {
            BLUE
        }
    }

    /// Colour for what a rune is worth: gold = one of the two best groups, purple = another group, blue = not named.
    fn worth(app: &App, r: u8) -> Color {
        match app.table.group[r as usize] {
            0 | 1 => GOLD,
            NO_GROUP => BLUE,
            _ => PURPLE,
        }
    }

    /// Best runes first.
    fn by_worth(app: &App, runes: &[u8]) -> Vec<u8> {
        let mut o = runes.to_vec();
        o.sort_by_key(|&r| (app.table.group[r as usize], r));
        o
    }

    fn pieces(&mut self, p: &mut Page, x: i32, y: i32, l: &[Piece], px: f32, max: i32) -> i32 {
        let px = self.s(px);
        let mut at = x;
        for (t, c) in l {
            let t = self.text.fit(t, px, NORMAL, x + max - at);
            at = self.text.draw(&mut p.c, at, y, &t, px, NORMAL, *c);
        }
        at
    }

    fn rune_list(app: &App, runes: &[u8]) -> Vec<Piece> {
        let mut o = Vec::new();
        for (i, r) in Self::by_worth(app, runes).into_iter().enumerate() {
            if i > 0 {
                o.push((" + ".into(), DIM));
            }
            o.push((app.table.rune[r as usize].into(), Self::worth(app, r)));
        }
        o
    }

    /// The best runes of the last Remnant by name, as many as fit in one line, and how many more there are.
    fn best_runes(&mut self, app: &App, px: i32, max: i32) -> Vec<Piece> {
        let all = Self::by_worth(app, &runes_of(app.plan.runes));
        let named = all.iter().take_while(|&&r| app.table.group[r as usize] != NO_GROUP).count();
        for n in (1..=named).rev() {
            let mut l: Vec<Piece> = Vec::new();
            for &r in &all[..n] {
                if !l.is_empty() {
                    l.push((" \u{00B7} ".into(), DIM));
                }
                l.push((app.table.rune[r as usize].into(), Self::worth(app, r)));
            }
            if all.len() > n {
                l.push((format!("  + {} more", all.len() - n), GREY));
            }
            if l.iter().map(|p| self.text.width(&p.0, px, NORMAL)).sum::<i32>() <= max {
                return l;
            }
        }
        Vec::new()
    }

    /// The bar as dots: the rune it came with is filled, gold marks stand over crowned slots.
    fn dots(&mut self, p: &mut Page, app: &App, x: i32, y: i32, r: &Row, pitch: f32) {
        let u = self.u;
        for (i, s) in r.slots.iter().enumerate() {
            let (cx, cy) = (x as f32 + (i as f32 + 0.5) * pitch * u, y as f32 + 1.5 * u);
            if r.crowns >> i & 1 == 1 {
                p.c.rect(cx - 4.0 * u, cy - 9.0 * u, 8.0 * u, 2.5 * u, 1.0 * u, GOLD, 1.0);
            }
            match s {
                Slot::Rune(k) if r.state == State::Open => p.c.disc(cx, cy, 4.3 * u, Self::color(app, *k)),
                Slot::Rune(_) => p.c.disc(cx, cy, 3.2 * u, DIM),
                _ => p.c.ring(cx, cy, 4.3 * u, 1.2 * u, DIM),
            }
        }
    }

    fn button(&mut self, p: &mut Page, x: i32, y: i32, text: &str, on: bool, hit: Hit) -> i32 {
        let px = self.s(13.0);
        let w = self.text.width(text, px, NORMAL) + self.s(16.0);
        let h = self.s(22.0);
        let u = self.u;
        p.c.frame(x as f32, (y - h / 2) as f32, w as f32, h as f32, 5.0 * u, 1.0 * u, if on { GOLD } else { EDGE }, BUTTON, 1.0);
        self.text.draw(&mut p.c, x + self.s(8.0), y, text, px, NORMAL, if on { GOLD } else { WHITE });
        p.hits.push(([x, y - h / 2, x + w, y + h / 2], hit));
        x + w + self.s(6.0)
    }

    fn header(&mut self, p: &mut Page, app: &App, look: &Look, w: i32) {
        let top = p.y;
        let pad = self.s(10.0);
        let (tone, msg) = &app.message;
        let color = if *tone == Tone::Problem { ORANGE } else { GREY };
        let small = self.s(13.0);
        if app.plan.rows.is_empty() {
            let title = "Rune Planner";
            self.text.draw(&mut p.c, pad, p.y + self.s(18.0), title, self.s(16.0), BOLD, WHITE);
            p.y += self.s(36.0);
            let hint = format!("{} reads the Remnants on the screen", look.keys[0]);
            let msg = if msg.is_empty() { hint } else { msg.clone() };
            for l in self.text.wrap(&msg, small, NORMAL, w - 2 * pad) {
                self.text.draw(&mut p.c, pad, p.y, &l, small, NORMAL, color);
                p.y += self.s(18.0);
            }
            let keys = format!("{} read  \u{00B7}  {} hide  \u{00B7}  {} click", look.keys[0], look.keys[1], look.keys[2]);
            self.text.draw(&mut p.c, pad, p.y + self.s(3.0), &keys, small, NORMAL, DIM);
            p.y += self.s(18.0);
        } else {
            let n = app.plan.total.to_string();
            let x = self.text.draw(&mut p.c, pad, p.y + self.s(24.0), &n, self.s(30.0), BOLD, WHITE) + self.s(10.0);
            self.text.draw(&mut p.c, x, p.y + self.s(15.0), "different runes on the last Remnant", small, NORMAL, WHITE);
            let mut y = p.y + self.s(33.0);
            let best = self.best_runes(app, small, w - x - pad);
            if !best.is_empty() {
                self.pieces(p, x, y, &best, 13.0, w - x - pad + 2);
                y += self.s(18.0);
            }
            for l in self.text.wrap(msg, small, NORMAL, w - x - pad) {
                self.text.draw(&mut p.c, x, y, &l, small, NORMAL, color);
                y += self.s(18.0);
            }
            p.y = (y - self.s(3.0)).max(p.y + self.s(48.0));
        }
        if look.clickable {
            p.hits.push(([0, top, w, p.y], Hit::Drag));
            let y = p.y + self.s(12.0);
            let mut x = pad;
            if app.can_undo() {
                x = self.button(p, x, y, "Undo", false, Hit::Undo);
            }
            x = self.button(p, x, y, "New list", false, Hit::New);
            self.button(p, x, y, "Settings", false, Hit::Settings);
            // far away from the others
            let bw = self.text.width("Exit", self.s(13.0), NORMAL) + self.s(16.0);
            self.button(p, w - pad - bw, y, "Exit", false, Hit::Exit);
            p.y += self.s(30.0);
        }
    }

    fn row(&mut self, p: &mut Page, app: &App, look: &Look, r: &Row, w: i32, pitch: f32, col: f32, big: bool) {
        let (pad, px, small) = (self.s(10.0), self.s(15.0), 13.0);
        let h = self.s(if big { 43.0 } else { 25.0 });
        let y = p.y;
        if r.last {
            p.c.rect(0.0, y as f32, w as f32, h as f32, 0.0, GOLD_BACK, 1.0);
        } else {
            p.c.rect(0.0, y as f32, w as f32, self.u.max(1.0).floor(), 0.0, LINE, 1.0);
        }
        let mid = y + h / 2;
        let no = r.no.to_string();
        let nw = self.text.width(&no, px, BOLD);
        let dim = r.skip || r.state == State::Done && !r.last;
        self.text.draw(&mut p.c, pad + self.s(18.0) - nw, mid, &no, px, BOLD, if r.last { GOLD } else if dim { DIM } else { WHITE });
        let x0 = pad + self.s(26.0);
        self.dots(p, app, x0, mid, r, pitch);
        let x = x0 + self.s(col) + self.s(10.0);
        let mut right = w - self.s(8.0);
        if look.clickable {
            p.hits.push(([0, y, w, y + h], Hit::Open(r.place)));
            right = w - self.s(108.0);
            let x = self.button(p, right + self.s(4.0), mid, "Last", app.dig.force_last == Some(r.place), Hit::Last(r.place));
            self.button(p, x, mid, "Skip", r.skip, Hit::Skip(r.place));
        }
        let max = right - x;
        // what it does for the last Remnant
        let mut sub: Vec<Piece> = Vec::new();
        if r.last {
            let own = r.planned.iter().filter(|s| matches!(s, Slot::Rune(_))).count();
            sub.push((format!("\u{2605} goes last, {own} own runes"), GOLD));
        } else if r.skip {
            sub.push(("skipped".into(), DIM));
        } else if !r.adds.is_empty() {
            sub.push((if r.state == State::Done { "passes " } else { "adds " }.into(), GREY));
            sub.extend(Self::rune_list(app, &r.adds));
        } else if r.state == State::Done {
            sub.push(("adds nothing new".into(), DIM));
        } else {
            sub.push(("adds nothing: reroll or skip".into(), GREY));
        }
        if r.replaced && !r.last {
            sub.push(("  \u{00B7} rerolled".into(), DIM));
        }
        if !big {
            if let (State::Open, Some(k), false) = (r.state, r.pick, r.skip) {
                // one line: the name, and a dot for every rune it adds
                let dots = r.adds.len() as i32 * self.s(11.0);
                let name = self.text.fit(&app.table.list[k].name, px, NORMAL, max - dots - self.s(6.0));
                self.text.draw(&mut p.c, x, mid, &name, px, NORMAL, if r.last { GOLD } else { WHITE });
                for (i, a) in Self::by_worth(app, &r.adds).into_iter().enumerate() {
                    p.c.disc((right - dots) as f32 + (i as f32 * 11.0 + 5.5) * self.u, mid as f32 + 1.5 * self.u, 4.3 * self.u, Self::worth(app, a));
                }
            } else {
                self.pieces(p, x, mid, &sub, small, max);
            }
        } else {
            let (a, b) = (y + self.s(14.0), y + self.s(31.0));
            let name = match (r.state, r.pick) {
                (State::Open, Some(k)) if !r.skip => app.table.list[k].name.clone(),
                (State::Unclear, _) => format!("Not clear: press {} again", look.keys[0]),
                (_, Some(k)) => app.table.list[k].name.clone(),
                _ => String::new(),
            };
            let tag = if r.locked { "locked" } else if r.pick.is_some_and(|k| app.book.always[k]) && r.state == State::Open { "always" } else { "" };
            let tw = if tag.is_empty() { 0 } else { self.text.width(tag, self.s(12.0), NORMAL) + self.s(6.0) };
            // long names: normal weight, then a little smaller, then cut
            let mut style = (px, if r.last { BOLD } else { NORMAL });
            for s in [(px, NORMAL), (self.s(14.0), NORMAL), (self.s(13.0), NORMAL)] {
                if self.text.width(&name, style.0, style.1) > max - tw {
                    style = s;
                }
            }
            let name = self.text.fit(&name, style.0, style.1, max - tw);
            let nx = self.text.draw(&mut p.c, x, a, &name, style.0, style.1, if r.skip { DIM } else { WHITE });
            if !tag.is_empty() {
                self.text.draw(&mut p.c, nx + self.s(6.0), a, tag, self.s(12.0), NORMAL, BLUE);
            }
            if r.state == State::Open && r.list_row > 0 && !r.skip {
                sub.insert(0, (format!("row {}  \u{00B7}  ", r.list_row), GREY));
            }
            if r.state != State::Unclear {
                self.pieces(p, x, if name.is_empty() { mid } else { b }, &sub, small, max);
            }
        }
        p.y += h;
    }

    fn details(&mut self, p: &mut Page, app: &App, d: &Detail, w: i32) {
        let pad = self.s(10.0);
        let Some(r) = app.plan.rows.iter().find(|r| r.place == d.place) else { return };
        let y = p.y + self.s(16.0);
        let x = self.button(p, pad, y, "\u{2190} Back", false, Hit::Back);
        self.text.draw(&mut p.c, x + self.s(6.0), y, &format!("Remnant {}", r.no), self.s(15.0), BOLD, WHITE);
        let bw = self.text.width("Remove", self.s(13.0), NORMAL) + self.s(16.0);
        self.button(p, w - pad - bw, y, "Remove", false, Hit::Forget);
        p.y += self.s(32.0);
        // the bar with pictures
        let step = self.s(34.0).min((w - 2 * pad) / r.slots.len().max(1) as i32);
        let size = self.icons[0].w;
        for (i, s) in r.slots.iter().enumerate() {
            let cx = pad + step * i as i32 + step / 2;
            let on = r.crowns >> i & 1 == 1;
            let top = p.y + self.s(6.0);
            p.c.rect(cx as f32 - 8.0 * self.u, top as f32, 16.0 * self.u, 4.0 * self.u, 2.0 * self.u, if on { GOLD } else { LINE }, 1.0);
            p.hits.push(([cx - step / 2, p.y, cx + step / 2, p.y + self.s(16.0)], Hit::Crown(i)));
            let t = p.y + self.s(16.0);
            if d.slot == Some(i) {
                p.c.frame((cx - step / 2) as f32, t as f32, step as f32, step as f32, 5.0 * self.u, 1.5 * self.u, BLUE, BUTTON, 1.0);
            }
            match s {
                Slot::Rune(k) => p.c.picture(&self.icons[*k as usize], cx - size / 2, t + (step - size) / 2, 1.0),
                _ => p.c.ring(cx as f32, (t + step / 2) as f32, size as f32 / 2.0 - 2.0, 1.2 * self.u, DIM),
            }
            p.hits.push(([cx - step / 2, t, cx + step / 2, t + step], Hit::Slot(i)));
        }
        p.y += self.s(18.0) + step;
        let small = self.s(13.0);
        if d.slot.is_some() {
            self.text.draw(&mut p.c, pad, p.y + self.s(9.0), "Which rune is it really?", small, NORMAL, GREY);
            p.y += self.s(20.0);
            let n = ((w - 2 * pad) / self.s(33.0)).max(1);
            for k in 0..self.icons.len() as i32 {
                let (x, y) = (pad + k % n * self.s(33.0), p.y + k / n * self.s(33.0));
                p.c.picture(&self.icons[k as usize], x + self.s(2.0), y + self.s(2.0), 1.0);
                p.hits.push(([x, y, x + self.s(33.0), y + self.s(33.0)], Hit::Rune(k as u8)));
            }
            p.y += self.icons.len().div_ceil(n as usize) as i32 * self.s(33.0) + self.s(4.0);
            return;
        }
        self.text.draw(&mut p.c, pad, p.y + self.s(9.0), "Misread? Click the rune, or above it for the crown.", small, NORMAL, DIM);
        p.y += self.s(22.0);
        if r.state == State::Done {
            return;
        }
        let Some(runes) = app.dig.tracker.places[d.place].runes.as_ref() else { return };
        let offers = app.book.offers(&app.table, runes);
        const ROWS: usize = 14;
        let wish = app.dig.wishes[d.place].lock;
        let y = p.y + self.s(12.0);
        let x = self.button(p, pad, y, "Automatic", wish.is_none(), Hit::Auto);
        self.text.draw(&mut p.c, x + self.s(4.0), y, "or click a reward   \u{2605} = always take", small, NORMAL, GREY);
        p.y += self.s(28.0);
        let first = (d.page * ROWS).min(offers.len().saturating_sub(1) / ROWS * ROWS);
        for (i, &k) in offers.iter().enumerate().skip(first).take(ROWS) {
            let (y, h) = (p.y, self.s(24.0));
            let mid = y + h / 2;
            if r.pick == Some(k) {
                p.c.rect(0.0, y as f32, w as f32, h as f32, 0.0, BUTTON, 1.0);
            }
            p.hits.push(([0, y, w - self.s(34.0), y + h], Hit::Pick(k)));
            p.hits.push(([w - self.s(34.0), y, w, y + h], Hit::Star(k)));
            let no = (1 + offers[..i].iter().map(|&o| app.table.rows(o)).sum::<usize>()).to_string();
            let nw = self.text.width(&no, small, NORMAL);
            self.text.draw(&mut p.c, pad + self.s(18.0) - nw, mid, &no, small, NORMAL, DIM);
            let adds = runes_of(gain(&app.table, &app.plan, r, k));
            let list = Self::rune_list(app, &adds);
            let lw: i32 = list.iter().map(|l| self.text.width(&l.0, small, NORMAL)).sum();
            let right = w - self.s(38.0);
            let x = pad + self.s(26.0);
            let name = self.text.fit(&app.table.list[k].name, self.s(14.0), NORMAL, right - lw - self.s(10.0) - x);
            let lock = wish == Some(k);
            self.text.draw(&mut p.c, x, mid, &name, self.s(14.0), if lock { BOLD } else { NORMAL }, if lock { GOLD } else { WHITE });
            self.pieces(p, right - lw, mid, &list, 13.0, lw + 2);
            self.text.draw(&mut p.c, w - self.s(27.0), mid, if app.book.always[k] { "\u{2605}" } else { "\u{2606}" }, self.s(16.0), NORMAL, if app.book.always[k] { GOLD } else { DIM });
            p.y += h;
        }
        if offers.len() > ROWS {
            let y = p.y + self.s(14.0);
            let mut x = pad;
            if first > 0 {
                x = self.button(p, x, y, "\u{2191} Previous", false, Hit::Page(-1));
            }
            if first + ROWS < offers.len() {
                self.button(p, x, y, "Next \u{2193}", false, Hit::Page(1));
            }
            p.y += self.s(28.0);
        }
    }

    pub fn strip(&mut self, app: &App, look: &Look) -> Drawn {
        let w = self.s(if look.clickable { 440.0 } else { 340.0 });
        let mut p = Page { c: Canvas::new(w, self.s(1500.0)), hits: Vec::new(), y: self.s(2.0) };
        self.header(&mut p, app, look, w);
        if let Some(d) = look.detail.filter(|_| look.clickable) {
            self.details(&mut p, app, &d, w);
        } else {
            let rows = &app.plan.rows;
            // Remnants that still need a choice get two lines; when there are many, only those that were just on the screen
            let todo = rows.iter().filter(|r| r.state != State::Done && !r.skip).count();
            let big = |r: &Row| look.clickable || r.last || r.state == State::Unclear || r.state == State::Open && !r.skip && (todo <= 7 || app.in_view.contains(&r.place));
            let most = rows.iter().map(|r| r.slots.len()).max().unwrap_or(0) as f32;
            let pitch = if most > 7.0 { 10.0 } else { 11.0 };
            for r in rows.iter().filter(|r| !r.last).chain(rows.iter().filter(|r| r.last)) {
                self.row(&mut p, app, look, r, w, pitch, most * pitch, big(r));
            }
        }
        let h = p.y + if app.plan.last.is_some() && look.detail.is_none() { self.s(1.0) } else { self.s(8.0) };
        // background and frame under the finished page
        let mut c = Canvas::new(w, h);
        let u = self.u;
        c.rect(0.0, 0.0, w as f32, h as f32, 8.0 * u, BACK, 1.0);
        c.cover(&p.c);
        c.outline(8.0 * u, 1.0 * u, if look.clickable { BLUE } else { EDGE });
        // the last hit that contains a point wins, so small buttons come after the rows they sit in
        Drawn { canvas: c, hits: p.hits }
    }

    /// The program's own window. `focus` = the button that the Enter key would press.
    pub fn window(&mut self, look: &Look, game: bool, focus: Option<usize>) -> Drawn {
        let (w, u) = (self.s(440.0), self.u);
        let (pad, small, normal) = (self.s(22.0), self.s(13.0), self.s(14.0));
        let mut p = Page { c: Canvas::new(w, self.s(600.0)), hits: Vec::new(), y: self.s(22.0) };
        p.c.rect(0.0, 0.0, w as f32, 600.0 * u, 0.0, BACK, 1.0);
        let icon = app_icon(self.s(44.0));
        for (k, px) in icon.px.iter().enumerate().filter(|(_, px)| px[3] > 0) {
            let (x, y) = (pad + k as i32 % icon.w, p.y + k as i32 / icon.w);
            let o = &mut p.c.px[(y * w + x) as usize];
            *o = std::array::from_fn(|i| (px[i] as u32 + o[i] as u32 * (255 - px[3] as u32) / 255).min(255) as u8);
        }
        let x = pad + icon.w + self.s(14.0);
        let n = self.text.draw(&mut p.c, x, p.y + self.s(11.0), "Rune Planner", self.s(20.0), BOLD, WHITE);
        self.text.draw(&mut p.c, n + self.s(8.0), p.y + self.s(13.0), env!("CARGO_PKG_VERSION"), small, NORMAL, DIM);
        let y = p.y + self.s(35.0);
        p.c.disc(x as f32 + 5.0 * u, y as f32 + 1.5 * u, 4.5 * u, if game { GREEN } else { DIM });
        let t = if game { "Path of Exile 2 is running" } else { "Waiting for Path of Exile 2" };
        self.text.draw(&mut p.c, x + self.s(17.0), y, t, normal, NORMAL, if game { WHITE } else { GREY });
        p.y += self.s(66.0);
        for (k, what) in look.keys.iter().zip(["read the Remnants on the screen", "hide or show the strip", "hold it to use the buttons on the strip"]) {
            let kw = self.text.width(k, normal, BOLD) + self.s(16.0);
            p.c.frame(pad as f32, p.y as f32, kw.max(self.s(44.0)) as f32, 24.0 * u, 5.0 * u, 1.0 * u, EDGE, BUTTON, 1.0);
            self.text.draw(&mut p.c, pad + (kw.max(self.s(44.0)) - kw) / 2 + self.s(8.0), p.y + self.s(12.0), k, normal, BOLD, GOLD);
            self.text.draw(&mut p.c, pad + kw.max(self.s(44.0)) + self.s(12.0), p.y + self.s(12.0), what, normal, NORMAL, WHITE);
            p.y += self.s(31.0);
        }
        p.y += self.s(11.0);
        let (mut x, h) = (pad, self.s(32.0));
        for (i, (t, hit)) in [("How to use", Hit::HowTo), ("Settings", Hit::Settings), ("Exit", Hit::Exit)].into_iter().enumerate() {
            let bw = self.text.width(t, normal, NORMAL) + self.s(32.0);
            if hit == Hit::Exit {
                x = w - pad - bw;
            }
            let on = focus == Some(i);
            p.c.frame(x as f32, p.y as f32, bw as f32, h as f32, 6.0 * u, if on { 2.0 } else { 1.0 } * u, if on { BLUE } else { EDGE }, BUTTON, 1.0);
            self.text.draw(&mut p.c, x + self.s(16.0), p.y + h / 2, t, normal, NORMAL, WHITE);
            p.hits.push(([x, p.y, x + bw, p.y + h], hit));
            x += bw + self.s(8.0);
        }
        p.y += h + self.s(22.0);
        for (t, c) in [("You can minimize this window. Closing it ends the program.", GREY), ("This product isn't affiliated with or endorsed by Grinding Gear Games in any way.", DIM)] {
            for l in self.text.wrap(t, small, NORMAL, w - 2 * pad) {
                self.text.draw(&mut p.c, pad, p.y, &l, small, NORMAL, c);
                p.y += self.s(18.0);
            }
            p.y += self.s(5.0);
        }
        let mut c = Canvas::new(w, p.y + self.s(6.0));
        let n = c.px.len();
        c.px.copy_from_slice(&p.c.px[..n]);
        Drawn { canvas: c, hits: p.hits }
    }

    /// A label on the game: picture and its left top corner.
    pub fn tag(&mut self, t: &Tag) -> (Canvas, i32, i32) {
        let u = self.u;
        match t {
            Tag::Bar { x, y, text, last, todo } => {
                let (no, rest) = text.split_once(' ').unwrap_or((text, ""));
                let (px, pad) = (self.s(15.0), self.s(8.0));
                let (a, b) = (self.text.width(no, px, BOLD), self.text.width(rest.trim(), px, NORMAL));
                let (w, h) = (a + b + 2 * pad + self.s(7.0), self.s(26.0));
                let mut c = Canvas::new(w, h);
                let (edge, back) = if *last { (GOLD, GOLD_BACK) } else if *todo { (BLUE, BACK) } else { (EDGE, BACK) };
                c.frame(0.0, 0.0, w as f32, h as f32, 6.0 * u, 1.0 * u, edge, back, 1.0);
                let n = self.text.draw(&mut c, pad, h / 2, no, px, BOLD, edge_text(*last, *todo));
                self.text.draw(&mut c, n + self.s(7.0), h / 2, rest.trim(), px, NORMAL, if *todo || *last { WHITE } else { GREY });
                (c, *x as i32 - w / 2, *y as i32 + self.s(36.0))
            }
            Tag::Icon { x, y, text, last } => {
                let d = self.s(18.0);
                let mut c = Canvas::new(d, d);
                let r = d as f32 / 2.0;
                c.disc(r, r, r, if *last { GOLD } else { BACK });
                if !*last {
                    c.ring(r, r, r, 1.0 * u, BLUE);
                }
                let px = self.s(12.0);
                let w = self.text.width(text, px, BOLD);
                self.text.draw(&mut c, (d - w + 1) / 2, d / 2, text, px, BOLD, if *last { GOLD_BACK } else { WHITE });
                (c, *x as i32 + self.s(7.0), *y as i32 - self.s(24.0))
            }
            Tag::Row { x, y, text } => {
                let (px, pad) = (self.s(15.0), self.s(8.0));
                let (w, h) = (self.text.width(text, px, BOLD) + 2 * pad, self.s(28.0));
                let mut c = Canvas::new(w, h);
                c.frame(0.0, 0.0, w as f32, h as f32, 6.0 * u, 1.0 * u, GOLD, GOLD_BACK, 1.0);
                self.text.draw(&mut c, pad, h / 2, text, px, BOLD, GOLD);
                (c, *x as i32, *y as i32 - h / 2)
            }
        }
    }
}

fn edge_text(last: bool, todo: bool) -> Color {
    if last {
        GOLD
    } else if todo {
        BLUE
    } else {
        DIM
    }
}
