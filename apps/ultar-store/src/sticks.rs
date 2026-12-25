//! The open page "Offline sources" follows what is plugged in and pulled out: before 23.12.2026
//! a stick put in while the page was open appeared only after opening the page again.

use crate::action::Command;
use crate::source::CATALOG_FILE;
use crate::state::Area;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the open page looks (one directory listing, no catalogue is read for it).
const EVERY: Duration = Duration::from_secs(2);

/// What lies below the drives' folder, as the page last saw it.
pub struct Sticks {
    dir: PathBuf,
    seen: Option<Vec<(OsString, bool)>>,
    last: Option<Instant>,
}

impl Sticks {
    /// Watches the folder `dir` ([`crate::backend::media_dir`]).
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            seen: None,
            last: None,
        }
    }

    /// Called from the window's loop: asks for the sources again when the page is open and a drive
    /// came, went, or got its catalogue (a drive's folder is there before the drive is mounted).
    /// The first look asks too: a stick that came after the page's opening had asked and before
    /// this look would stand in the first list seen here, and nobody would ask for it again.
    pub fn look(&mut self, area: Area, now: Instant) -> Option<Command> {
        if area != Area::OfflineSources {
            self.seen = None;
            self.last = None;
            return None;
        }
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < EVERY)
        {
            return None;
        }
        self.last = Some(now);
        let found = drives(&self.dir);
        let before = self.seen.replace(found.clone());
        (before != Some(found)).then_some(Command::DiscoverSources)
    }
}

/// The folders below `dir`, each with whether a catalogue lies in it.
fn drives(dir: &Path) -> Vec<(OsString, bool)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<_> = entries
        .flatten()
        .map(|e| (e.file_name(), e.path().join(CATALOG_FILE).is_file()))
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_page_asks_again_only_when_a_stick_came_or_went() {
        let dir = std::env::temp_dir().join(format!("ultar-store-sticks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut sticks = Sticks::new(dir.clone());
        let mut now = Instant::now();
        let mut look = |area| {
            now += EVERY;
            sticks.look(area, now)
        };
        // one that came between the opening's own question and the first look is not missed
        assert_eq!(look(Area::OfflineSources), Some(Command::DiscoverSources));
        assert_eq!(look(Area::OfflineSources), None, "nothing changed");
        // the folder first, the mounted catalogue later: both are seen
        std::fs::create_dir(dir.join("usb")).unwrap();
        assert_eq!(look(Area::OfflineSources), Some(Command::DiscoverSources));
        std::fs::write(dir.join("usb").join(CATALOG_FILE), "x").unwrap();
        assert_eq!(look(Area::OfflineSources), Some(Command::DiscoverSources));
        assert_eq!(look(Area::OfflineSources), None);
        // on another page nobody looks
        std::fs::remove_dir_all(dir.join("usb")).unwrap();
        assert_eq!(look(Area::Discover), None);
        assert_eq!(look(Area::OfflineSources), Some(Command::DiscoverSources));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            look(Area::OfflineSources),
            None,
            "an unreadable folder is an empty one"
        );
    }

    #[test]
    fn it_does_not_look_at_every_frame() {
        let mut sticks = Sticks::new(PathBuf::from("/nonexistent/ultar"));
        let now = Instant::now();
        sticks.look(Area::OfflineSources, now);
        sticks.seen = Some(vec![(OsString::from("usb"), true)]);
        let soon = now + Duration::from_millis(30);
        assert_eq!(sticks.look(Area::OfflineSources, soon), None);
        let later = now + EVERY;
        assert_eq!(
            sticks.look(Area::OfflineSources, later),
            Some(Command::DiscoverSources)
        );
    }
}
