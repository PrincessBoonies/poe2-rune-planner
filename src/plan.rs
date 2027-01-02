//! Turns the list of Remnants into advice: what to pick on each, what adds nothing, which one goes last.
use crate::listread::ListRead;
use crate::reader::Slot;
use crate::recipes::{acts, waves, Table};
use crate::solver::{self, Choice};
use crate::track::{Linked, Runes, Seen, Tracker, View};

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

/// Recipes that match what is on a bar, long ones first. Not all of them are offered by the game.
fn fitting(t: &Table, r: &Runes) -> Vec<usize> {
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
        let all = fitting(t, r);
        if !r.open() {
            return all;
        }
        // The game offers a recipe only if a bar of the recipe's own length could have come with this rune in this slot.
        // Same recipes in the same order as in seven real lists.
        let lit = || r.slots.iter().enumerate().filter(|(_, s)| **s != Slot::Empty);
        let sure = lit().all(|(_, s)| *s != Slot::Unknown);
        let offered = |&k: &usize| {
            let x = &t.list[k].runes;
            // full length always: also right for a kind of bar that the table does not know
            sure && x.len() == r.slots.len() || lit().any(|(i, _)| t.starts.has(x.len(), i, x[i]))
        };
        let l: Vec<usize> = all.iter().copied().filter(offered).collect();
        if l.is_empty() { all } else { l }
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
                let step = if t.list[w[0].recipe].runes.len() > 5 { 108.0 } else { 63.0 };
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
    /// the recipes of the previous plan: they stay if others are only a little better
    pub picks: Vec<Option<usize>>,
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
            self.picks.clear();
        }
        self.wishes.resize(self.tracker.places.len(), Wish::default());
        for (i, (o, p)) in old.iter().zip(&self.tracker.places).enumerate() {
            if let (Some(o), Some(n)) = (o, &p.runes) {
                if !crate::track::grows(o, n) {
                    // other runes now: the old choice means nothing any more
                    self.wishes[i].lock = None;
                }
            }
        }
        r
    }

    /// A bar that is only partly visible does not change the list, except for this: the Remnant is known and had empty
    /// slots, and only one of its recipes fits the runes that can be seen now. Then this is the one that was picked.
    pub fn complete(&mut self, t: &Table, book: &Book, bars: &[Seen], link: &[Option<usize>]) {
        for (b, &k) in bars.iter().zip(link) {
            let Some(k) = k.filter(|_| b.cut && !b.runes.open()) else { continue };
            let Some(e) = self.tracker.places[k].runes.as_ref().filter(|e| e.open()) else { continue };
            let (part, n) = (&b.runes.slots, b.runes.slots.len());
            if part.iter().filter(|s| matches!(s, Slot::Rune(_))).count() < 2 {
                continue;
            }
            // one end of the bar is hidden
            let at = |x: &[Slot], i: usize| x[i..i + n].iter().zip(part).all(|(x, s)| x == s || *s == Slot::Unknown) && (e.crowns as u32 >> i) & ((1 << n) - 1) == b.runes.crowns as u32;
            let fits = |k: &usize| {
                let x = as_slots(&t.list[*k].runes);
                x.len() >= n && (at(&x, 0) || at(&x, x.len() - n))
            };
            let l: Vec<usize> = book.all_offers(t, e).into_iter().filter(fits).collect();
            if let [only] = l[..] {
                let slots = as_slots(&t.list[only].runes);
                let crowns = e.crowns & ((1u32 << slots.len()) as u16).wrapping_sub(1);
                self.tracker.places[k].runes = Some(Runes { slots, crowns, rerolled: Some(false) });
            }
        }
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
    /// row of the recipe in the game's list (0 = not in a list)
    pub list_row: usize,
    /// the bar: slots as read, and as planned
    pub slots: Vec<Slot>,
    pub planned: Vec<Slot>,
    pub crowns: u16,
    /// runes that this Remnant adds to the last one, or that the last one only had in its later waves
    pub adds: Vec<u8>,
    /// passed on too, but the last one has them already
    pub double: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// different runes on the last Remnant
    pub total: u32,
    pub runes: u64,
    /// how good the whole plan is, without what only decides between equally good ones
    pub value: i64,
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

/// Runes that act on a Remnant from its first wave on: no use to pass them on to it.
fn at_once(slots: &[Slot]) -> u64 {
    own(&slots[..slots.len().min(2)])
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
            let fit: Vec<usize> = fitting(t, r).into_iter().filter(|&k| t.list[k].runes.len() == r.slots.len()).collect();
            let (k, s) = if fit.len() == 1 { (Some(fit[0]), as_slots(&t.list[fit[0]].runes)) } else { (None, r.slots.clone()) };
            Item { place: i, state: State::Done, opts: vec![(k, s)], offers: Vec::new() }
        };
        items.push(it);
    }
    items.sort_by_key(|it| d.tracker.places[it.place].no);
    let crowns = |it: &Item| d.tracker.places[it.place].runes.as_ref().unwrap().crowns;
    // from 0 to 1, only decides between equally good plans
    let extra = |place: usize, k: usize| {
        // ten times the price is 0.12 more
        let price = (1.0 + 16.0 * t.list[k].price).log2() / 24.0;
        // this recipe is unlocked for sure
        let known = if book.seen[k] { 0.03 } else { 0.0 };
        // it would be confusing if the suggestions changed for a little
        let before = if d.picks.get(place) == Some(&Some(k)) { 0.12 } else { 0.0 };
        0.85 * price.min(1.0) + known + before
    };
    let rem: Vec<Vec<Choice>> = items
        .iter()
        .map(|it| {
            if wish(it.place).skip {
                return Vec::new();
            }
            it.opts
                .iter()
                .map(|(k, s)| {
                    let runes: Vec<Option<u8>> = s.iter().map(|s| if let Slot::Rune(r) = s { Some(*r) } else { None }).collect();
                    Choice { pass: passes(s, crowns(it)), waves: waves(s.len()), acts: acts(&runes), alone: t.worth(&runes), extra: k.map_or(0.0, |k| extra(it.place, k)) }
                })
                .collect()
        })
        .collect();
    let at = |place: Option<usize>| place.and_then(|p| items.iter().position(|it| it.place == p));
    let forced = at(d.force_last).filter(|&i| !rem[i].is_empty());
    let may: Vec<bool> = (0..items.len()).map(|i| forced.is_none_or(|f| f == i)).collect();
    let best = solver::solve(&rem, &may, at(d.last), &t.value);
    let last = best.as_ref().map(|b| &items[b.last].opts[b.pick[b.last]].1);
    let (mut have, mut all) = last.map_or((0, 0), |s| (at_once(s), own(s)));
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
        all |= pass;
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
            list_row: at.map_or(0, |a| 1 + it.offers[..a].iter().map(|&o| t.rows(o)).sum::<usize>()),
            slots: r.slots.clone(),
            planned,
            crowns: r.crowns,
            adds: runes_of(adds),
            double: runes_of(pass & !adds),
        });
    }
    let last = rows.iter().position(|r| r.last);
    Plan { total: all.count_ones(), runes: all, value: best.map_or(0, |b| b.total / solver::POINT), rows, last }
}

/// Which Remnants can the open recipe list belong to?
pub fn owners(t: &Table, book: &Book, d: &Dig, l: &ListRead) -> Vec<usize> {
    let most = l.rows.iter().map(|r| t.list[r.recipe].runes.len()).max().unwrap_or(0);
    let keep = (1u32 << most) as u16 - 1;
    let search = |offers: &dyn Fn(&Runes) -> Vec<usize>| -> Vec<usize> {
        let belongs = |r: &Runes| {
            let all = offers(r);
            l.rows.iter().all(|x| all.contains(&x.recipe)) && (l.crowns == 0 || l.crowns == r.crowns & keep)
        };
        (0..d.tracker.places.len()).filter(|&i| d.tracker.places[i].runes.as_ref().is_some_and(|r| r.open() && belongs(r))).collect()
    };
    let own = search(&|r| book.all_offers(t, r));
    // a new version of the game may offer more than the table of bars knows
    if own.is_empty() { search(&|r| fitting(t, r)) } else { own }
}

/// What the last Remnant would get from this row if recipe `k` were taken.
pub fn gain(t: &Table, p: &Plan, r: &Row, k: usize) -> u64 {
    let slots = as_slots(&t.list[k].runes);
    // what is there without this row
    let mut rest = 0u64;
    for o in p.rows.iter().filter(|o| o.place != r.place && !o.skip) {
        rest |= if o.last { at_once(&o.planned) } else { passes(&o.planned, o.crowns) };
    }
    (if r.last { own(&slots) } else { passes(&slots, r.crowns) }) & !rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Place;

    /// A bar written as text: "-" = empty, "?" = covered.
    fn bar(t: &Table, text: &str, crowns: u16) -> Runes {
        let slot = |s: &str| match s {
            "-" => Slot::Empty,
            "?" => Slot::Unknown,
            s => Slot::Rune(t.rune.iter().position(|r| *r == s).unwrap() as u8),
        };
        Runes { slots: text.split('/').map(slot).collect(), crowns, rerolled: Some(false) }
    }

    fn dig(l: Vec<Runes>) -> Dig {
        let mut d = Dig::default();
        for (i, r) in l.into_iter().enumerate() {
            d.tracker.places.push(Place { x: 0.0, y: 0.0, part: 0, icon: true, best: 1.0, times: 1, runes: Some(r), read: 1, no: i as u32 + 1, replaced: false });
        }
        d
    }

    /// A map of a player who found two suggestions wrong: the last one was not the longest, and recipes with Opulent were
    /// not taken on 2 and 3.
    #[test]
    fn longest_last_and_the_best_recipe_everywhere() {
        let t = Table::new();
        let book = Book::new(&t);
        let bars = [
            ("-/-/Power/-/-", 0b10), ("-/-/Bond/-/-/-", 0b10), ("-/Rebirth/-/-/-", 0b10), ("-/Moon/-/-", 0b100), ("-/-/Sky/-/-/-", 0b100000),
            ("-/-/-/-/Bond", 0b1), ("-/Rage/-/-/-", 0b1000), ("Adaptive/-/-", 0b10), ("-/-/Power/-", 0b11), ("-/-/Arcane/-/-/-", 0b1000),
            ("Oath/-/-/-", 0b10), ("-/Arcane/-", 0b11), ("Toxic/-/-/-", 0b1000),
        ];
        let mut l: Vec<Runes> = bars.iter().map(|b| bar(&t, b.0, b.1)).collect();
        let plan = |l: &[Runes], last: Option<usize>| make(&t, &book, &Dig { force_last: last, ..dig(l.to_vec()) });
        let runes = |p: &Plan, no: usize| p.rows[no - 1].planned.iter().map(|s| if let Slot::Rune(r) = s { t.rune[*r as usize] } else { "-" }).collect::<Vec<_>>().join("/");
        let p = plan(&l, None);
        assert_eq!(p.rows[p.last.unwrap()].no, 2);
        assert_eq!(runes(&p, 2), "Oath/Arcane/Bond/Electrocuting/Opulent/Prismatic");
        // it can pass on nothing but Rebirth: the best and longest recipe
        assert_eq!(runes(&p, 3), "Prismatic/Rebirth/Adaptive/Opulent/Bond");
        // better runes to pass on come first
        for (no, rune) in [(13, "Opulent"), (9, "Death"), (7, "Time"), (3, "Rebirth"), (12, "Earth")] {
            assert!(p.rows[no - 1].adds.contains(&t.rune_named(rune).unwrap()), "{no} {rune}");
        }
        assert_eq!(runes(&plan(&l, Some(0)), 2), "Oath/Arcane/Bond/Electrocuting/Opulent/Prismatic");
        // the player picked on 1 and 2
        l[0] = bar(&t, "Death/Soul/Power/Life/Vision", 0b10);
        l[1] = bar(&t, "Oath/Arcane/Bond/Electrocuting/Opulent/Prismatic", 0b10);
        let p = plan(&l, None);
        assert_eq!(p.rows[p.last.unwrap()].no, 2);
        assert_eq!(runes(&p, 5), "Time/Tempest/Sky/Wisdom/Ward/Oath");
        // 2 has Opulent only from its fourth wave on, so it is still good to pass it on
        assert!(p.rows[12].adds.contains(&t.rune_named("Opulent").unwrap()));
        assert_eq!(p.total, 13);
    }

    #[test]
    fn half_a_bar_tells_which_recipe_was_picked() {
        let t = Table::new();
        let book = Book::new(&t);
        let open = bar(&t, "-/-/-/-/-/Time", 0b10000);
        let after = |part: &str, crowns: u16| {
            let mut d = Dig::default();
            d.tracker.places.push(Place { x: 0.0, y: 0.0, part: 0, icon: true, best: 1.0, times: 1, runes: Some(open.clone()), read: 1, no: 1, replaced: false });
            let seen = Seen { x: 0.0, y: 1300.0, runes: bar(&t, part, crowns), cut: true };
            d.complete(&t, &book, &[seen], &[Some(0)]);
            d.tracker.places[0].runes.clone().unwrap()
        };
        // from a real game: the left half is behind the flasks
        let picked = after("Volcanic/Opulent/Time", 0b010);
        assert_eq!((picked.slots, picked.crowns), (bar(&t, "Oath/Ward/Rage/Volcanic/Opulent/Time", 0).slots, 0b10000));
        // a covered rune does not matter as long as one recipe is left
        assert_eq!(after("?/Opulent/Time", 0b010).slots.len(), 6);
        assert!(!after("?/Opulent/Time", 0b010).open());
        // another crown, runes of no recipe, still empty, or hardly anything to see: nothing changes
        for (part, crowns) in [("Volcanic/Opulent/Time", 0b100), ("Bond/Opulent/Time", 0b010), ("-/-/Time", 0b010), ("Opulent", 0b1)] {
            assert_eq!(after(part, crowns), open, "{part}");
        }
    }
}
