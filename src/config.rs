//! settings.txt and learned.txt, both next to the program and readable by people.
use crate::plan::Book;
use crate::recipes::Table;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub name: String,
    /// virtual key code, and Ctrl / Alt / Shift as RegisterHotKey wants them
    pub code: u32,
    pub mods: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// read, show or hide, click
    pub keys: [Key; 3],
    pub size: f32,
    pub label_seconds: f32,
    /// right edge, and bottom edge (or top edge in the upper half of a screen)
    pub place: Option<(i32, i32)>,
    pub keep: usize,
    pub use_log: bool,
    pub game_folder: String,
}

/// When the file was changed the last time.
pub fn changed(dir: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(dir.join("settings.txt")).and_then(|m| m.modified()).ok()
}

const DEFAULT: &str = "\
# Rune Planner settings. Change a value and save the file. It is used as soon as you are back in the game.

# Keys. Examples: F6   Ctrl+F6   Alt+R
read_key = F6
show_key = F7
click_key = F9

# Size of the strip and the labels: 0.8 = smaller, 1.3 = larger
size = 1.0

# How many seconds the labels beside the bars and map icons stay. 0 = no labels
label_seconds = 6

# Place of the strip. Drag it while the click key is active and the place is saved here.
# auto = right side of the game
strip_place = auto

# Pictures of the screen stay in memory and are thrown away after every reading. Nothing is saved.
# Only to find out why something is misread: 10 = keep the last 10 readings in the folder 'reads' (6 MB each)
keep_readings = 0

# Look in the game's log file for a new map, so that the list starts fresh by itself.
# Only lines with 'Generating level' are used.
use_game_log = yes

# Only needed if the game is in an unusual folder
game_folder = auto
";

pub fn parse_key(s: &str) -> Option<Key> {
    let (mut mods, mut code) = (0, 0);
    for p in s.split('+').map(|p| p.trim().to_ascii_uppercase()) {
        match p.as_str() {
            "ALT" => mods |= 1,
            "CTRL" | "STRG" | "CONTROL" => mods |= 2,
            "SHIFT" => mods |= 4,
            _ => {
                code = if let Some(n) = p.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) {
                    0x6F + n
                } else if p.len() == 1 && p.as_bytes()[0].is_ascii_alphanumeric() {
                    p.as_bytes()[0] as u32
                } else {
                    return None;
                }
            }
        }
    }
    (code > 0).then(|| Key { name: s.trim().to_string(), code, mods })
}

fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim())
}

impl Config {
    pub fn load(dir: &Path) -> (Config, Vec<String>) {
        let path = dir.join("settings.txt");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            let _ = std::fs::write(&path, DEFAULT.replace('\n', "\r\n"));
            DEFAULT.to_string()
        });
        Config::parse(&text)
    }

    pub fn parse(text: &str) -> (Config, Vec<String>) {
        let mut bad = Vec::new();
        let get = |k: &str| value(text, k).or_else(|| value(DEFAULT, k)).unwrap_or("").to_string();
        let mut key = |k: &str| {
            parse_key(&get(k)).unwrap_or_else(|| {
                bad.push(format!("settings.txt: {k} is not a key I know"));
                parse_key(value(DEFAULT, k).unwrap()).unwrap()
            })
        };
        let keys = [key("read_key"), key("show_key"), key("click_key")];
        let num = |k: &str, a: f32, b: f32, d: f32| get(k).replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(d).clamp(a, b);
        let place = get("strip_place").split_once(',').and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)));
        let c = Config {
            keys,
            size: num("size", 0.6, 3.0, 1.0),
            label_seconds: num("label_seconds", 0.0, 60.0, 6.0),
            place,
            keep: num("keep_readings", 0.0, 500.0, 0.0) as usize,
            use_log: !matches!(get("use_game_log").to_ascii_lowercase().as_str(), "no" | "off" | "0" | "false"),
            game_folder: get("game_folder"),
        };
        (c, bad)
    }

    /// Write the place of the strip into the file and leave everything else as it is.
    pub fn save_place(&mut self, dir: &Path, place: Option<(i32, i32)>) {
        self.place = place;
        let path = dir.join("settings.txt");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT.to_string());
        let _ = std::fs::write(path, with_place(&text, place));
    }
}

fn with_place(text: &str, place: Option<(i32, i32)>) -> String {
    let new = place.map_or("strip_place = auto".to_string(), |(x, y)| format!("strip_place = {x}, {y}"));
    let mut found = false;
    let mut l: Vec<String> = text
        .lines()
        .map(|l| {
            if !l.trim_start().starts_with('#') && l.split_once('=').is_some_and(|(k, _)| k.trim() == "strip_place") {
                found = true;
                new.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        l.push(new);
    }
    l.join("\r\n") + "\r\n"
}

const HEAD: &str = "\
# What Rune Planner learned from the recipe lists that you read with the read key.
# have = you have this recipe, missing = not unlocked yet, always = take this reward wherever it is offered
";

pub fn load_book(dir: &Path, t: &Table) -> Book {
    let mut b = Book::new(t);
    match std::fs::read_to_string(dir.join("learned.txt")) {
        Ok(s) => read_book(&s, t, &mut b),
        // rewards that are worth far more than one rune
        Err(_) => (0..t.list.len()).filter(|&i| matches!(t.list[i].name.as_str(), "Mirror of Kalandra" | "Hinekora's Lock")).for_each(|i| b.always[i] = true),
    }
    b
}

fn read_book(s: &str, t: &Table, b: &mut Book) {
    for l in s.lines().filter(|l| !l.starts_with('#')) {
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() < 2 {
            continue;
        }
        let Some(r) = p[1].trim().split('/').map(|n| t.rune_named(n)).collect::<Option<Vec<u8>>>() else { continue };
        let Some(k) = t.find(&r) else { continue };
        for w in p[0].split_whitespace() {
            match w {
                "have" => b.seen[k] = true,
                "missing" => b.missing[k] = true,
                "always" => b.always[k] = true,
                _ => {}
            }
        }
    }
}

fn write_book(t: &Table, b: &Book) -> String {
    let mut o = HEAD.to_string();
    for (k, r) in t.list.iter().enumerate() {
        let w: Vec<&str> = [(b.seen[k], "have"), (b.missing[k], "missing"), (b.always[k], "always")].iter().filter(|x| x.0).map(|x| x.1).collect();
        if !w.is_empty() {
            o += &format!("{}\t{}\t{}\n", w.join(" "), r.runes.iter().map(|&x| t.rune[x as usize]).collect::<Vec<_>>().join("/"), r.name);
        }
    }
    o.replace('\n', "\r\n")
}

pub fn save_book(dir: &Path, t: &Table, b: &Book) {
    let _ = std::fs::write(dir.join("learned.txt"), write_book(t, b));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_settings() {
        assert_eq!(parse_key("F6").unwrap().code, 0x75);
        let k = parse_key("Ctrl + Alt+r").unwrap();
        assert_eq!((k.code, k.mods), (b'R' as u32, 3));
        assert!(parse_key("Banana").is_none() && parse_key("Ctrl").is_none());
        let (c, bad) = Config::parse(DEFAULT);
        assert!(bad.is_empty() && c.keep == 0 && c.use_log && c.place.is_none() && c.keys[2].name == "F9");
        let (c, bad) = Config::parse("size = 1,5\nread_key = ??\nstrip_place = -200, 900\nuse_game_log = no");
        assert!(bad.len() == 1 && c.size == 1.5 && c.place == Some((-200, 900)) && !c.use_log && c.keys[0].name == "F6");
    }

    #[test]
    fn place_is_saved_without_touching_the_rest() {
        let t = with_place(DEFAULT, Some((2552, 1050)));
        assert_eq!(Config::parse(&t).0.place, Some((2552, 1050)));
        assert_eq!(t.lines().count(), DEFAULT.lines().count());
        assert!(t.contains("# Place of the strip."));
        assert_eq!(with_place(&t, None).replace("\r\n", "\n"), DEFAULT);
    }

    #[test]
    fn book_survives_saving() {
        let t = Table::new();
        let mut b = Book::new(&t);
        b.seen[3] = true;
        b.always[3] = true;
        b.missing[100] = true;
        let mut c = Book::new(&t);
        read_book(&write_book(&t, &b), &t, &mut c);
        assert!(b.seen == c.seen && b.missing == c.missing && b.always == c.always);
    }
}
