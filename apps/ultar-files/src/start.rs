//! The start page of a new tab (board ExplorerStart, OFFEN-PLAN 9.4): pinned folders and the
//! files opened lately, kept per person in a hidden file of the home folder
//! (`.ultar-files-start`): one line per entry, `pin\t<place>` or `recent\t<seconds>\t<place>`
//! with the place as [`Loc::encode`] writes it – nothing outside the granted areas can be
//! named, a line that does not read is left out.

use crate::fs::{AreaId, Fs, Loc};
use std::io::{Read, Write};

/// Name of the file in the home folder.
pub const FILE: &str = ".ultar-files-start";
/// Most pinned folders.
pub const MAX_PINS: usize = 12;
/// Most files kept as "recently used".
pub const MAX_RECENT: usize = 20;
/// Largest file read.
const MAX_BYTES: u64 = 64 * 1024;

/// Pinned folders and recently used files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// Pinned folders, in the order they were pinned.
    pub pins: Vec<Loc>,
    /// Files opened lately, newest first, with when.
    pub recent: Vec<(Loc, i64)>,
    /// The person wants no such list (`privacy.file_history`): nothing goes into it.
    pub off: bool,
}

impl Start {
    /// Reads the list of the person (empty when there is none or no home folder); files are not
    /// remembered when the app launcher said so (`privacy.file_history`).
    pub fn load(fs: &Fs) -> Start {
        let off = std::env::var("ULTAR_FILE_HISTORY").is_ok_and(|word| word == "off");
        Start::load_as(fs, off)
    }

    /// The same; `off`: no files are remembered, and those of before are forgotten.
    pub fn load_as(fs: &Fs, off: bool) -> Start {
        let mut start = Start::read(fs);
        start.off = off;
        if off && !start.recent.is_empty() {
            start.recent.clear();
            start.save(fs);
        }
        start
    }

    fn read(fs: &Fs) -> Start {
        let Ok(loc) = Loc::root(AreaId::Home).child(FILE) else {
            return Start::default();
        };
        let Ok(file) = fs.open_read(&loc) else {
            return Start::default();
        };
        let mut text = String::new();
        if file.take(MAX_BYTES).read_to_string(&mut text).is_err() {
            return Start::default();
        }
        Start::parse(&text)
    }

    /// The list from the text of its file.
    pub fn parse(text: &str) -> Start {
        let mut s = Start::default();
        for line in text.lines() {
            let mut f = line.split('\t');
            match (f.next(), f.next(), f.next()) {
                (Some("pin"), Some(place), None) => {
                    if let Ok(loc) = Loc::decode(place) {
                        if s.pins.len() < MAX_PINS && !s.pins.contains(&loc) {
                            s.pins.push(loc);
                        }
                    }
                }
                (Some("recent"), Some(when), Some(place)) => {
                    if let (Ok(when), Ok(loc)) = (when.parse(), Loc::decode(place)) {
                        if s.recent.len() < MAX_RECENT && !s.recent.iter().any(|r| r.0 == loc) {
                            s.recent.push((loc, when));
                        }
                    }
                }
                _ => {}
            }
        }
        s
    }

    /// The text of its file.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for p in &self.pins {
            out.push_str(&format!("pin\t{}\n", p.encode()));
        }
        for (loc, when) in &self.recent {
            out.push_str(&format!("recent\t{when}\t{}\n", loc.encode()));
        }
        out
    }

    /// Writes the list (a new file renamed over the old one); `false` when that failed.
    pub fn save(&self, fs: &Fs) -> bool {
        let home = Loc::root(AreaId::Home);
        let (Ok(dir), Ok(tmp), Ok(to)) = (
            fs.dir(&home),
            home.child(".ultar-files-start.new"),
            home.child(FILE),
        ) else {
            return false;
        };
        let _ = fs.remove_one(&tmp, false);
        let Ok(mut file) = Fs::create_in(&dir, ".ultar-files-start.new", 0o600) else {
            return false;
        };
        if file.write_all(self.text().as_bytes()).is_err() {
            return false;
        }
        drop(file);
        fs.rename(&tmp, &to, true).is_ok()
    }

    /// Pins `folder`, or unpins it when it is pinned; `true`: it is pinned now.
    pub fn toggle_pin(&mut self, folder: &Loc) -> bool {
        if let Some(at) = self.pins.iter().position(|p| p == folder) {
            self.pins.remove(at);
            return false;
        }
        if self.pins.len() >= MAX_PINS {
            self.pins.remove(0);
        }
        self.pins.push(folder.clone());
        true
    }

    /// `file` was opened at `when`: it goes to the top of "recently used".
    pub fn opened(&mut self, file: Loc, when: i64) {
        if self.off {
            return;
        }
        self.recent.retain(|r| r.0 != file);
        self.recent.insert(0, (file, when));
        self.recent.truncate(MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(area: AreaId, parts: &[&str]) -> Loc {
        parts
            .iter()
            .fold(Loc::root(area), |l, p| l.child(p).unwrap())
    }

    #[test]
    fn pins_and_recent_files_survive_their_file() {
        let mut s = Start::default();
        let docs = loc(AreaId::Documents, &["مشاريع"]);
        assert!(s.toggle_pin(&docs));
        s.opened(loc(AreaId::Documents, &["a.txt"]), 10);
        s.opened(loc(AreaId::Downloads, &["b.png"]), 20);
        s.opened(loc(AreaId::Documents, &["a.txt"]), 30);
        assert_eq!(s.recent[0], (loc(AreaId::Documents, &["a.txt"]), 30));
        assert_eq!(s.recent.len(), 2);
        assert_eq!(Start::parse(&s.text()), s);
        assert!(!s.toggle_pin(&docs) && s.pins.is_empty());
        // what does not read is left out
        let odd = Start::parse("pin\t../../etc\nrecent\tx\tdocuments/a\nhello\n");
        assert_eq!(odd, Start::default());
    }
}
