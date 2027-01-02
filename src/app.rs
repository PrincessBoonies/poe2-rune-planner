//! What a key press does. No windows in here, so that all of it can be tested with saved pictures.
use crate::plan::{self, Book, Dig, Plan, State, Wish};
use crate::reader::Slot;
use crate::recipes::Table;
use crate::scan::Scan;
use crate::track::{Linked, PLAYER_Y};
use std::collections::HashMap;

/// A small label that is shown on the game for a few seconds. Places are real screen pixels inside the game's picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    /// beside a bar: middle of the bar, distance from it, text, goes last, needs an action
    Bar { x: f64, y: f64, text: String, last: bool, todo: bool },
    /// beside a map icon
    Icon { x: f64, y: f64, text: String, last: bool },
    /// beside a row of the recipe list
    Row { x: f64, y: f64, text: String },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Good,
    Info,
    Problem,
}

/// (area, seed) from the game's log; None = unknown
pub type MapKey = Option<(String, u32)>;

#[derive(Default)]
struct Undo {
    dig: Dig,
}

pub struct App {
    pub table: Table,
    pub book: Book,
    pub dig: Dig,
    pub plan: Plan,
    pub message: (Tone, String),
    key: MapKey,
    /// lists of maps that were left, to have them back when the player returns
    left: HashMap<(String, u32), Dig>,
    undo: Vec<Undo>,
    /// presses in a row that could not be matched
    pub refused: u32,
    /// the book changed and has to be saved
    pub learned: bool,
    /// Remnants that were on the screen at the last reading
    pub in_view: Vec<usize>,
    /// names of the keys, for messages
    pub read_key: String,
    pub click_key: String,
}

impl App {
    pub fn new(table: Table, book: Book) -> App {
        App { book, table, dig: Dig::default(), plan: Plan::default(), message: (Tone::Info, String::new()), key: None, left: HashMap::new(), undo: Vec::new(), refused: 0, learned: false, in_view: Vec::new(), read_key: "F6".into(), click_key: "F9".into() }
    }

    /// A fresh plan, after the player changed something.
    pub fn replan(&mut self) {
        self.dig.picks.clear();
        self.make_plan();
    }

    /// A plan that stays close to the one before.
    fn make_plan(&mut self) {
        self.plan = plan::make(&self.table, &self.book, &self.dig);
        self.dig.last = self.plan.last.map(|i| self.plan.rows[i].place);
        self.dig.picks = vec![None; self.dig.tracker.places.len()];
        for r in &self.plan.rows {
            self.dig.picks[r.place] = r.pick;
        }
    }

    fn remember(&mut self) {
        self.undo.push(Undo { dig: self.dig.clone() });
        if self.undo.len() > 30 {
            self.undo.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(u) = self.undo.pop() {
            self.dig = u.dig;
            self.refused = 0;
            self.replan();
            self.message = (Tone::Info, "Last step undone".into());
        }
    }

    pub fn clear(&mut self) {
        self.remember();
        self.dig = Dig::default();
        self.refused = 0;
        self.replan();
        self.message = (Tone::Info, "New list".into());
    }

    /// There are lists of other maps that may be needed again.
    pub fn has_left(&self) -> bool {
        !self.left.is_empty()
    }

    /// The player entered another map. Hideouts and towns do not count. Returns true if the list changed.
    pub fn enter(&mut self, key: MapKey) -> bool {
        let Some(k) = key else { return false };
        if k.1 <= 1 || self.key.as_ref() == Some(&k) {
            return false;
        }
        let old = std::mem::take(&mut self.dig);
        if let Some(o) = self.key.replace(k.clone()) {
            if old.tracker.read_count() > 0 {
                if self.left.len() > 20 {
                    self.left.clear();
                }
                self.left.insert(o, old);
            }
        } else if old.tracker.read_count() > 0 {
            // the map was not known before: the list belongs to this one
            self.dig = old;
            return false;
        }
        self.dig = self.left.remove(&k).unwrap_or_default();
        self.undo.clear();
        self.refused = 0;
        self.replan();
        self.message = (Tone::Info, String::new());
        true
    }

    pub fn wish(&mut self, place: usize, f: impl FnOnce(&mut Wish)) {
        self.remember();
        if let Some(w) = self.dig.wishes.get_mut(place) {
            f(w);
        }
        self.replan();
    }

    pub fn force_last(&mut self, place: Option<usize>) {
        self.remember();
        self.dig.force_last = place;
        // without a wish of the player the best one is chosen afresh
        self.dig.last = None;
        if let Some(w) = place.and_then(|p| self.dig.wishes.get_mut(p)) {
            w.skip = false;
        }
        self.replan();
    }

    /// Take one Remnant out of the list, for example after a misread.
    pub fn forget(&mut self, place: usize) {
        self.remember();
        self.dig.tracker.places[place].runes = None;
        self.dig.wishes[place] = Wish::default();
        if self.dig.force_last == Some(place) {
            self.dig.force_last = None;
        }
        self.replan();
    }

    /// The player corrects a misread slot.
    pub fn set_slot(&mut self, place: usize, slot: usize, s: Slot) {
        self.correct(place, |r| {
            if let Some(v) = r.slots.get_mut(slot) {
                *v = s;
            }
        });
    }

    fn correct(&mut self, place: usize, f: impl FnOnce(&mut crate::track::Runes)) {
        self.remember();
        if let Some(r) = self.dig.tracker.places[place].runes.as_mut() {
            let read = r.clone();
            f(r);
            let real = r.clone();
            self.dig.fix(read, real);
        }
        self.replan();
    }

    pub fn toggle_crown(&mut self, place: usize, slot: usize) {
        self.correct(place, |r| r.crowns ^= 1 << slot);
    }

    fn short(&self, k: usize) -> &str {
        &self.table.list[k].name
    }

    /// One press of the read key. `scale` = real screen pixels per 1440p pixel.
    pub fn read(&mut self, s: &Scan, scale: f64) -> Vec<Tag> {
        let mut tags = Vec::new();
        if s.black {
            self.message = (Tone::Problem, "The picture is black. Set the game to Windowed Fullscreen.".into());
            return tags;
        }
        if s.view.bars.is_empty() && s.list.is_none() {
            self.message = (Tone::Problem, "No Remnant bar on the screen".into());
            return tags;
        }
        self.remember();
        let before = (self.dig.tracker.read_count(), self.dig.tracker.parts());
        let mut linked = Linked::Yes { bars: vec![], shift: None };
        if !s.view.bars.is_empty() {
            let mut v = s.view.clone();
            for b in &mut v.bars {
                if let Some(r) = self.dig.fixed(&b.runes) {
                    b.runes = r;
                }
            }
            linked = self.dig.press(&v);
            if let Linked::Yes { bars, .. } = &linked {
                self.dig.complete(&self.table, &self.book, &v.bars, bars);
            }
        }
        // the player was asked about a rerolled Remnant and pressed the key again
        let answer = self.refused > 0 && s.view.bars.iter().any(|b| !b.cut && !b.runes.first());
        let (bars, shift) = match linked {
            Linked::Yes { bars, shift } => {
                self.refused = 0;
                (bars, shift)
            }
            Linked::Which => {
                self.undo.pop();
                self.refused += 1;
                let key = &self.read_key;
                let how = if s.view.map() || !self.dig.tracker.mapped() { format!("Press {key} again to add it as a new one.") } else { format!("Open the map (Tab) and press {key} again.") };
                self.message = (Tone::Problem, format!("Rerolled, but which Remnant is it? I cannot tell. {how}"));
                (vec![], None)
            }
        };
        let sure = self.refused == 0;
        if !bars.is_empty() {
            self.in_view = bars.iter().flatten().copied().collect();
        }
        if let Some(l) = &s.list {
            let own = plan::owners(&self.table, &self.book, &self.dig, l);
            let slots = own.iter().filter_map(|&i| self.dig.tracker.places[i].runes.as_ref()).map(|r| r.slots.len()).max();
            let longest = l.rows.iter().map(|r| self.table.list[r.recipe].runes.len()).max().unwrap_or(0);
            self.learned |= self.book.learn(&self.table, l, slots.unwrap_or(longest));
        }
        self.make_plan();
        if sure {
            let (read, known) = (self.dig.tracker.read_count(), self.dig.tracker.known_count());
            let new = read - before.0.min(read);
            self.message = if s.view.bars.is_empty() {
                (Tone::Info, "Recipe list read".into())
            } else if s.unclear > 0 && new == 0 && bars.iter().all(|b| b.is_none()) {
                (Tone::Problem, format!("The bar is partly covered. Move a little and press {} again.", self.read_key))
            } else if read < known {
                (Tone::Info, format!("{read} of {known} Remnants read"))
            } else {
                (Tone::Good, format!("All {read} Remnants read"))
            };
            if answer && new > 0 {
                let no = self.dig.tracker.places.iter().map(|p| p.no).max().unwrap_or(0);
                self.message = (Tone::Info, format!("Added as {no}. Did it have another number before? Hold {}, click that number, then Remove.", self.click_key));
            } else if !s.view.map() && new > 0 {
                self.message = (Tone::Info, "Read. With the map open (Tab) I also know which Remnant was rerolled.".into());
            } else if self.key.is_none() && self.dig.tracker.parts() > before.1.max(1) {
                self.message = (Tone::Info, format!("Added. Is this another map? Then hold {} and click New list.", self.click_key));
            }
        }
        if self.undo.last().is_some_and(|u| sure && u.dig.same(&self.dig)) {
            // nothing new: no step to take back
            self.undo.pop();
        }
        // labels on the game
        let half = s.view.half_w;
        for (b, l) in s.view.bars.iter().zip(&bars) {
            let Some(r) = l.and_then(|p| self.plan.rows.iter().find(|r| r.place == p)) else { continue };
            let text = match (r.state, r.pick, r.last) {
                _ if r.skip => format!("{}  skipped", r.no),
                (State::Open, Some(k), true) => format!("{}  LAST: {}", r.no, self.short(k)),
                (State::Open, Some(k), false) => format!("{}  {}", r.no, self.short(k)),
                (State::Done, _, true) => format!("{}  LAST", r.no),
                (State::Done, _, false) => format!("{}  done", r.no),
                (State::Unclear, ..) | (State::Open, None, _) => format!("{}  not clear", r.no),
            };
            tags.push(Tag::Bar { x: (b.x + half) * scale, y: b.y * scale, text, last: r.last, todo: r.state == State::Open && !r.skip });
        }
        if let Some(shift) = shift {
            for (i, p) in self.dig.tracker.places.iter().enumerate().filter(|(_, p)| self.dig.tracker.near(p)) {
                let (x, y) = (p.x + shift.0, p.y + shift.1);
                let row = self.plan.rows.iter().find(|r| r.place == i);
                let Some(r) = row.filter(|_| p.icon) else { continue };
                tags.push(Tag::Icon { x: (x + half) * scale, y: (y + PLAYER_Y) * scale, text: r.no.to_string(), last: r.last });
            }
        }
        if let Some(l) = &s.list {
            let own = plan::owners(&self.table, &self.book, &self.dig, l);
            let mut low = None;
            for i in &own {
                let Some(r) = self.plan.rows.iter().find(|r| r.place == *i) else { continue };
                let Some(k) = r.pick else { continue };
                match l.rows.iter().find(|x| x.recipe == k) {
                    Some(x) => tags.push(Tag::Row { x: 790.0 * scale, y: x.y * scale, text: format!("\u{25C4} pick this on {}", r.no) }),
                    None => low = Some((r.no, k, r.list_row)),
                }
            }
            if let (Some((no, k, row)), true) = (low, tags.iter().all(|t| !matches!(t, Tag::Row { .. }))) {
                tags.push(Tag::Row { x: 790.0 * scale, y: 900.0 * scale, text: format!("{no}: scroll to {} (row {row})", self.short(k)) });
            }
        }
        tags
    }
}
