//! What an app left unfinished when it ended (OFFEN 9.15).

use super::*;

impl Handover {
    /// The person in front left and none of their apps runs any more: nothing of what they
    /// chose, offered or were about to receive is left for the next person – no open file under
    /// a ticket, no question that waits, no half-received file, no name of a file they opened.
    pub fn person_left(&self) {
        for waiting in std::mem::take(&mut *lock(&self.picks)) {
            waiting.cancel();
        }
        lock(&self.tickets).clear();
        lock(&self.used).clear();
        let mut offers = lock(&self.offers);
        offers.open.clear();
        offers.armed = None;
        drop(offers);
        let parts = std::mem::take(&mut lock(&self.receiving).open);
        if let Ok(dir) = self.folder(RECEIVE_AREA, &[]) {
            for part in parts {
                let _ = unlinkat(&dir, part_name(part.ticket), AtFlags::empty());
            }
        }
        // apps of services and cells that never said they ended
        let callers: std::collections::BTreeSet<String> = {
            let chosen = lock(&self.chosen);
            let saves = lock(&self.saves);
            let chosen = chosen.iter().map(|c| c.caller.clone());
            chosen
                .chain(saves.open.iter().map(|s| s.caller.clone()))
                .collect()
        };
        for caller in callers {
            self.app_ended(&caller);
        }
    }

    /// The app `caller` ended and no instance of it runs any more (OFFEN 9.15): every new
    /// file "save as" made for it that is still empty is removed (it never wrote and never
    /// discarded it), the hidden copies of saves it began and never ended are removed, and
    /// what was chosen for it or offered by it is forgotten. Gives the number of files
    /// removed.
    pub fn app_ended(&self, caller: &str) -> usize {
        let mut removed = 0;
        let chosen: Vec<Chosen> = {
            let mut all = lock(&self.chosen);
            let (mine, rest) = std::mem::take(&mut *all)
                .into_iter()
                .partition(|c| c.caller == caller);
            *all = rest;
            mine
        };
        for made in chosen.iter().filter(|c| c.made && !c.place.drive) {
            let Ok(dir) = self.folder_of(&made.place) else {
                continue;
            };
            let name = made.place.name.as_str();
            let empty = statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW)
                .is_ok_and(|st| is_regular(st.st_mode) && st.st_size == 0);
            if empty && unlinkat(&dir, name, AtFlags::empty()).is_ok() {
                removed += 1;
            }
        }
        let saves: Vec<Saving> = {
            let mut all = lock(&self.saves);
            let (mine, rest) = std::mem::take(&mut all.open)
                .into_iter()
                .partition(|s| s.caller == caller);
            all.open = rest;
            mine
        };
        for saving in saves {
            let Ok(dir) = self.folder_of(&saving.place) else {
                continue;
            };
            if unlinkat(&dir, save_name(saving.ticket), AtFlags::empty()).is_ok() {
                removed += 1;
            }
        }
        lock(&self.offers).open.retain(|o| o.caller != caller);
        removed
    }
}
