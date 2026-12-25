//! Which files the apps got: noted where the person's choice is remembered, said by
//! `Launcher::say_used` ([`crate::openings`]) on `launcher.file_used` (OFFEN-PLAN 11.24 c).

use super::receive::uri_of;
use super::*;

/// Most files noted between two calls of [`Handover::take_used`] (the oldest are dropped).
const MAX_NOTED: usize = 32;

/// A file an app got, or a new one that was removed again.
pub struct Used {
    /// The bus identity of the app.
    pub caller: String,
    /// `files://<area>/<path>`.
    pub uri: String,
    /// The file's name.
    pub name: String,
    /// The new file was removed again.
    pub gone: bool,
}

impl Handover {
    /// Notes that `caller` got the file at `place`. Not a folder an app was started to show, and
    /// not a file on a drive: the drive may be gone when the person comes back to it.
    pub(super) fn note(&self, caller: &str, place: &Place, gone: bool) {
        if place.on_drive() || !(gone || self.is_file(place)) {
            return;
        }
        let mut used = lock(&self.used);
        if used.len() >= MAX_NOTED {
            used.remove(0);
        }
        used.push(Used {
            caller: caller.to_owned(),
            uri: uri_of(&place.area, &place.folders, &place.name),
            name: place.name.clone(),
            gone,
        });
    }

    fn is_file(&self, place: &Place) -> bool {
        let dir = self.folder_of(place).ok();
        let stat = dir.and_then(|dir| {
            statat(&dir, place.name.as_str(), AtFlags::SYMLINK_NOFOLLOW).ok()
        });
        stat.is_some_and(|stat| is_regular(stat.st_mode))
    }

    /// What was noted since the last call.
    pub fn take_used(&self) -> Vec<Used> {
        std::mem::take(&mut *lock(&self.used))
    }
}
