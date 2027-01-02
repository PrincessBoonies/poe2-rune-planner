//! Test tool: runs the parts of the program on saved pictures and prints what they see.
use planner::{app::*, plan::*, scan::Eyes, img::Img, mapicon::*, reader::*, recipes::Table, track::*};
use std::time::Instant;

fn name(t: &Table, s: &Slot) -> String {
    match s {
        Slot::Empty => "-".into(),
        Slot::Unknown => "?".into(),
        Slot::Rune(r) => t.rune[*r as usize].into(),
    }
}

struct Dig {
    names: Vec<String>,
    views: Vec<View>,
    ids: Vec<Vec<String>>,
}

fn load_dig(path: &str, t: &Table) -> Dig {
    let mut d = Dig { names: vec![], views: vec![], ids: vec![] };
    for l in std::fs::read_to_string(path).unwrap().lines() {
        let p: Vec<&str> = l.split('\t').collect();
        let f = |i: usize| p[i].parse::<f64>().unwrap();
        match p[0] {
            "press" => {
                d.names.push(p[1].into());
                d.views.push(View { half_w: 1280.0, ..Default::default() });
                d.ids.push(vec![]);
            }
            "bar" => {
                let slots = p[3].split('/').map(|s| match s { "-" => Slot::Empty, "?" => Slot::Unknown, n => Slot::Rune(t.rune_named(n).unwrap()) }).collect();
                let rerolled = match p[5] { "1" => Some(true), "0" => Some(false), _ => None };
                d.views.last_mut().unwrap().bars.push(Seen { x: f(1), y: f(2), runes: Runes { slots, crowns: f(4) as u16, rerolled }, cut: p[6] == "1" });
                d.ids.last_mut().unwrap().push(p[7].into());
            }
            _ => d.views.last_mut().unwrap().icons.push((f(1), f(2), f(3))),
        }
    }
    d
}

/// small random numbers, always the same for the same start
struct Rnd(u64);
impl Rnd {
    fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f()
    }
    fn gauss(&mut self, s: f64) -> f64 {
        (0..12).map(|_| self.f()).sum::<f64>() * s - 6.0 * s
    }
}

/// Replay some of the presses; returns (everything right, refused presses, entries)
fn replay(d: &Dig, which: &[usize], mut noise: Option<(&mut Rnd, f64, usize, f64, f64)>) -> (bool, usize, usize) {
    let mut t = Tracker::default();
    let mut owner: Vec<Option<String>> = vec![];
    let mut last: std::collections::BTreeMap<String, Runes> = Default::default();
    let (mut refused, mut wrong) = (0, false);
    for &k in which {
        let (mut v, mut ids) = (d.views[k].clone(), d.ids[k].clone());
        if let Some((r, drop, junk, jit, cover)) = &mut noise {
            v.icons.retain(|_| r.f() >= *drop);
            for _ in 0..*junk {
                v.icons.push((r.range(-1180.0, 1120.0), r.range(50.0, 1300.0), r.range(0.25, 0.50)));
            }
            let keep: Vec<bool> = v.bars.iter().map(|_| r.f() >= *cover).collect();
            for b in &mut v.bars {
                b.x += r.gauss(*jit);
                b.y += r.gauss(*jit);
            }
            let mut i = 0;
            v.bars.retain(|_| { i += 1; keep[i - 1] });
            i = 0;
            ids.retain(|_| { i += 1; keep[i - 1] });
        }
        let r = t.press(&v);
        if std::env::var("WHY").is_ok() {
            println!("  press {} evidence {:.2} {:.2} -> {}", d.names[k], t.evidence.0, t.evidence.1, match &r { Linked::Which => "which?".into(), Linked::Yes { bars, shift } => format!("{shift:.0?} {}", bars.iter().zip(&ids).zip(&v.bars).map(|((b, i), s)| format!("{i}={}{}", b.map_or("-".into(), |b| format!("#{}", t.places[b].no)), if s.cut { " cut" } else { "" })).collect::<Vec<_>>().join(" ")) });
        }
        match r {
            Linked::Which => refused += 1,
            Linked::Yes { bars, .. } => {
                if owner.len() > t.places.len() {
                    owner.clear();
                }
                owner.resize(t.places.len(), None);
                for ((b, id), l) in v.bars.iter().zip(&ids).zip(bars) {
                    if b.cut {
                        continue;
                    }
                    let l = l.unwrap();
                    wrong |= owner[l].as_ref().is_some_and(|o| o != id);
                    owner[l] = Some(id.clone());
                    last.insert(id.clone(), b.runes.clone());
                }
            }
        }
    }
    // every Remnant exactly once, with its latest runes
    let n = t.places.iter().filter(|p| p.runes.is_some()).count();
    let mut good = !wrong && n == last.len();
    for (p, o) in t.places.iter().zip(&owner) {
        if let (Some(r), Some(o)) = (&p.runes, o) {
            let w = &last[o];
            good &= r.crowns == w.crowns && r.slots.len() == w.slots.len() && r.slots.iter().zip(&w.slots).all(|(a, b)| a == b || *b == Slot::Unknown || *a == Slot::Unknown);
        }
    }
    (good, refused, n)
}

fn digs(files: &[&String], t: &Table, runs: usize) {
    for f in files {
        let d = load_dig(f, t);
        let n = d.views.len();
        let all: Vec<usize> = (0..n).collect();
        println!("{f}: all {n} presses in order -> {:?}", replay(&d, &all, None));
        let s = Instant::now();
        let (mut good, mut refused) = (0, 0);
        for m in 1..1usize << n {
            let w: Vec<usize> = (0..n).filter(|i| m >> i & 1 == 1).collect();
            let r = replay(&d, &w, None);
            good += r.0 as usize;
            refused += r.1;
        }
        println!("  every choice of presses: {good} of {} right, {refused} presses refused, {:.1} s", (1usize << n) - 1, s.elapsed().as_secs_f64());
        for (name, drop, junk, jit, cover) in [("30% of icons hidden", 0.3, 0, 2.0, 0.0), ("60% of icons hidden", 0.6, 0, 2.0, 0.0), ("60% hidden + 4 false icons", 0.6, 4, 2.0, 0.0), ("60% hidden, 30% of bars unread", 0.6, 0, 2.0, 0.3), ("map overlay off", 1.01, 0, 2.0, 0.0)] {
            let mut r = Rnd(0x9E3779B97F4A7C15);
            let (mut good, mut refused, mut presses) = (0, 0, 0);
            for _ in 0..runs {
                let mut w: Vec<usize> = (0..n).filter(|_| r.f() < 0.6).collect();
                if w.is_empty() {
                    w = vec![0, 1, 2];
                }
                let start = r.0;
                let x = replay(&d, &w, Some((&mut r, drop, junk, jit, cover)));
                good += x.0 as usize;
                if !x.0 && std::env::var("SHOW").is_ok_and(|n| n.parse().is_ok_and(|n: usize| n >= w.len())) {
                    println!("WRONG in '{name}', presses {:?}", w.iter().map(|&k| &d.names[k]).collect::<Vec<_>>());
                    unsafe { std::env::set_var("WHY", "1") };
                    replay(&d, &w, Some((&mut Rnd(start), drop, junk, jit, cover)));
                    unsafe { std::env::remove_var("WHY") };
                }
                refused += x.1;
                presses += w.len();
            }
            println!("  {name:32} wrong {} of {runs} runs, 'press again' {:.1}%", runs - good, 100.0 * refused as f64 / presses as f64);
        }
    }
}

/// What the simulated player can see of the map.
struct Sight {
    /// chance that an icon which nothing covers is found
    icon: f64,
    /// chance that a cell of the outline is found
    line: f64,
}

/// A player in made-up digs, who mostly has one Remnant on the screen: reads it, picks a recipe, rerolls, walks on.
/// Returns (readings, readings that were not accepted, digs with a wrong list, digs, the first wrong ones step by step).
fn walk(t: &Table, digs: usize, far: f64, sight: Sight, seed: u64, show: bool) -> (usize, usize, usize, usize, String) {
    struct Remnant {
        x: f64,
        y: f64,
        up: f64,
        runes: Runes,
        read: Option<Runes>,
        entry: Option<usize>,
    }
    let mut r = Rnd(seed);
    let (mut presses, mut refused, mut wrong, mut out) = (0, 0, 0, String::new());
    let filled = |k: usize| t.list[k].runes.iter().map(|&x| Slot::Rune(x)).collect::<Vec<_>>();
    for dig in 0..digs {
        let pick = |r: &mut Rnd, n: usize| (r.f() * n as f64) as usize;
        let crowns = |r: &mut Rnd, n: usize| 1u16 << pick(r, n) | if r.f() < 0.4 { 1 << pick(r, n) } else { 0 };
        let mut all: Vec<Remnant> = Vec::new();
        let n = 2 + pick(&mut r, 9);
        while all.len() < n {
            let (x, y) = (r.range(-far, far), r.range(-far * 0.7, far * 0.7));
            if all.iter().any(|o| (o.x - x).hypot(o.y - y) < 28.0) {
                continue;
            }
            let k = pick(&mut r, t.list.len());
            let mut slots = filled(k);
            let len = slots.len();
            if r.f() < 0.9 {
                let keep = pick(&mut r, len);
                slots.iter_mut().enumerate().filter(|(i, _)| *i != keep).for_each(|(_, s)| *s = Slot::Empty);
            }
            let runes = Runes { slots, crowns: crowns(&mut r, len), rerolled: Some(false) };
            all.push(Remnant { x, y, up: r.range(-45.0, 45.0), runes, read: None, entry: None });
        }
        // the outline: crooked closed lines all over the map
        let mut line: Vec<(f64, f64)> = Vec::new();
        for _ in 0..14 {
            let (cx, cy, size) = (r.range(-900.0, 900.0), r.range(-600.0, 600.0), r.range(20.0, 110.0));
            let bend: Vec<(f64, f64)> = (0..5).map(|_| (r.range(0.0, 0.25), r.range(0.0, 6.3))).collect();
            for k in 0..(size * 3.0) as usize {
                let a = k as f64 / (size * 3.0).floor() * std::f64::consts::TAU;
                let s = size * (1.0 + bend.iter().enumerate().map(|(i, b)| b.0 * ((i + 2) as f64 * a + b.1).sin()).sum::<f64>());
                line.push((cx + s * a.cos(), cy + s * a.sin() * 0.8));
            }
        }
        let mut tracker = Tracker::default();
        let mut log: Vec<String> = Vec::new();
        let (mut bad, mut at) = (false, 0);
        for step in 0..3 * n {
            // to the next Remnant, or only a little aside
            if step == 0 || r.f() < 0.7 {
                at = pick(&mut r, n);
            }
            let me = (all[at].x + r.range(-60.0, 60.0), all[at].y + r.range(-30.0, 35.0));
            let mut v = View { half_w: 1280.0, ..Default::default() };
            let mut ids = Vec::new();
            for (i, o) in all.iter().enumerate() {
                let (x, y) = on_screen(o.x - me.0, o.y - me.1);
                let y = y + o.up;
                let side = (o.runes.slots.len() as f64 / 2.0 + 0.9) * SP * 4.0 / 3.0;
                if x.abs() + side < 1270.0 && (40.0..1110.0).contains(&y) && !(x + side > 860.0 && y < 720.0) {
                    let (x, y) = (x + r.gauss(1.0), y + r.gauss(1.0));
                    v.bars.push(Seen { x, y, runes: o.runes.clone(), cut: false });
                    ids.push(i);
                }
            }
            if ids.is_empty() {
                continue;
            }
            for o in &all {
                let (x, y) = (o.x - me.0, o.y - me.1 + PLAYER_Y);
                let covered = v.bars.iter().map(|b| bar_area(b.x, b.y, b.runes.slots.len())).any(|a| a.0 < x && x < a.2 && a.1 < y && y < a.3);
                if x.abs() < 1260.0 && (20.0..1420.0).contains(&y) && !covered && r.f() < sight.icon {
                    v.icons.push((x.round(), y.round(), r.range(0.5, 0.95)));
                }
            }
            if sight.line > 0.0 {
                let cell = |x: f64, y: f64| ((x / 2.0).round() as i16, (y / 2.0).round() as i16);
                v.outline = line.iter().map(|p| (p.0 - me.0, p.1 - me.1)).filter(|p| p.0.abs() < 850.0 && (-590.0..440.0).contains(&p.1)).filter(|_| r.f() < sight.line).map(|p| cell(p.0, p.1)).collect();
                // things on the ground that look like the line
                for _ in 0..12 {
                    let (x, y, dx, dy) = (r.range(-850.0, 850.0), r.range(-590.0, 440.0), r.range(-2.0, 2.0), r.range(-2.0, 2.0));
                    v.outline.extend((0..18).map(|k| cell(x + dx * k as f64, y + dy * k as f64)));
                }
            }
            presses += 1;
            let mut result = tracker.press(&v);
            let text = |x: &Runes| format!("{}{}", x.slots.iter().map(|s| name(t, s)).collect::<Vec<_>>().join("/"), if x.rerolled == Some(true) { " rerolled" } else { "" });
            if let Linked::Which = result {
                // the player does what the message says: press again, and take the old entry out if there was one
                refused += 1;
                log.push(format!("  asked about {}", ids.iter().map(|&i| format!("{i}: {}", text(&all[i].runes))).collect::<Vec<_>>().join(", ")));
                result = tracker.press(&v);
                if let Linked::Yes { bars, .. } = &result {
                    for (b, &i) in bars.iter().zip(&ids) {
                        if let (Some(old), &Some(b)) = (all[i].entry, b) {
                            if old != b && all[i].runes.rerolled == Some(true) {
                                tracker.places[old].runes = None;
                                all[i].entry = Some(b);
                            }
                        }
                    }
                }
            }
            match result {
                Linked::Which => bad = true,
                Linked::Yes { bars, shift } => {
                    for (b, &i) in bars.iter().zip(&ids) {
                        let b = b.unwrap();
                        // a joined entry keeps the index of the newer one
                        let same = all[i].entry.is_none_or(|e| e == b || tracker.places[e].runes.is_none());
                        let other = all.iter().enumerate().any(|(j, o)| j != i && o.entry == Some(b) && tracker.places[b].runes.is_some());
                        bad |= !same || other;
                        all[i].entry = Some(b);
                        all[i].read = Some(all[i].runes.clone());
                    }
                    log.push(format!("{} evidence {:.1} {:.1} shift {shift:.0?} {}", if bad { "!" } else { " " }, tracker.evidence.0, tracker.evidence.1, ids.iter().zip(&bars).map(|(&i, b)| format!("{i} -> #{} {}", tracker.places[b.unwrap()].no, text(&all[i].runes))).collect::<Vec<_>>().join(", ")));
                }
            }
            // the player picks a recipe or rerolls
            for &i in &ids {
                let old = all[i].runes.clone();
                if old.open() && r.f() < 0.5 {
                    let fit: Vec<usize> = (0..t.list.len()).filter(|&k| grows(&old, &Runes { slots: filled(k), crowns: old.crowns & ((1u32 << t.list[k].runes.len()) as u16 - 1), rerolled: None })).collect();
                    if !fit.is_empty() {
                        let slots = filled(fit[pick(&mut r, fit.len())]);
                        all[i].runes = Runes { crowns: old.crowns & ((1u32 << slots.len()) as u16 - 1), slots, rerolled: Some(false) };
                    }
                } else if !old.open() && old.rerolled == Some(false) && r.f() < 0.3 {
                    let slots = filled(pick(&mut r, t.list.len()));
                    all[i].runes = Runes { crowns: crowns(&mut r, slots.len()), slots, rerolled: Some(true) };
                }
            }
        }
        // every Remnant that was read is in the list once, with its latest runes
        let read: Vec<&Remnant> = all.iter().filter(|o| o.read.is_some()).collect();
        bad |= tracker.read_count() != read.len() || read.iter().any(|o| tracker.places[o.entry.unwrap()].runes.as_ref().is_none_or(|e| e.slots != o.read.as_ref().unwrap().slots));
        if bad {
            wrong += 1;
            if show && wrong <= 6 {
                out += &format!(" dig {dig}: WRONG, {} entries for {} Remnants\n{}\n", tracker.read_count(), read.len(), log.join("\n"));
            }
        }
    }
    (presses, refused, wrong, digs, out)
}

/// --own=left,top,right,bottom: a window of our own that covers the picture there
fn own() -> Option<[i32; 4]> {
    std::env::args().find_map(|a| a.strip_prefix("--own=").map(|s| s.split(',').map(|v| v.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap()))
}

fn look(e: &Eyes, m: &mut Img, t: &Table) -> planner::scan::Scan {
    if let Some(a) = own() {
        m.blank(a);
    }
    e.look(m, t, own())
}

/// An artificial picture of a game screen with two bars, made from the program's own parts:
/// Arcane/Sky/Soul/Time/Moon and, with open slots, -/Rebirth/-/-.
fn synth(out: &str) {
    use planner::draw::{rune_pictures, Canvas};
    use planner::reader::SP;
    const RUNE: i32 = 44;
    let (w, h) = (1920, 1080);
    let mut c = Canvas::new(w, h);
    // uneven ground
    let mut seed = 7u32;
    for y in (0..h).step_by(6) {
        for x in (0..w).step_by(6) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = 44 + (seed >> 24) as u8 % 26;
            c.rect(x as f32, y as f32, 6.0, 6.0, 0.0, (v, v + 2, v + 8), 1.0);
        }
    }
    let open = Img::from_png(include_bytes!("../assets/bar_empty.png")).unwrap();
    let full = Img::from_png(include_bytes!("../assets/bar_filled.png")).unwrap();
    // copies a part (x, y, width, height) of a pattern so that its middle is at `to`
    let put = |c: &mut Canvas, m: &Img, [px, py, pw, ph]: [i32; 4], to: (f64, f64)| {
        let (x, y) = ((to.0 - pw as f64 / 2.0).round() as i32, (to.1 - ph as f64 / 2.0).round() as i32);
        for (j, i) in (0..ph).flat_map(|j| (0..pw).map(move |i| (j, i))) {
            let k = (py + j) as usize * m.w + (px + i) as usize;
            c.px[((y + j) * w + x + i) as usize] = [m.b[k], m.g[k], m.r[k], 255];
        }
    };
    let (t, icons) = (Table::new(), rune_pictures(RUNE));
    for (x, y, runes) in [(600.0, 420.0, "Arcane/Sky/Soul/Time/Moon"), (1250.0, 640.0, "-/Rebirth/-/-")] {
        let runes: Vec<&str> = runes.split('/').collect();
        let half = SP * (runes.len() - 1) as f64 / 2.0;
        c.rect((x - half) as f32 - 40.0, y as f32 - 27.0, half as f32 * 2.0 + 80.0, 54.0, 3.0, (48, 40, 34), 1.0);
        for (i, name) in runes.iter().enumerate() {
            let sx = x - half + SP * i as f64;
            put(&mut c, &open, [25, 66, 49, 49], (sx, y));
            if let Some(r) = t.rune_named(name) {
                c.picture(&icons[r as usize], (sx - RUNE as f64 / 2.0).round() as i32, (y - RUNE as f64 / 2.0).round() as i32, 1.0);
            }
        }
        // the icon above the bar, the list button and, on a filled bar, the i button
        put(&mut c, &open, [28, 15, 42, 40], (x, y - 56.0));
        put(&mut c, &full, [372, 46, 32, 36], (x + half + 60.5, y));
        if !runes.contains(&"-") {
            put(&mut c, &full, [24, 48, 30, 32], (x - half - 62.5, y));
        }
    }
    let rgb: Vec<u8> = c.px.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    planner::img::write_png(std::path::Path::new(out), w as usize, h as usize, &rgb).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (raw, video) = (a.iter().any(|x| x == "--raw"), a.iter().any(|x| x == "--video"));
    let files: Vec<&String> = a[1..].iter().filter(|x| !x.starts_with("--")).collect();
    let t = Table::new();
    match a[0].as_str() {
        "bars" => {
            let r = Reader::new();
            for f in files {
                let m0 = Img::from_png(&std::fs::read(f).unwrap()).unwrap();
                let (mut best, mut bs) = (1e9f64, 0.0);
                let mut bars = vec![];
                for _ in 0..6 {
                    let s = Instant::now();
                    let m = if raw { m0.resized(m0.w, m0.h) } else { m0.to_height(1080) };
                    let ms = s.elapsed().as_secs_f64() * 1e3;
                    let s = Instant::now();
                    bars = r.read(&m);
                    let e = s.elapsed().as_secs_f64() * 1e3;
                    if e + ms < best + bs {
                        (best, bs) = (e, ms);
                    }
                }
                println!("# {f} {}x{} scale {bs:.1} ms, read {best:.1} ms, bars {}", m0.w, m0.h, bars.len());
                for b in bars {
                    let s: Vec<String> = b.slots.iter().map(|s| name(&t, s)).collect();
                    let sc: Vec<String> = b.score.iter().map(|s| format!("{:.2}/{:.2}", s.0, s.1)).collect();
                    println!("{}\t{:.0}\t{:.0}\t{}\t{}\t{:?}\t{}\t{:.2}\t{}\t{}", f, b.cx, b.cy, s.join("/"), b.crowns, b.rerolled, b.cut, b.liquid, b.how, sc.join(" "));
                }
            }
        }
        "list" => {
            let r = planner::listread::Ink::new();
            for f in files {
                let m = Img::from_png(&std::fs::read(f).unwrap()).unwrap().to_height(1440);
                for shift in a.iter().find_map(|x| x.strip_prefix("--shift=")).unwrap_or("0").split(',').map(|x| x.parse::<usize>().unwrap()) {
                    // a scrolled list: move the rows up inside the window
                    let mut v = Img::from_planes(m.w, m.h, m.r.clone(), m.g.clone(), m.b.clone());
                    if shift > 0 {
                        let mv = |p: &mut Vec<u8>| for y in 204..918 - shift { let (a, b) = (y * m.w + 64, (y + shift) * m.w + 64); p.copy_within(b..b + 666, a); };
                        mv(&mut v.r); mv(&mut v.g); mv(&mut v.b);
                        v = Img::from_planes(m.w, m.h, v.r, v.g, v.b);
                    }
                    let s = Instant::now();
                    let l = planner::listread::read(&v, &r, &t);
                    let ms = s.elapsed().as_secs_f64() * 1e3;
                    match l {
                        None => println!("{f} shift {shift}: no list ({ms:.1} ms)"),
                        Some(l) => {
                            println!("{f} shift {shift}: {} rows, {ms:.1} ms, first rune {:?}, crowns {:b}", l.rows.len(), l.pre.map(|p| (p.0 + 1, t.rune[p.1 as usize])), l.crowns);
                            for r in l.rows { println!("   y {:.0}  {:.2} (+{:.2})  {}  {}", r.y, r.score, r.lead, t.list[r.recipe].name, t.list[r.recipe].runes.iter().map(|&x| t.rune[x as usize]).collect::<Vec<_>>().join("/")); }
                        }
                    }
                }
            }
        }
        // the drawing of one rune in the list, for runes that are not plain ink:
        // ink picture.png y Moon/Vision/Bond/Time/Wisdom/Toxic Wisdom out.bin
        "ink" => {
            use planner::listread::Ink;
            let m = Img::from_png(&std::fs::read(&a[1]).unwrap()).unwrap().to_height(1440);
            let (ink, y) = (Ink::new(), a[2].parse::<f64>().unwrap());
            let row: Vec<&str> = a[3].split('/').collect();
            let x = |c: usize| 98.0 + 54.0 * c as f64;
            // the place and size at which the other runes of the row fit best
            let mut best = (-1.0, 0.0, 0.0, 47.0);
            for (dx, dy, size) in (-4..=4).flat_map(|dx| (-4..=4).flat_map(move |dy| [45.0, 46.0, 47.0, 48.0, 49.0].map(move |s| (dx as f64 / 2.0, dy as f64 / 2.0, s)))) {
                let sum: f64 = row.iter().enumerate().filter(|(_, n)| **n != a[4]).map(|(c, n)| ink.scores(&m, x(c) + dx, y + dy, 0, &[size])[t.rune_named(n).unwrap() as usize]).sum();
                if sum > best.0 { best = (sum, dx, dy, size); }
            }
            let c = row.iter().position(|n| *n == a[4]).unwrap();
            let v = Ink::look(&m, x(c) + best.1, y + best.2, best.3);
            println!("the other runes fit best {:+.1}, {:+.1} at size {} (average {:.2})", best.1, best.2, best.3, best.0 / (row.len() - 1) as f64);
            for l in v.chunks(22) { println!("{}", l.iter().map(|v| if *v > 0.06 { "##" } else if *v > 0.02 { "++" } else if *v == 0.0 { "  " } else { ". " }).collect::<String>()); }
            std::fs::write(&a[5], v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
        // replay pictures as key presses and print the strip as text
        "play" => {
            let (e, mut app) = (Eyes::new(), App::new(Table::new(), Book::new(&t)));
            for f in files {
                let mut m = Img::from_png(&std::fs::read(f).unwrap()).unwrap();
                let s = Instant::now();
                let scan = look(&e, &mut m, &t);
                let a = s.elapsed().as_secs_f64() * 1e3;
                let s = Instant::now();
                let tags = app.read(&scan, m.h as f64 / 1440.0);
                println!("\n===== {} | reading {a:.0} ms ({}), plan {:.2} ms | evidence {:.1}/{:.1}", &f[f.len().saturating_sub(19)..], scan.ms.iter().map(|x| format!("{x:.0}")).collect::<Vec<_>>().join("+"), s.elapsed().as_secs_f64() * 1e3, app.dig.tracker.evidence.0, app.dig.tracker.evidence.1);
                println!("[{:?}] {}", app.message.0, app.message.1);
                println!("{} different runes on the last Remnant: {}", app.plan.total, runes_of(app.plan.runes).iter().map(|&r| t.rune[r as usize]).collect::<Vec<_>>().join(" "));
                for r in &app.plan.rows {
                    let names = |v: &[u8]| v.iter().map(|&x| t.rune[x as usize]).collect::<Vec<_>>().join(" + ");
                    let bar = |v: &[Slot]| v.iter().map(|s| name(&t, s)).collect::<Vec<_>>().join("/");
                    println!("  {}#{} {:?}{}{} [{}] crowns {:b} -> {} (row {}) adds [{}] double [{}]", if r.last { "* LAST " } else { "  " }, r.no, r.state, if r.replaced { " replaced" } else { "" }, if r.locked { " locked" } else { "" }, bar(&r.slots), r.crowns, r.pick.map_or("-", |k| &t.list[k].name), r.list_row, names(&r.adds), names(&r.double));
                }
                for g in tags { println!("     {g:?}"); }
            }
            println!("\nnot unlocked: {}", (0..t.list.len()).filter(|&i| app.book.missing[i]).map(|i| t.list[i].name.as_str()).collect::<Vec<_>>().join(", "));
        }
        // the program's own window: window out.png size game(0/1) focus(0-2 or -)
        "window" => {
            let look = planner::strip::Look { keys: ["F6".into(), "F7".into(), "F9".into()], ..Default::default() };
            let d = planner::strip::Painter::plain(a[2].parse().unwrap()).window(&look, a[3] == "1", a[4].parse().ok());
            let rgb: Vec<u8> = d.canvas.px.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
            planner::img::write_png(std::path::Path::new(&a[1]), d.canvas.w as usize, d.canvas.h as usize, &rgb).unwrap();
            println!("{}x{} {:?}", d.canvas.w, d.canvas.h, d.hits);
        }
        // for tests where no screenshots are at hand
        "synth" => synth(&a[1]),
        // the program's icon as an .ico file, for the installer
        "icon" => std::fs::write(&a[1], planner::stamp::icon_file()).unwrap(),
        // icon, name and version for the finished program
        "stamp" => planner::stamp::stamp(std::path::Path::new(&a[1])).unwrap(),
        // the map the player is in, from the real log file
        "log" => {
            let s = Instant::now();
            let mut g = planner::gamelog::GameLog::find("auto").expect("no log file found");
            let k = g.check();
            let first = s.elapsed().as_secs_f64() * 1e3;
            let s = Instant::now();
            g.check();
            println!("last area {k:?}, first look {first:.1} ms, next look {:.2} ms", s.elapsed().as_secs_f64() * 1e3);
        }
        // does a picture of the screen leave out layered windows such as the strip? and how long does it take?
        // shows a small green box for a moment at the given place (never on the game)
        "screen" => unsafe {
            use std::ptr::{null, null_mut};
            use windows_sys::Win32::Foundation::*;
            use windows_sys::Win32::Graphics::Gdi::*;
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
            use windows_sys::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};
            unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let num = |i: usize| a[i].parse::<i32>().unwrap();
            let (x, y) = (num(1), num(2));
            let name = planner::draw::wide("RunePlannerScreenTest");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: name.as_ptr(), hbrBackground: CreateSolidBrush(0x00A000), ..std::mem::zeroed() });
            let make = |ex: u32, x: i32, y: i32, w: i32, h: i32| CreateWindowExW(ex | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, name.as_ptr(), name.as_ptr(), WS_POPUP, x, y, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            let (base, top) = (make(0, x, y, 400, 240), make(WS_EX_LAYERED, x + 100, y + 60, 200, 120));
            SetLayeredWindowAttributes(top, 0, 255, LWA_ALPHA);
            let red = CreateSolidBrush(0x0000E0);
            for h in [base, top] { ShowWindow(h, SW_SHOWNOACTIVATE); UpdateWindow(h); }
            let dc = GetDC(top);
            FillRect(dc, &RECT { left: 0, top: 0, right: 200, bottom: 120 }, red);
            ReleaseDC(top, dc);
            let mut m: MSG = std::mem::zeroed();
            let s = Instant::now();
            while s.elapsed().as_millis() < 250 {
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let g = planner::capture::grab(x, y, 400, 240).unwrap();
            let at = |x: usize, y: usize| (g.r[y * g.w + x], g.g[y * g.w + x], g.b[y * g.w + x]);
            // how many screen updates until a hidden window is really gone?
            for n in 0..4 {
                let (mut there, mut before, mut ms) = (0, 0, 0.0);
                for _ in 0..12 {
                    ShowWindow(top, SW_SHOWNOACTIVATE);
                    while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); }
                    let dc = GetDC(top);
                    FillRect(dc, &RECT { left: 0, top: 0, right: 200, bottom: 120 }, red);
                    ReleaseDC(top, dc);
                    for _ in 0..3 { windows_sys::Win32::Graphics::Dwm::DwmFlush(); }
                    before += (planner::capture::grab(x, y, 400, 240).unwrap().r[120 * 400 + 200] > 100) as i32;
                    let s = Instant::now();
                    ShowWindow(top, SW_HIDE);
                    for _ in 0..n { windows_sys::Win32::Graphics::Dwm::DwmFlush(); }
                    ms += s.elapsed().as_secs_f64() * 1e3 / 12.0;
                    let g = planner::capture::grab(x, y, 400, 240).unwrap();
                    there += (g.r[120 * g.w + 200] > 100) as i32;
                }
                println!("shown: in {before} of 12 pictures; hidden, then {n} updates waited ({ms:.1} ms): still in {there} of 12");
            }
            DestroyWindow(top);
            DestroyWindow(base);
            let v = vec![77u8; (num(5) * num(6) * 4) as usize];
            let s = Instant::now();
            let g = Img::from_bgra(&v, num(5) as usize, num(6) as usize);
            println!("conversion alone {:.1} ms ({})", s.elapsed().as_secs_f64() * 1e3, g.l[5]);
            println!("box {:?}, where the layered window lies {:?} -> layered windows are {}", at(20, 20), at(200, 120), if at(200, 120) == at(20, 20) { "left out" } else { "IN the picture" });
            // time for a full picture of that screen; the pictures are thrown away at once
            let mut t: Vec<f64> = (0..8).map(|_| { let s = Instant::now(); let g = planner::capture::grab(num(3), num(4), num(5), num(6)); let d = s.elapsed().as_secs_f64() * 1e3; drop(g); std::thread::sleep(std::time::Duration::from_millis(60)); d }).collect();
            t.sort_by(|a, b| a.total_cmp(b));
            println!("full picture: fastest {:.1} ms, usual {:.1} ms, slowest {:.1} ms", t[0], t[4], t[7]);
        },
        // everything the buttons of the strip do, on real pictures
        "app" => {
            use planner::plan::State;
            use planner::reader::Slot;
            let e = Eyes::new();
            let scans: Vec<_> = files.iter().map(|f| look(&e, &mut Img::from_png(&std::fs::read(f).unwrap()).unwrap(), &t)).collect();
            let mut app = App::new(Table::new(), Book::new(&t));
            let mut ok = 0;
            let mut check = |what: &str, good: bool| {
                println!("{} {what}", if good { "ok    " } else { "WRONG " });
                ok += !good as i32;
            };
            let bars = |a: &App| a.plan.rows.iter().map(|r| (r.place, r.slots.clone(), r.crowns)).collect::<Vec<_>>();
            for s in &scans { app.read(s, 1.0); }
            let (n, all) = (scans.len(), bars(&app));
            check("all Remnants are in the list", app.plan.rows.len() == 7 && app.message.0 == planner::app::Tone::Good);
            // the same picture again changes nothing and adds no step
            app.read(&scans[n - 1], 1.0);
            check("the same picture again changes nothing", bars(&app) == all);
            app.undo();
            let less = bars(&app);
            check("one undo takes back the last real change", less != all);
            app.read(&scans[n - 1], 1.0);
            check("reading again brings it back", bars(&app) == all);
            // skip
            let total = app.plan.value;
            let open = app.plan.rows.iter().find(|r| r.state == State::Open && !r.last && !r.adds.is_empty()).unwrap().place;
            app.wish(open, |w| w.skip = true);
            let r = app.plan.rows.iter().find(|r| r.place == open).unwrap();
            check("a skipped Remnant adds nothing and the plan is made again", r.skip && r.adds.is_empty() && app.plan.value < total);
            app.undo();
            check("undo takes the skip back", app.plan.value == total && !app.plan.rows.iter().any(|r| r.skip));
            // last
            let last = app.dig.last.unwrap();
            let other = app.plan.rows.iter().find(|r| !r.last).unwrap().place;
            app.force_last(Some(other));
            check("another Remnant can be made the last one", app.plan.rows.iter().find(|r| r.last).unwrap().place == other && app.plan.value <= total);
            app.force_last(None);
            check("and back: again as good as before", app.dig.force_last.is_none() && app.plan.value == total && last < 64);
            // lock and always
            let offers = app.book.offers(&t, app.dig.tracker.places[open].runes.as_ref().unwrap());
            let pick = app.plan.rows.iter().find(|r| r.place == open).unwrap().pick.unwrap();
            let k = *offers.iter().find(|&&k| k != pick).unwrap();
            app.wish(open, |w| w.lock = Some(k));
            let r = app.plan.rows.iter().find(|r| r.place == open).unwrap();
            check("a locked reward is used", r.pick == Some(k) && r.locked);
            app.wish(open, |w| w.lock = None);
            app.book.always[k] = true;
            app.replan();
            check("'always take' is used", app.plan.rows.iter().find(|r| r.place == open).unwrap().pick == Some(k));
            app.book.always[k] = false;
            app.replan();
            check("and can be switched off", app.plan.rows.iter().find(|r| r.place == open).unwrap().pick == Some(pick));
            // a correction stays when the same bar is read again
            let whole = scans[n - 1].view.bars.iter().position(|b| !b.cut).unwrap();
            let seen = app.in_view[whole];
            let was = app.dig.tracker.places[seen].runes.clone().unwrap();
            let i = was.slots.iter().position(|s| matches!(s, Slot::Rune(_))).unwrap();
            let new = Slot::Rune(if was.slots[i] == Slot::Rune(32) { 31 } else { 32 });
            app.set_slot(seen, i, new);
            app.toggle_crown(seen, 0);
            let fixed = app.dig.tracker.places[seen].runes.clone().unwrap();
            check("a slot and a crown can be corrected", fixed.slots[i] == new && fixed.crowns == was.crowns ^ 1);
            app.read(&scans[n - 1], 1.0);
            let again = app.dig.tracker.places[seen].runes.clone().unwrap();
            check("the correction survives the next reading", again.slots == fixed.slots && again.crowns == fixed.crowns && app.refused == 0);
            for _ in 0..2 { app.undo(); }
            check("undo takes the corrections back", bars(&app) == all);
            app.read(&scans[n - 1], 1.0);
            check("and then the real runes are read again", bars(&app) == all);
            // remove
            app.forget(seen);
            check("a Remnant can be removed", app.plan.rows.len() == 6);
            app.read(&scans[n - 1], 1.0);
            check("and is read again with the next press", bars(&app) == all);
            // maps
            let key = |a: &str, s: u32| Some((a.to_string(), s));
            check("the first known map keeps the list", !app.enter(key("MapA", 11)) && bars(&app) == all);
            check("a hideout changes nothing", !app.enter(key("HideoutX", 1)) && bars(&app) == all);
            check("a new map starts a new list", app.enter(key("MapB", 12)) && app.plan.rows.is_empty() && !app.can_undo());
            check("the old list comes back in the old map", app.enter(key("MapA", 11)) && bars(&app) == all);
            app.clear();
            check("'New list' empties the list", app.plan.rows.is_empty());
            app.undo();
            check("and can be undone", bars(&app) == all);
            println!("{}", if ok == 0 { "everything right".to_string() } else { format!("{ok} WRONG") });
        }
        // the strip and labels drawn on a picture, as the player would see them
        "draw" => {
            use planner::strip::*;
            let (e, mut app) = (Eyes::new(), App::new(Table::new(), Book::new(&t)));
            let flag = |n: &str| a.iter().find_map(|x| x.strip_prefix(n)).map(|x| x.to_string());
            let out = flag("--out=").unwrap();
            let (pics, mut m, mut tags) = (files.len(), None, vec![]);
            for f in files {
                let i = Img::from_png(&std::fs::read(f).unwrap()).unwrap();
                tags = app.read(&look(&e, &mut Img::from_png(&std::fs::read(f).unwrap()).unwrap(), &t), i.h as f64 / 1440.0);
                m = Some(i);
            }
            if let Some(x) = flag("--say=") {
                // how a long message looks
                app.message = (planner::app::Tone::Problem, x);
            }
            let u: f32 = flag("--size=").map_or(1.0, |x| x.parse().unwrap());
            let mut p = Painter::new(u);
            let detail = flag("--detail=").map(|x| Detail { place: app.plan.rows.iter().find(|r| r.no.to_string() == x).unwrap().place, page: 0, slot: flag("--slot=").map(|s| s.parse().unwrap()) });
            let look = Look { clickable: a.iter().any(|x| x == "--click"), detail, keys: ["F6".into(), "F7".into(), "F9".into()] };
            let s = Instant::now();
            p.strip(&app, &look);
            let first = s.elapsed().as_secs_f64() * 1e3;
            let s = Instant::now();
            let d = p.strip(&app, &look);
            println!("{pics} pictures, strip {}x{} drawn in {first:.1} ms the first time, then {:.1} ms, {} labels, {} buttons", d.canvas.w, d.canvas.h, s.elapsed().as_secs_f64() * 1e3, tags.len(), d.hits.len());
            if a.iter().any(|x| x == "--hits") {
                for (r, h) in &d.hits { println!("{} {} {h:?}", (r[0] + r[2]) / 2, (r[1] + r[3]) / 2); }
            }
            // --plain: not on the game, for the README
            let m = m.filter(|_| !a.iter().any(|x| x == "--plain")).unwrap_or_else(|| Img::from_planes(456, 480, vec![75; 218880], vec![72; 218880], vec![67; 218880]));
            let mut rgb: Vec<u8> = (0..m.w * m.h).flat_map(|i| [m.r[i], m.g[i], m.b[i]]).collect();
            let mut put = |c: &planner::draw::Canvas, x: i32, y: i32| {
                for j in 0..c.h { for i in 0..c.w {
                    let (px, py) = (x + i, y + j);
                    if px < 0 || py < 0 || px >= m.w as i32 || py >= m.h as i32 { continue; }
                    let s = c.px[(j * c.w + i) as usize];
                    let o = &mut rgb[(py as usize * m.w + px as usize) * 3..][..3];
                    for q in 0..3 { o[q] = (s[2 - q] as u32 + o[q] as u32 * (255 - s[3] as u32) / 255) as u8; }
                } }
            };
            if m.h == 480 {
                put(&d.canvas, 0, 480 - d.canvas.h);
            } else {
                for t in &tags { let (c, x, y) = p.tag(t); put(&c, x, y); }
                put(&d.canvas, m.w as i32 - d.canvas.w - 8, (m.h as i32 * 1050 / 1440) - d.canvas.h);
            }
            planner::img::write_png(std::path::Path::new(&out), m.w, m.h, &rgb).unwrap();
        }
        "digs" => digs(&files, &t, 2000),
        "walk" => {
            let n: usize = files.first().map_or(200, |f| f.parse().unwrap());
            let show = std::env::args().any(|a| a == "--show");
            let only = std::env::args().find_map(|a| a.strip_prefix("--only=").map(str::to_string));
            let cases = [("map open", 1.0, 0.7, 300.0), ("3% of the icons not found", 0.97, 0.7, 300.0), ("half of the icons not found", 0.5, 0.7, 300.0), ("no icon found", 0.0, 0.7, 300.0), ("no outline found", 0.97, 0.0, 300.0), ("no outline, half of the icons", 0.5, 0.0, 300.0), ("map closed", 0.0, 0.0, 300.0), ("map open, all close together", 0.97, 0.7, 110.0), ("map closed, all close together", 0.0, 0.0, 110.0)];
            // all cases at the same time
            let t = &t;
            std::thread::scope(|s| {
                let run = |&(name, icon, line, far): &(&'static str, f64, f64, f64)| (name, s.spawn(move || walk(t, n, far, Sight { icon, line }, 0x9E3779B97F4A7C15, show)));
                let l: Vec<_> = cases.iter().filter(|c| only.as_ref().is_none_or(|o| c.0.contains(o.as_str()))).map(run).collect();
                for (name, h) in l {
                    let (presses, refused, wrong, digs, log) = h.join().unwrap();
                    print!("{log}");
                    println!("{name:32} {presses} readings: {:.1}% not accepted; list wrong in {:.1}% of {digs} digs", 100.0 * refused as f64 / presses as f64, 100.0 * wrong as f64 / digs as f64);
                }
            });
        }
        "outline" => {
            // where every picture stands on every other one, only by the outline of the map
            let l: Vec<planner::outline::Outline> = files
                .iter()
                .map(|f| {
                    let m = Img::from_png(&std::fs::read(f).unwrap()).unwrap().to_height(1440);
                    let s = Instant::now();
                    let mut o = planner::outline::find(&m, &[]);
                    let first = s.elapsed().as_secs_f64() * 1e3;
                    let s = Instant::now();
                    for _ in 0..5 {
                        o = planner::outline::find(&m, &[]);
                    }
                    println!("{f}: {} cells, {first:.1} ms, then {:.1} ms", o.len(), s.elapsed().as_secs_f64() * 200.0);
                    if let Some(d) = std::env::args().find_map(|a| a.strip_prefix("--draw=").map(|s| s.to_string())) {
                        let mut px = vec![0u8; 1280 * 720 * 3];
                        for &(x, y) in &o {
                            let i = ((y as i32 + 349) * 1280 + x as i32 + 640) as usize * 3;
                            px[i..i + 3].fill(255);
                        }
                        let n: String = f.chars().filter(|c| c.is_ascii_digit()).collect();
                        planner::img::write_png(std::path::Path::new(&format!("{d}/o{}.png", &n[n.len() - 2..])), 1280, 720, &px).unwrap();
                    }
                    o
                })
                .collect();
            // --at=x,y;x,y..: the real shifts are known. Only what is NOT the outline, as if the map were closed.
            let mut l = l;
            if let Some(at) = std::env::args().find_map(|a| a.strip_prefix("--at=").map(|s| s.split(';').map(|p| p.split_once(',').map(|(x, y)| (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap())).unwrap()).collect::<Vec<_>>())) {
                let all: Vec<std::collections::HashSet<(i32, i32)>> = l.iter().zip(&at).map(|(o, s)| o.iter().map(|&(x, y)| (x as i32 - (s.0 / 2.0).round() as i32, y as i32 - (s.1 / 2.0).round() as i32)).collect()).collect();
                let junk = std::env::args().any(|a| a == "--junk");
                for (k, o) in l.iter_mut().enumerate() {
                    let s = ((at[k].0 / 2.0).round() as i32, (at[k].1 / 2.0).round() as i32);
                    o.retain(|&(x, y)| {
                        let (x, y) = (x as i32 - s.0, y as i32 - s.1);
                        let seen = all.iter().enumerate().filter(|(j, a)| *j != k && at[*j] != at[k] && (-2..=2).any(|v| (-2..=2).any(|u| a.contains(&(x + u, y + v))))).count();
                        (seen >= 2) != junk
                    });
                    println!("{k}: {} cells {}", o.len(), if junk { "that are not outline" } else { "of outline" });
                }
            }
            for (i, a) in l.iter().enumerate() {
                let mut c = planner::outline::Chart::default();
                c.add(a, (0.0, 0.0));
                for (j, b) in l.iter().enumerate() {
                    let s = Instant::now();
                    let f = c.locate(b);
                    println!("{} on {}: shift {:?} hits {} next {} sure {:.2} ({:.1} ms)", j, i, f.shift, f.hits, f.other, f.sure(), s.elapsed().as_secs_f64() * 1e3);
                }
            }
        }
        "icons" => {
            let r = MapIcons::new();
            for f in files {
                let m0 = Img::from_png(&std::fs::read(f).unwrap()).unwrap();
                let m = if video { m0.resized(m0.w * 4 / 3, m0.h * 4 / 3) } else { m0.to_height(1440) };
                let (mut best, mut v) = (1e9f64, vec![]);
                for _ in 0..6 {
                    let s = Instant::now();
                    v = r.find(&m, 0.25);
                    best = best.min(s.elapsed().as_secs_f64() * 1e3);
                }
                let s: Vec<String> = v.iter().map(|i| format!("({},{},{:.2})", i.0, i.1, i.2)).collect();
                println!("{f}\t{best:.1}\t{}", s.join(" "));
            }
        }
        x => println!("unknown command {x}"),
    }
}
