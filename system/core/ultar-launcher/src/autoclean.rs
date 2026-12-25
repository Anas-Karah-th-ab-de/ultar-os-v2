//! What goes by itself after a while (`privacy.auto_clean.*`): what has been in the person's
//! trash for longer than the chosen days, and what nobody wrote for as long in the cache folders
//! of the apps ([`crate::caches`]). Both are off until the person switches them on, run once a
//! day and only while that person is in front, like the downloads clean-up ([`crate::clean`]).
//!
//! The trash is the one of Files (`files/<name>` with `info/<name>.trashinfo`): the record says
//! when something was deleted. An item without a record that can be read stays – only the person
//! empties what nobody can date. No link is followed and no other file system entered
//! ([`crate::free`]).

use crate::caches;
use crate::clean::{whole, Owner, CLOCK_SET};
use crate::free::{Removal, Root, MAX_REMOVED};
use crate::launcher::{lock, Launcher};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use ultar_bus::messages::settings::SettingValue;

/// Setting: what has been in the trash for long is deleted.
pub const TRASH: &str = "privacy.auto_clean.trash";
/// Setting: old temporary files of the apps are deleted.
pub const TEMP: &str = "privacy.auto_clean.temp";
/// Setting: the days both are kept.
pub const AFTER_DAYS: &str = "privacy.auto_clean.after_days";
/// The settings followed here.
pub const KEYS: [&str; 3] = [TRASH, TEMP, AFTER_DAYS];
/// Default of [`AFTER_DAYS`] (the settings schema).
pub const DEFAULT_DAYS: u16 = 30;
/// Most records of the trash looked at in one run.
const MAX_RECORDS: usize = 4096;
/// Longest record of the trash that is read (Files writes no longer one).
const MAX_RECORD: u64 = 8 * 1024;
const SUFFIX: &str = ".trashinfo";
/// Seconds of one day.
const DAY: u64 = 86_400;

/// Something done once a day while it is switched on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Daily {
    on: bool,
    last: Option<u64>,
}

impl Daily {
    /// Whether it is due at `now`; it counts as done then.
    fn take(&mut self, now: u64) -> bool {
        let rested = self.last.is_none_or(|last| now.saturating_sub(last) >= DAY);
        let due = self.on && rested;
        if due {
            self.last = Some(now);
        }
        due
    }
}

/// The settings and when each clean-up ran last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoClean {
    trash: Daily,
    temp: Daily,
    days: u16,
}

impl Default for AutoClean {
    fn default() -> Self {
        Self {
            trash: Daily::default(),
            temp: Daily::default(),
            days: DEFAULT_DAYS,
        }
    }
}

impl AutoClean {
    /// Takes one of [`KEYS`]; `true` when its value in effect is another one now. A wrong type
    /// changes nothing, a number out of range is the schema's default.
    pub fn on_changed(&mut self, key: &str, value: &SettingValue) -> bool {
        let before = *self;
        match (key, value) {
            (TRASH, SettingValue::Flag(on)) => self.trash.on = *on,
            (TEMP, SettingValue::Flag(on)) => self.temp.on = *on,
            (AFTER_DAYS, SettingValue::Integer(v)) => {
                let days = whole(*v, 1, 365, 1).and_then(|n| u16::try_from(n).ok());
                self.days = days.unwrap_or(DEFAULT_DAYS);
            }
            _ => {}
        }
        *self != before
    }

    /// The same settings before anything of another person was ever cleaned.
    pub(crate) fn for_another(mut self) -> Self {
        self.trash.last = None;
        self.temp.last = None;
        self
    }
}

/// When the record of a trashed item says it was deleted (seconds since 1970).
fn deleted_at(path: &Path) -> Option<u64> {
    let mut options = std::fs::OpenOptions::new();
    let no_link = rustix::fs::OFlags::NOFOLLOW.bits() as i32;
    let file = options.read(true).custom_flags(no_link).open(path).ok()?;
    let mut text = String::new();
    file.take(MAX_RECORD).read_to_string(&mut text).ok()?;
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("[Trash Info]") {
        return None;
    }
    lines
        .find_map(|line| line.strip_prefix("DeletionDate="))?
        .trim()
        .parse()
        .ok()
}

/// Deletes what `owner` put into the trash `dir` before `cutoff`; returns how many items went.
fn clean_trash(dir: &Path, owner: Owner, cutoff: u64) -> usize {
    let (files, info) = (dir.join("files"), dir.join("info"));
    // both real directories, no links
    let (Some(items), Some(_), Ok(records)) = (
        Root::open(&files),
        Root::open(&info),
        std::fs::read_dir(&info),
    ) else {
        return 0;
    };
    let mut removal = Removal::within(&items, MAX_REMOVED);
    let mut gone = 0;
    for record in records.take(MAX_RECORDS).flatten() {
        let (path, name) = (record.path(), record.file_name());
        let Some(id) = name.to_str().and_then(|n| n.strip_suffix(SUFFIX)) else {
            continue;
        };
        let theirs = std::fs::symlink_metadata(&path)
            .is_ok_and(|meta| meta.is_file() && owner.has(meta.uid()));
        if !theirs || deleted_at(&path).is_none_or(|at| at >= cutoff || at < CLOCK_SET) {
            continue;
        }
        // the record goes last: what could not be deleted keeps it and can still be put back
        let item = std::fs::symlink_metadata(files.join(id));
        if item.is_err() || removal.any(&items, id) {
            gone += usize::from(item.is_ok() && std::fs::remove_file(&path).is_ok());
        }
    }
    gone
}

impl Launcher {
    /// The daily clean-ups of `uid` that are due (never of somebody who is not in front):
    /// returns how many items left the trash and how many bytes the caches of resting apps.
    pub fn auto_clean_due(&self, uid: u32, now: u64) -> (usize, u64) {
        // nobody else's files come in place meanwhile
        let _files = self.turns.files();
        let (trash, temp, cutoff, owner) = {
            let mut core = lock(&self.core);
            let Some(owner) = core.people.cleaned_for(uid) else {
                return (0, 0);
            };
            let cutoff = now.saturating_sub(u64::from(core.clean.auto.days) * DAY);
            let trash = core.clean.auto.trash.take(now);
            let root = core.config.paths.areas_root.clone();
            let trash = root
                .filter(|_| trash)
                .map(|r| crate::areas::host(&r, "trash"));
            (trash, core.clean.auto.temp.take(now), cutoff, owner)
        };
        let gone = trash.map_or(0, |dir| clean_trash(&dir, owner, cutoff));
        let freed = if temp {
            self.free_old_caches(cutoff)
        } else {
            0
        };
        (gone, freed)
    }

    /// Deletes the files nobody wrote since `cutoff` in the caches of the apps that do not run.
    fn free_old_caches(&self, cutoff: u64) -> u64 {
        let items = self.cache_items().items;
        let mut freed = 0u64;
        for item in items {
            let Some(root) = self.resting_data(&item.app) else {
                continue;
            };
            let mut removal = Removal::within(&root, MAX_REMOVED).written_before(cutoff);
            let _ = removal.named(&root, caches::FOLDER);
            freed = freed.saturating_add(removal.bytes());
        }
        freed
    }
}

#[cfg(test)]
#[path = "autoclean_tests.rs"]
mod tests;
