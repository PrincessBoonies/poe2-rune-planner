//! Finds out which map the player is in, from the game's own log file.
//! Only lines like `... [DEBUG Client 123] Generating level 80 area "MapLoftySummit" with seed 2249851613` are used.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub struct GameLog {
    path: PathBuf,
    /// everything before this place is known
    pos: u64,
    started: bool,
    pub last: Option<(String, u32)>,
}

fn parse(line: &[u8]) -> Option<(String, u32)> {
    // the text must come directly after the first "] ", a chat message has a name there
    let a = line.windows(2).position(|w| w == b"] ")?;
    let s = std::str::from_utf8(&line[a + 2..]).ok()?.strip_prefix("Generating level ")?;
    let (_, s) = s.split_once(" area \"")?;
    let (area, s) = s.split_once("\" with seed ")?;
    Some((area.to_string(), s.trim().parse().ok()?))
}

fn last_in(b: &[u8]) -> Option<(String, u32)> {
    b.split(|&c| c == b'\n').rev().find_map(parse)
}

/// Folders where the game may be installed.
fn folders(set: &str) -> Vec<PathBuf> {
    let mut o = Vec::new();
    if !set.is_empty() && set != "auto" {
        o.push(PathBuf::from(set));
    }
    for d in ["C:\\Program Files (x86)", "C:\\Program Files"] {
        let steam = Path::new(d).join("Steam");
        o.push(steam.join("steamapps\\common\\Path of Exile 2"));
        // other Steam libraries
        if let Ok(s) = std::fs::read_to_string(steam.join("steamapps\\libraryfolders.vdf")) {
            for l in s.lines().filter(|l| l.contains("\"path\"")) {
                if let Some(p) = l.split('"').nth(3) {
                    o.push(Path::new(&p.replace("\\\\", "\\")).join("steamapps\\common\\Path of Exile 2"));
                }
            }
        }
        o.push(Path::new(d).join("Grinding Gear Games\\Path of Exile 2"));
    }
    o
}

impl GameLog {
    pub fn find(set: &str) -> Option<GameLog> {
        for d in folders(set) {
            for n in ["logs\\LatestClient.txt", "logs\\Client.txt"] {
                let p = d.join(n);
                if p.is_file() {
                    return Some(GameLog::new(p));
                }
            }
        }
        None
    }

    pub fn new(path: PathBuf) -> GameLog {
        GameLog { path, pos: 0, started: false, last: None }
    }

    /// Read what is new and return the latest area.
    pub fn check(&mut self) -> Option<(String, u32)> {
        let _ = self.update();
        self.last.clone()
    }

    fn update(&mut self) -> std::io::Result<()> {
        let mut f = File::open(&self.path)?;
        let n = f.metadata()?.len();
        if n < self.pos {
            // a new file after a restart of the game
            self.started = false;
        }
        const BLOCK: u64 = 256 << 10;
        if !self.started {
            // from the end backwards, at most 32 MB
            let (mut end, mut tail, mut seen) = (n, Vec::new(), 0);
            self.last = None;
            while end > 0 && seen < 128 {
                let a = end.saturating_sub(BLOCK);
                let mut b = vec![0; (end - a) as usize];
                f.seek(SeekFrom::Start(a))?;
                f.read_exact(&mut b)?;
                // a line may be cut in two: keep the start of the later block
                let keep = b.iter().position(|&c| c == b'\n').unwrap_or(b.len());
                let head = b[..keep].to_vec();
                b.extend_from_slice(&tail);
                self.last = last_in(&b);
                if self.last.is_some() {
                    break;
                }
                tail = head;
                end = a;
                seen += 1;
            }
            self.started = true;
            self.pos = n;
            return Ok(());
        }
        if n == self.pos {
            return Ok(());
        }
        let a = self.pos.max(n.saturating_sub(64 * BLOCK));
        let mut b = Vec::new();
        f.seek(SeekFrom::Start(a))?;
        f.take(n - a).read_to_end(&mut b)?;
        // stop at the last complete line
        let whole = b.iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
        if let Some(k) = last_in(&b[..whole]) {
            self.last = Some(k);
        }
        self.pos = a + whole as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn follows_the_log() {
        let p = std::env::temp_dir().join(format!("rune-planner-test-{}.txt", std::process::id()));
        let noise = "2027/01/02 04:17:08 1 2 [INFO Client 1] #Someone: Generating level 9 area \"Fake\" with seed 7\r\n".repeat(9000);
        let line = |a: &str, s: u32| format!("2027/01/02 04:17:08 1245131718 2caa061b [DEBUG Client 1] Generating level 80 area \"{a}\" with seed {s}\r\n");
        std::fs::write(&p, line("MapA", 5) + &noise).unwrap();
        let mut g = GameLog::new(p.clone());
        assert_eq!(g.check(), Some(("MapA".into(), 5)));
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        let l = line("HideoutSummit", 1);
        f.write_all(&l.as_bytes()[..60]).unwrap();
        assert_eq!(g.check(), Some(("MapA".into(), 5)), "half a line must not count");
        f.write_all(&l.as_bytes()[60..]).unwrap();
        assert_eq!(g.check(), Some(("HideoutSummit".into(), 1)));
        f.write_all((noise + &line("MapB", 4000000000)).as_bytes()).unwrap();
        assert_eq!(g.check(), Some(("MapB".into(), 4000000000)));
        drop(f);
        std::fs::write(&p, line("MapC", 77)).unwrap();
        assert_eq!(g.check(), Some(("MapC".into(), 77)), "a new file after a restart");
        std::fs::remove_file(p).unwrap();
    }
}
