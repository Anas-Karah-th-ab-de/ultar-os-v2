//! The start surface (UI plan §3.4 "Start", Super): the person's pinned apps (a 6 × 3 grid,
//! ordered by dragging or with the cell's menu, released with its menu), what was opened
//! last (apps, files and Settings pages from the kept history, `search.history`) and every
//! app in groups. The pins are kept per person beside the shell (`<state>/<person>/start.json`):
//! read at start, written when they change.

use super::history::{History, Record};
use std::path::Path;

/// Cells per row of the pinned grid.
pub const PER_ROW: usize = 6;
/// Most pins (six columns, three rows).
pub const MAX_PINS: usize = PER_ROW * 3;
/// Most entries of "Recent".
pub const MAX_RECENT: usize = 4;
/// The person's file beside the shell.
const FILE: &str = "start.json";

/// What the start surface shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartView {
    /// Search, pinned apps and recent items.
    #[default]
    Home,
    /// Every app, in groups.
    All,
}

/// The standard pins: the apps of the base system the bar pins, then the further ones.
pub fn default_pins() -> Vec<String> {
    let mut pins = super::apps::default_pinned();
    for id in ["org.ultar.assistant", "org.ultar.phone", "org.ultar.media"] {
        pins.push(id.to_owned());
    }
    pins.truncate(MAX_PINS);
    pins
}

/// Pins `app` at the end; `false` when it is pinned already or the grid is full.
pub fn pin(pins: &mut Vec<String>, app: &str) -> bool {
    if app.is_empty() || pins.len() >= MAX_PINS || pins.iter().any(|p| p == app) {
        return false;
    }
    pins.push(app.to_owned());
    true
}

/// Releases `app`; `false` when it was not pinned.
pub fn unpin(pins: &mut Vec<String>, app: &str) -> bool {
    let before = pins.len();
    pins.retain(|p| p != app);
    pins.len() != before
}

/// Moves `app` to the place of `onto` (a drag dropped on another cell); `false` when one of
/// them is not pinned or they are the same.
pub fn move_onto(pins: &mut Vec<String>, app: &str, onto: &str) -> bool {
    let (Some(from), Some(to)) = (
        pins.iter().position(|p| p == app),
        pins.iter().position(|p| p == onto),
    ) else {
        return false;
    };
    if from == to {
        return false;
    }
    let moved = pins.remove(from);
    pins.insert(to, moved);
    true
}

/// Moves `app` one place towards the start (`-1`) or the end (`1`) – the keyboard's way of
/// ordering; `false` at the edge or when it is not pinned.
pub fn step(pins: &mut [String], app: &str, delta: i32) -> bool {
    let Some(from) = pins.iter().position(|p| p == app) else {
        return false;
    };
    let Some(to) = from.checked_add_signed(delta as isize) else {
        return false;
    };
    if to >= pins.len() {
        return false;
    }
    pins.swap(from, to);
    true
}

/// "Recent": what the person opened last (apps, files, Settings pages – no typed searches),
/// newest first, at most [`MAX_RECENT`]. Empty while the history is off (`history`).
pub fn recent(history: &History, kept: bool) -> Vec<&Record> {
    if !kept {
        return Vec::new();
    }
    history
        .entries
        .iter()
        .filter(|r| !matches!(r, Record::Search(_)))
        .take(MAX_RECENT)
        .collect()
}

/// Reads the person's pins (`None`: no file yet, so the standard ones apply; repeated or
/// empty ids are dropped, at most [`MAX_PINS`]).
pub fn load(dir: Option<&Path>, user: &str) -> Option<Vec<String>> {
    let file = super::history::person_file(dir, user, FILE)?;
    let read = std::fs::read_to_string(file).ok()?;
    let ids = serde_json::from_str::<Vec<String>>(&read).ok()?;
    let mut pins = Vec::new();
    for id in ids {
        pin(&mut pins, &id);
    }
    Some(pins)
}

/// Writes the person's pins down; `false` when they could not be written.
pub fn save(pins: &[String], dir: Option<&Path>, user: &str) -> bool {
    let Some(file) = super::history::person_file(dir, user, FILE) else {
        return false;
    };
    let text = serde_json::to_string(pins).unwrap_or_default();
    super::history::write_atomic(&file, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn pins_are_kept_once_bounded_and_ordered() {
        let mut pins = ids(&["a", "b", "c"]);
        assert!(!pin(&mut pins, "a"), "pinned twice");
        assert!(pin(&mut pins, "d"));
        assert!(move_onto(&mut pins, "d", "a"));
        assert_eq!(pins, ids(&["d", "a", "b", "c"]));
        assert!(!move_onto(&mut pins, "d", "d") && !move_onto(&mut pins, "x", "a"));
        assert!(step(&mut pins, "a", 1));
        assert_eq!(pins, ids(&["d", "b", "a", "c"]));
        assert!(!step(&mut pins, "d", -1), "at the start edge");
        assert!(!step(&mut pins, "c", 1), "at the end edge");
        assert!(unpin(&mut pins, "b") && !unpin(&mut pins, "b"));
        for i in 0..40 {
            pin(&mut pins, &format!("app{i}"));
        }
        assert_eq!(pins.len(), MAX_PINS);
        assert!(default_pins().len() <= MAX_PINS);
    }

    #[test]
    fn recent_lists_opened_things_but_no_searches_and_nothing_while_off() {
        let mut h = History::default();
        h.record(Record::Search("x".into()));
        h.record(Record::App("org.ultar.files".into()));
        h.record(Record::File("files:///home/a.txt".into(), "a.txt".into()));
        h.record(Record::Setting("display".into()));
        let r = recent(&h, true);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0], &Record::Setting("display".into()));
        assert!(recent(&h, false).is_empty());
        for i in 0..10 {
            h.record(Record::App(format!("app{i}")));
        }
        assert_eq!(recent(&h, true).len(), MAX_RECENT);
    }

    #[test]
    fn the_pins_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("desk-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(Some(&dir), "amal"), None, "no file: the standard pins");
        assert!(save(&ids(&["b", "a", "a"]), Some(&dir), "amal"));
        assert_eq!(load(Some(&dir), "amal"), Some(ids(&["b", "a"])));
        assert!(!save(&ids(&["a"]), Some(&dir), "../x"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
