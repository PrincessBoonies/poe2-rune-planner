//! The recipe table: which runes, in which order, give which reward.
//! Source: poe2db.tw/us/Runeshape_Combinations, in the same order as the list in the game.

pub struct Recipe {
    /// reward name; two rewards with the same runes share one entry
    pub name: String,
    /// rough price in Chaos Orbs (PoE2DB, 1 January 2027), only used to choose between equally good picks
    pub price: f32,
    pub runes: Vec<u8>,
}

pub struct Table {
    pub rune: Vec<&'static str>,
    pub rare: Vec<bool>,
    pub list: Vec<Recipe>,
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
        let mut list: Vec<Recipe> = Vec::new();
        for l in include_str!("../assets/recipes.txt").lines() {
            let p: Vec<&str> = l.split('\t').collect();
            let runes: Vec<u8> = p[2].split('/').map(|n| rune.iter().position(|r| *r == n).expect("rune name") as u8).collect();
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
        Table { rune, rare, list }
    }

    pub fn find(&self, runes: &[u8]) -> Option<usize> {
        self.list.iter().position(|r| r.runes == runes)
    }

    pub fn rune_named(&self, n: &str) -> Option<u8> {
        self.rune.iter().position(|r| *r == n).map(|i| i as u8)
    }
}
