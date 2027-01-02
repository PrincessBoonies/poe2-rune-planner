//! The recipe table: which runes, in which order, give which reward. And which runes matter most.
//! Recipes: poe2db.tw/us/Runeshape_Combinations, in the same order as the list in the game.
//! Which rune a bar can come with, in which slot: rankedboost.com/path-of-exile-2/runeshape-combinations

pub struct Recipe {
    /// reward name; two rewards with the same runes share one entry
    pub name: String,
    /// rough price in Chaos Orbs (PoE2DB, 1 January 2027), only used to choose between equally good recipes
    pub price: f32,
    pub runes: Vec<u8>,
}

pub struct Table {
    pub rune: Vec<&'static str>,
    pub rare: Vec<bool>,
    pub list: Vec<Recipe>,
    /// group of every rune: 0 = the best one, NO_GROUP = not named by the player
    pub group: Vec<u8>,
    /// how much every rune counts
    pub value: Vec<u32>,
    /// how much a wave of monsters counts by itself: as much as four runes of the second group, for example Power
    pub wave: u32,
    pub starts: Starts,
}

/// Which kinds of bars the game has: [slots][slot] = runes (as bits) that such a bar can come with.
#[derive(Clone)]
pub struct Starts([[u64; 10]; 11]);

impl Starts {
    fn new(number: impl Fn(&str) -> u8) -> Starts {
        let mut o = [[0; 10]; 11];
        for l in include_str!("../assets/starts.txt").lines() {
            let p: Vec<&str> = l.split('\t').collect();
            let (slots, slot): (usize, usize) = (p[0].parse().unwrap(), p[1].parse().unwrap());
            o[slots][slot - 1] = p[2].split(' ').fold(0, |m, n| m | 1 << number(n));
        }
        Starts(o)
    }

    /// Is there a bar with so many slots that comes with this rune in this slot (counted from 0)?
    pub fn has(&self, slots: usize, slot: usize, rune: u8) -> bool {
        self.0.get(slots).and_then(|s| s.get(slot)).is_some_and(|m| m >> rune & 1 == 1)
    }
}

pub const NO_GROUP: u8 = 255;
/// From the tier list on poe2mt.com/app/expedition/runes (2 January 2027)
pub const PRIORITY: &str = "Opulent > Power, Death, Bond > Time, Oath, Rebirth > Earth, Life, Sky, Soul, Ward";
/// A rune counts this many times as much as one of the next group.
const STEP: u32 = 5;

/// n runes bring n - 1 waves of monsters.
pub fn waves(runes: usize) -> u32 {
    runes.saturating_sub(1).max(1) as u32
}

/// In how many waves every rune acts: the first wave has the first two runes, every later one has one rune more.
pub fn acts(runes: &[Option<u8>]) -> [u8; 64] {
    let mut o = [0; 64];
    for (i, r) in runes.iter().enumerate() {
        if let Some(r) = r {
            let a = &mut o[*r as usize];
            *a = (*a).max((waves(runes.len()) as usize - i.saturating_sub(1)) as u8);
        }
    }
    o
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

impl Table {
    pub fn new() -> Table {
        let (rune, rare): (Vec<&str>, Vec<bool>) =
            include_str!("../assets/runes.txt").lines().filter_map(|l| l.split_once('\t')).map(|(n, k)| (n, k == "rare")).unzip();
        let number = |n: &str| rune.iter().position(|r| *r == n).expect("rune name") as u8;
        let mut list: Vec<Recipe> = Vec::new();
        for l in include_str!("../assets/recipes.txt").lines() {
            let p: Vec<&str> = l.split('\t').collect();
            let runes: Vec<u8> = p[2].split('/').map(number).collect();
            let name = p[0].split(" (Level ").next().unwrap();
            let price = p[1].parse().unwrap_or(0.0);
            if let Some(r) = list.iter_mut().find(|r| r.runes == runes) {
                if !r.name.split(" / ").any(|n| n == name) {
                    r.name = format!("{} / {}", r.name, name);
                }
                r.price = r.price.max(price);
            } else {
                list.push(Recipe { name: name.to_string(), price, runes });
            }
        }
        let starts = Starts::new(number);
        let mut t = Table { group: vec![NO_GROUP; rune.len()], value: vec![1; rune.len()], wave: 1, rune, rare, list, starts };
        t.set_priority(PRIORITY);
        t
    }

    /// What a Remnant with these runes is worth by itself: the best and longest recipe has most.
    pub fn worth(&self, runes: &[Option<u8>]) -> u32 {
        waves(runes.len()) * self.wave + acts(runes).iter().zip(&self.value).map(|(a, v)| *a as u32 * v).sum::<u32>()
    }

    /// How many rows recipe `k` takes in the game's list: two rewards with the same runes have a row each.
    pub fn rows(&self, k: usize) -> usize {
        self.list[k].name.split(" / ").count()
    }

    /// Groups from best to worst, for example "Opulent > Power, Death > Time". "none" = every rune counts the same.
    /// Returns the names that are not runes.
    pub fn set_priority(&mut self, text: &str) -> Vec<String> {
        self.group.fill(NO_GROUP);
        self.value.fill(1);
        self.wave = 1;
        let mut unknown = Vec::new();
        if text.trim().is_empty() || text.trim().eq_ignore_ascii_case("none") {
            return unknown;
        }
        let groups: Vec<&str> = text.split('>').collect();
        self.wave = 4 * STEP.pow((groups.len() - 1).min(8) as u32);
        for (g, names) in groups.iter().enumerate() {
            for n in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                match self.rune.iter().position(|r| r.eq_ignore_ascii_case(n)) {
                    Some(r) => {
                        self.group[r] = g as u8;
                        self.value[r] = STEP.pow((groups.len() - g).min(9) as u32);
                    }
                    None => unknown.push(n.to_string()),
                }
            }
        }
        unknown
    }

    pub fn find(&self, runes: &[u8]) -> Option<usize> {
        self.list.iter().position(|r| r.runes == runes)
    }

    pub fn rune_named(&self, n: &str) -> Option<u8> {
        self.rune.iter().position(|r| *r == n).map(|i| i as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_bar_has_a_recipe_of_its_own_length() {
        let t = Table::new();
        let mut kinds = 0;
        for (slots, slot, rune) in (2..=10).flat_map(|n| (0..n).flat_map(move |s| (0..33).map(move |r| (n, s, r)))) {
            if t.starts.has(slots, slot, rune) {
                kinds += 1;
                assert!(t.list.iter().any(|x| x.runes.len() == slots && x.runes[slot] == rune), "{slots} slots, {} in slot {}", t.rune[rune as usize], slot + 1);
            }
        }
        assert_eq!(kinds, 161);
    }

    #[test]
    fn best_and_longest() {
        let t = Table::new();
        let w = |l: &str| t.worth(&l.split('/').map(|n| t.rune_named(n)).collect::<Vec<_>>());
        // two runes are one wave; a rune acts from its own wave on, and a second one of the same kind does nothing
        assert_eq!([w("Cold/Moon"), w("Cold/Moon/Time"), w("Cold/Moon/Moon")], [502, 1000 + 2 + 2 + 25, 1000 + 2 + 2]);
        // a longer recipe is better than a good rune, Opulent is better than a longer recipe, but not than a much longer one
        assert!(w("Cold/Moon/Tidal/Rage") > w("Power/Moon/Tidal"));
        assert!(w("Cold/Moon/Opulent") > w("Cold/Moon/Tidal/Rage"));
        assert!(w("Cold/Moon/Opulent") < w("Cold/Moon/Tidal/Rage/Arcane"));
        // equally long: the better runes
        assert!(w("Prismatic/Rebirth/Adaptive/Opulent/Bond") > w("Adaptive/Rebirth/Time/Arcane/Electrocuting"));
    }

    #[test]
    fn priority_groups() {
        let mut t = Table::new();
        let v = |t: &Table, n: &str| t.value[t.rune_named(n).unwrap() as usize];
        assert_eq!(["Opulent", "Power", "Rebirth", "Sky", "Cold"].map(|n| v(&t, n)), [625, 125, 25, 5, 1]);
        assert_eq!(t.wave, 500);
        assert!(t.set_priority(" power > cold,Moon , > ").is_empty());
        assert_eq!(["Power", "Cold", "Moon", "Opulent"].map(|n| v(&t, n)), [125, 25, 25, 1]);
        assert_eq!(t.set_priority("Opulnt > Power"), ["Opulnt"]);
        assert!(t.set_priority("none").is_empty() && t.value.iter().all(|&v| v == 1) && t.wave == 1);
    }
}
