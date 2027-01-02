//! One picture of the screen in, everything the program needs to know out.
use crate::img::Img;
use crate::listread::{self, Ink, ListRead};
use crate::mapicon::MapIcons;
use crate::outline;
use crate::reader::{self, Reader, Slot};
use crate::recipes::Table;
use crate::track::{bar_area, Area, Runes, Seen, View};
use std::time::Instant;

pub struct Eyes {
    reader: Reader,
    icons: MapIcons,
    ink: Ink,
}

#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub view: View,
    pub list: Option<ListRead>,
    /// nothing but black: the game does not let itself be read in this display mode
    pub black: bool,
    /// milliseconds: scaling, bars, map overlay, recipe list
    pub ms: [f64; 4],
    /// bars with a part that is covered or outside the screen
    pub unclear: usize,
    /// for the saved log of a reading
    pub notes: Vec<String>,
}

impl Default for Eyes {
    fn default() -> Self {
        Self::new()
    }
}

impl Eyes {
    pub fn new() -> Eyes {
        Eyes { reader: Reader::new(), icons: MapIcons::new(), ink: Ink::new() }
    }

    /// `m` is the whole picture of the game at its real size. `own` is the place of the strip in it, which was painted over.
    pub fn look(&self, m: &Img, t: &Table, own: Option<[i32; 4]>) -> Scan {
        let mut o = Scan::default();
        // black except for a small part: our own strip and other overlays are in the picture too
        let step = (m.l.len() / 4099).max(1);
        let lit = m.l.iter().step_by(step).filter(|&&v| v >= 3.0).count();
        o.black = lit * 20 < m.l.len() / step;
        if o.black {
            return o;
        }
        let mut s = Instant::now();
        let mut lap = || {
            let d = s.elapsed().as_secs_f64() * 1e3;
            s = Instant::now();
            d
        };
        let small = m.to_height(1080);
        let big;
        let big = if m.h == 1440 {
            m
        } else {
            big = m.to_height(1440);
            &big
        };
        o.ms[0] = lap();
        let bars = self.reader.read(&small);
        o.ms[1] = lap();
        let half = big.w as f64 / 2.0;
        o.view.half_w = half;
        o.view.icons = self.icons.find(big, 0.25).into_iter().map(|i| (i.0 - half, i.1, i.2)).collect();
        o.ms[2] = lap();
        o.list = listread::read(big, &self.ink, t);
        o.ms[3] = lap();
        if o.list.is_some() {
            let p = listread::PANEL;
            o.view.covered.push((p.0 - half, p.1, p.2 - half, p.3));
        }
        if let Some(a) = own {
            let f = |v: i32| v as f64 * 1440.0 / m.h as f64;
            o.view.covered.push((f(a[0]) - half, f(a[1]), f(a[2]) - half, f(a[3])));
        }
        const K: f64 = 4.0 / 3.0;
        let _ = lap();
        let areas: Vec<Area> = bars.iter().map(|b| bar_area(b.cx * K - small.w as f64 / 2.0 * K, b.cy * K, b.slots.len())).chain(o.view.covered.iter().copied()).collect();
        o.view.outline = outline::find(big, &areas);
        o.ms[2] += lap();
        for b in bars {
            let filled = !b.slots.contains(&Slot::Empty);
            let runes: Vec<u8> = b.slots.iter().filter_map(|s| if let Slot::Rune(r) = s { Some(*r) } else { None }).collect();
            // a filled bar is complete if it is a real recipe or if the buttons at both ends are visible
            let real = filled && runes.len() == b.slots.len() && t.find(&runes).is_some();
            // an end of the bar is covered by a window: there may be more slots below it
            let (x, y, side) = (b.cx * K - small.w as f64 / 2.0 * K, b.cy * K, (b.slots.len() as f64 / 2.0 + 0.35) * reader::SP * K);
            let hidden = o.view.covered.iter().any(|a| x + side > a.0 && x - side < a.2 && y + 34.0 > a.1 && y - 34.0 < a.3);
            let cut = !real && (b.cut || !b.ends && (filled || hidden));
            o.unclear += cut as usize;
            let names: Vec<&str> = b.slots.iter().map(|s| match s { Slot::Empty => "-", Slot::Unknown => "?", Slot::Rune(r) => t.rune[*r as usize] }).collect();
            o.notes.push(format!("bar {:.0},{:.0} {} crowns {:b} rerolled {:?}{} ({}, {})", b.cx * K, b.cy * K, names.join("/"), b.crowns, b.rerolled, if cut { " INCOMPLETE" } else { "" }, b.how, b.score.iter().map(|s| format!("{:.2}", s.0)).collect::<Vec<_>>().join(" ")));
            o.view.bars.push(Seen { x: b.cx * K - small.w as f64 / 2.0 * K, y: b.cy * K, runes: Runes { slots: b.slots, crowns: b.crowns, rerolled: b.rerolled }, cut });
        }
        o.notes.push(format!("map icons {}", o.view.icons.iter().map(|i| format!("({:.0},{:.0} {:.2})", i.0 + half, i.1, i.2)).collect::<Vec<_>>().join(" ")));
        o.notes.push(format!("map outline {} cells", o.view.outline.len()));
        if let Some(l) = &o.list {
            o.notes.push(format!("recipe list: first rune {:?}, crowns {:b}", l.pre.map(|p| (p.0 + 1, t.rune[p.1 as usize])), l.crowns));
            o.notes.extend(l.rows.iter().map(|r| format!("  y {:.0} {} ({:.2} +{:.2})", r.y, t.list[r.recipe].name, r.score, r.lead)));
        }
        o
    }
}
