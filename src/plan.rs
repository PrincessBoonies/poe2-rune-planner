//! Turns the list of Remnants into advice: what to pick on each, what adds nothing, which one goes last.
use crate::listread::ListRead;
use crate::reader::Slot;
use crate::recipes::Table;
use crate::solver::{self, Choice};
use crate::track::{Linked, Runes, Tracker, View};

/// What the program knows about the player's recipes.
#[derive(Clone, Debug)]
pub struct Book {
    /// seen in the game's list
    pub seen: Vec<bool>,
    /// should have been in the list but was not: not unlocked yet
    pub missing: Vec<bool>,
    /// take this reward wherever it is offered
    pub always: Vec<bool>,
}

impl Book {
    pub fn new(t: &Table) -> Book {
        let n = t.list.len();
        Book { seen: vec![false; n], missing: vec![false; n], always: vec![false; n] }
    }

    /// Recipes that the game offers on a bar, in the order of its list: long ones first.
    pub fn offers(&self, t: &Table, r: &Runes) -> Vec<usize> {
        self.all_offers(t, r).into_iter().filter(|&i| !self.missing[i]).collect()
    }

    fn all_offers(&self, t: &Table, r: &Runes) -> Vec<usize> {
        if r.lit() == 0 {
            return Vec::new();
        }
        let fits = |x: &[u8]| {
            x.len() <= r.slots.len()
                && r.slots.iter().enumerate().all(|(i, s)| match s {
                    Slot::Rune(k) => x.get(i) == Some(k),
                    Slot::Unknown => i < x.len(),
                    Slot::Empty => true,
                })
        };
        let mut l: Vec<usize> = (0..t.list.len()).filter(|&i| fits(&t.list[i].runes)).collect();
        l.sort_by_key(|&i| std::cmp::Reverse(t.list[i].runes.len()));
        l
    }

    /// Learn from the open list which recipes the player has. Returns true if something new was learned.
    pub fn learn(&mut self, t: &Table, l: &ListRead, slots: usize) -> bool {
        let before = (self.seen.clone(), self.missing.clone());
        for r in &l.rows {
            self.seen[r.recipe] = true;
            self.missing[r.recipe] = false;
        }
        if let Some((slot, rune)) = l.pre {
            let bar = Runes { slots: (0..slots).map(|i| if i == slot { Slot::Rune(rune) } else { Slot::Empty }).collect(), crowns: 0, rerolled: None };
            let all = self.all_offers(t, &bar);
            for w in l.rows.windows(2) {
                // two lines for long recipes, one for short ones; a larger step means that a row in between was not read
                let step = if t.list[w[0].recipe].runes.len() > 7 { 108.0 } else { 63.0 };
                let (a, b) = (all.iter().position(|&i| i == w[0].recipe), all.iter().position(|&i| i == w[1].recipe));
                if let (Some(a), Some(b)) = (a, b) {
                    if a < b && w[1].y - w[0].y < step + 8.0 {
                        for &i in &all[a + 1..b] {
                            self.missing[i] = true;
                            self.seen[i] = false;
                        }
                    }
                }
            }
        }
        (self.seen.clone(), self.missing.clone()) != before
    }
}

/// What the player asked for on one Remnant.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    /// leave it out of the plan
    pub skip: bool,
    /// take this recipe
    pub lock: Option<usize>,
}

/// Everything about one map.
#[derive(Clone, Debug, Default)]
pub struct Dig {
    pub tracker: Tracker,
    pub wishes: Vec<Wish>,
    /// this one goes last because the player said so
    pub force_last: Option<usize>,
    /// the last one of the previous plan: stays if nothing else is better
    pub last: Option<usize>,
    /// corrections by the player: what the program reads, what it really is
    pub fixes: Vec<(Runes, Runes)>,
}

impl Dig {
    /// The player says that `read` is really `real`. The next readings of the same bar use it too.
    pub fn fix(&mut self, read: Runes, real: Runes) {
        match self.fixes.iter_mut().find(|f| f.1.slots == read.slots && f.1.crowns == read.crowns) {
            Some(f) => f.1 = real,
            None => self.fixes.push((read, real)),
        }
    }

    pub fn fixed(&self, r: &Runes) -> Option<Runes> {
        self.fixes.iter().find(|f| f.0.slots == r.slots && f.0.crowns == r.crowns).map(|f| Runes { rerolled: r.rerolled, ..f.1.clone() })
    }

    /// Nothing that the player would notice is different.
    pub fn same(&self, o: &Dig) -> bool {
        self.wishes == o.wishes && self.force_last == o.force_last && self.tracker.places.iter().map(|p| &p.runes).eq(o.tracker.places.iter().map(|p| &p.runes))
    }

    pub fn press(&mut self, v: &View) -> Linked {
        let old: Vec<Option<Runes>> = self.tracker.places.iter().map(|p| p.runes.clone()).collect();
        let r = self.tracker.press(v);
        if old.iter().all(|o| o.is_none()) {
            // the tracker started a new list
            self.wishes.clear();
            self.force_last = None;
            self.last = None;
        }
        self.wishes.resize(self.tracker.places.len(), Wish::default());
        for (i, o) in old.iter().enumerate() {
            let p = &self.tracker.places[i];
            if let (Some(o), Some(n)) = (o, &p.runes) {
                if !crate::track::grows(o, n) {
                    // other runes now: the old choice means nothing any more
                    self.wishes[i].lock = None;
                }
            }
        }
        r
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// a recipe has to be picked
    Open,
    /// the runes are fixed
    Done,
    /// no recipe fits what was read
    Unclear,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub place: usize,
    pub no: u32,
    pub state: State,
    pub last: bool,
    pub skip: bool,
    pub locked: bool,
    pub replaced: bool,
    pub pick: Option<usize>,
    /// place of the recipe in the game's list, and whether the rows above it are known for sure
    pub list_row: usize,
    pub row_sure: bool,
    /// the bar: slots as read, and as planned
    pub slots: Vec<Slot>,
    pub planned: Vec<Slot>,
    pub crowns: u16,
    /// runes that this Remnant adds to the last one
    pub adds: Vec<u8>,
    /// passed on too, but the last one has them already
    pub double: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// different runes on the last Remnant
    pub total: u32,
    pub runes: u64,
    /// in the order of the numbers
    pub rows: Vec<Row>,
    /// index in `rows`
    pub last: Option<usize>,
}

fn mask(r: impl Iterator<Item = u8>) -> u64 {
    r.fold(0, |m, r| m | 1 << r)
}

pub fn runes_of(m: u64) -> Vec<u8> {
    (0..64).filter(|i| m >> i & 1 == 1).collect()
}

/// What a bar with these runes passes on.
fn passes(slots: &[Slot], crowns: u16) -> u64 {
    mask(slots.iter().enumerate().filter_map(|(i, s)| match s {
        Slot::Rune(r) if crowns >> i & 1 == 1 => Some(*r),
        _ => None,
    }))
}

fn own(slots: &[Slot]) -> u64 {
    mask(slots.iter().filter_map(|s| if let Slot::Rune(r) = s { Some(*r) } else { None }))
}

pub fn as_slots(r: &[u8]) -> Vec<Slot> {
    r.iter().map(|&r| Slot::Rune(r)).collect()
}

pub fn make(t: &Table, book: &Book, d: &Dig) -> Plan {
    struct Item {
        place: usize,
        state: State,
        /// recipe and runes for every choice
        opts: Vec<(Option<usize>, Vec<Slot>)>,
        offers: Vec<usize>,
    }
    let wish = |i: usize| d.wishes.get(i).cloned().unwrap_or_default();
    let mut items: Vec<Item> = Vec::new();
    for (i, p) in d.tracker.places.iter().enumerate() {
        let Some(r) = &p.runes else { continue };
        let it = if r.open() {
            let offers = book.offers(t, r);
            let mut o: Vec<usize> = offers.clone();
            if let Some(l) = wish(i).lock.filter(|l| offers.contains(l)) {
                o = vec![l];
            } else if offers.iter().any(|&k| book.always[k]) {
                o.retain(|&k| book.always[k]);
            }
            let state = if o.is_empty() { State::Unclear } else { State::Open };
            Item { place: i, state, opts: o.into_iter().map(|k| (Some(k), as_slots(&t.list[k].runes))).collect(), offers }
        } else {
            // filled: the runes are fixed. A covered rune is completed if only one recipe fits.
            let fit: Vec<usize> = book.all_offers(t, r).into_iter().filter(|&k| t.list[k].runes.len() == r.slots.len()).collect();
            let (k, s) = if fit.len() == 1 { (Some(fit[0]), as_slots(&t.list[fit[0]].runes)) } else { (None, r.slots.clone()) };
            Item { place: i, state: State::Done, opts: vec![(k, s)], offers: Vec::new() }
        };
        items.push(it);
    }
    items.sort_by_key(|it| d.tracker.places[it.place].no);
    let crowns = |it: &Item| d.tracker.places[it.place].runes.as_ref().unwrap().crowns;
    let rem: Vec<Vec<Choice>> = items
        .iter()
        .map(|it| {
            if wish(it.place).skip {
                return Vec::new();
            }
            it.opts
                .iter()
                .map(|(k, s)| Choice { own: own(s), pass: passes(s, crowns(it)), worth: k.map_or(0.0, |k| t.list[k].price + if book.seen[k] { 0.5 } else { 0.0 }) })
                .collect()
        })
        .collect();
    let at = |place: Option<usize>| place.and_then(|p| items.iter().position(|it| it.place == p));
    let forced = at(d.force_last).filter(|&i| !rem[i].is_empty());
    let may: Vec<bool> = (0..items.len()).map(|i| forced.is_none_or(|f| f == i)).collect();
    let best = solver::solve(&rem, &may, at(d.last));
    let mut have = best.as_ref().map_or(0, |b| rem[b.last][b.pick[b.last]].own);
    let mut rows = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let p = &d.tracker.places[it.place];
        let r = p.runes.as_ref().unwrap();
        let w = wish(it.place);
        let last = best.as_ref().is_some_and(|b| b.last == i);
        let used = best.as_ref().filter(|_| !rem[i].is_empty()).map(|b| b.pick[i]);
        let (pick, planned) = match used {
            Some(k) => it.opts[k].clone(),
            None if it.state == State::Done => it.opts[0].clone(),
            None => (None, r.slots.clone()),
        };
        let pass = if used.is_some() && !last { passes(&planned, r.crowns) } else { 0 };
        let adds = pass & !have;
        have |= pass;
        let at = pick.and_then(|k| it.offers.iter().position(|&o| o == k));
        rows.push(Row {
            place: it.place,
            no: p.no,
            state: it.state,
            last,
            skip: w.skip,
            locked: it.state == State::Open && w.lock.is_some_and(|l| pick == Some(l)),
            replaced: p.replaced,
            pick,
            list_row: at.map_or(0, |a| a + 1),
            row_sure: at.is_some_and(|a| it.offers[..a].iter().all(|&o| book.seen[o])),
            slots: r.slots.clone(),
            planned,
            crowns: r.crowns,
            adds: runes_of(adds),
            double: runes_of(pass & !adds),
        });
    }
    let last = rows.iter().position(|r| r.last);
    Plan { total: have.count_ones(), runes: have, rows, last }
}

/// Which Remnants can the open recipe list belong to?
pub fn owners(t: &Table, book: &Book, d: &Dig, l: &ListRead) -> Vec<usize> {
    let most = l.rows.iter().map(|r| t.list[r.recipe].runes.len()).max().unwrap_or(0);
    (0..d.tracker.places.len())
        .filter(|&i| {
            let Some(r) = d.tracker.places[i].runes.as_ref().filter(|r| r.open()) else { return false };
            let all = book.all_offers(t, r);
            let fits = l.rows.iter().filter(|x| all.contains(&x.recipe)).count();
            let keep = (1u32 << most) as u16 - 1;
            fits == l.rows.len() && (l.crowns == 0 || l.crowns == r.crowns & keep)
        })
        .collect()
}

/// What the last Remnant would get from this row if recipe `k` were taken.
pub fn gain(t: &Table, p: &Plan, r: &Row, k: usize) -> u64 {
    let slots = as_slots(&t.list[k].runes);
    // what is there without this row
    let mut rest = 0u64;
    for o in p.rows.iter().filter(|o| o.place != r.place && !o.skip) {
        rest |= if o.last { own(&o.planned) } else { passes(&o.planned, o.crowns) };
    }
    (if r.last { own(&slots) } else { passes(&slots, r.crowns) }) & !rest
}
