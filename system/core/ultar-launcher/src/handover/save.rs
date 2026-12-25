//! Saving into a handed-over file through a copy beside it (moved unchanged out of `handover.rs`).

use super::*;

/// So long after a save its app still counts as saving: the next file may follow.
const NEXT: Duration = Duration::from_secs(1);

impl Saves {
    /// `caller` ended a save just now.
    fn over(&mut self, caller: &str) {
        self.ended.retain(|(who, _)| who != caller);
        self.ended.push((caller.to_owned(), Instant::now()));
    }
}

impl Handover {
    /// Who saves into a file of the person at `now`, or did a moment ago.
    pub fn saving(&self, now: Instant) -> Vec<String> {
        let mut saves = lock(&self.saves);
        let fresh = |at: Instant| now.saturating_duration_since(at) < NEXT;
        saves.ended.retain(|(_, at)| fresh(*at));
        let open = saves.open.iter().map(|save| &save.caller);
        let ended = saves.ended.iter().map(|(caller, _)| caller);
        open.chain(ended).cloned().collect()
    }

    /// `launcher.save_begin`: makes the hidden copy-to-be beside the file `fd` is open on
    /// (a file chosen for `caller`), for writing only, with the file's rights. An older
    /// save of the same file that never ended is given up.
    pub fn save_begin(
        &self,
        caller: &str,
        fd: &OwnedFd,
    ) -> Result<(File, SaveBeginReply), Refusal> {
        let place = self.chosen_by(caller, fd, false)?;
        if place.drive {
            // a file of a drive was handed over for reading only
            return Err(Refusal::Invalid);
        }
        let dir = self.folder_of(&place)?;
        let mut saves = lock(&self.saves);
        saves.open.retain(|old| {
            let same = old.caller == caller && old.place == place;
            if same {
                let _ = unlinkat(&dir, save_name(old.ticket), AtFlags::empty());
            }
            !same
        });
        if saves.open.iter().filter(|s| s.caller == caller).count() >= MAX_SAVING {
            return Err(Refusal::Limit);
        }
        saves.last += 1;
        let ticket = saves.last;
        let copy = self
            .make(&dir, &save_name(ticket))
            .map_err(|_| Refusal::Storage)?;
        if let Ok(stat) = fstat(fd) {
            let _ = fchmod(&copy, Mode::from_raw_mode(stat.st_mode & 0o777));
        }
        saves.open.push(Saving {
            caller: caller.to_owned(),
            ticket,
            place,
        });
        Ok((copy, SaveBeginReply { ticket }))
    }

    /// `launcher.save_end`: `keep` – the copy is moved onto the file in one step;
    /// otherwise, and when that is not possible, it is removed and the file stays.
    pub fn save_end(&self, caller: &str, ticket: u64, keep: bool) -> Result<SaveEndReply, Refusal> {
        let saving = {
            let mut saves = lock(&self.saves);
            let mut open = saves.open.iter();
            let found = open.position(|s| s.ticket == ticket && s.caller == caller);
            let found = found.ok_or(Refusal::Invalid)?;
            saves.over(caller);
            saves.open.swap_remove(found)
        };
        let dir = self.folder_of(&saving.place)?;
        let copy = save_name(ticket);
        let saved = keep && Self::replace(&dir, &copy, &saving.place.name);
        if !saved {
            let _ = unlinkat(&dir, copy.as_str(), AtFlags::empty());
        }
        lock(&self.saves).over(caller);
        Ok(SaveEndReply { saved })
    }

    /// Moves the finished `copy` onto `name` in `dir` – onto a regular file or a free name
    /// only, never onto a folder or a link.
    pub(super) fn replace(dir: &OwnedFd, copy: &str, name: &str) -> bool {
        let regular = |n: &str| {
            statat(dir, n, AtFlags::SYMLINK_NOFOLLOW).map(|stat| is_regular(stat.st_mode))
        };
        let target_ok = match regular(name) {
            Ok(regular) => regular,
            Err(error) => error == Errno::NOENT,
        };
        let moved =
            target_ok && regular(copy).unwrap_or(false) && renameat(dir, copy, dir, name).is_ok();
        if moved {
            let _ = rustix::fs::fsync(dir);
        }
        moved
    }
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;
