//! When the changes go to the medium: asked for (`fsync`), before the machine goes down, and in a quiet moment.

use super::{Ext4, OPEN_MS};

/// Without a change for this long the journal is emptied.
const IDLE_MS: u64 = 2000;

impl Ext4 {
    /// Every change so far is on the medium when this returns `true` (`fsync`, `sync`).
    pub fn sync(&self) -> bool {
        if self.log.lock().as_ref().is_some_and(|l| l.broken) || self.commit().is_err() || self.flush_disk().is_err() {
            return false;
        }
        self.durable();
        true
    }

    /// Everything in its place, the journal empty, the file system marked clean (before the machine
    /// goes down, before a drive is taken out).
    pub fn settle(&self) -> bool {
        if self.log.lock().is_some() && self.commit().is_err() {
            return false;
        }
        if !self.journaling() {
            return self.sync();
        }
        let done = crate::heap::kernel(|| {
            crate::heap::undo(|| {
                self.checkpoint()?;
                self.store_start(false)?;
                self.flush_disk()?;
                self.mark_recover(false)?;
                self.flush_disk()
            })
        });
        if let Some(l) = self.log.lock().as_mut() {
            l.armed = false;
            l.broken |= done.is_err();
        }
        done.is_ok()
    }

    /// From the kernel's polling path: [`Ext4::settle`] when nothing changed for a moment, else changes
    /// that have waited for a while go to the medium.
    pub fn idle(&self, now_ms: u64) {
        let (quiet, old) = self.log.lock().as_ref().filter(|l| !l.broken && l.txn.is_none()).map_or((false, false), |l| {
            let waits = !l.open.blocks.is_empty();
            ((l.armed || waits) && now_ms.saturating_sub(l.last_ms) > IDLE_MS, waits && now_ms.saturating_sub(l.open_ms) > OPEN_MS)
        });
        if quiet {
            self.settle();
        } else if old {
            self.sync();
        }
    }
}
