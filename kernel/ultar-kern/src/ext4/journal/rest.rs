//! When the changes go to the medium: asked for (`fsync`), before the machine goes down, and in a quiet moment – and
//! when none does any more.

use super::{Ext4, Log, OPEN_MS};
use core::sync::atomic::{AtomicBool, Ordering};

/// Without a change for this long the journal is emptied.
const IDLE_MS: u64 = 2000;
/// A file system stopped since the start.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// Whether any file system stopped ([`Ext4::stopped`]): what every path asks before it looks at the disks.
pub fn any_stopped() -> bool {
    STOPPED.load(Ordering::Acquire)
}

impl Log {
    /// The journal could not be written: the file system takes no change any more.
    pub(super) fn stop(&mut self) {
        self.broken = true;
        STOPPED.store(true, Ordering::Release);
    }
}

impl Ext4 {
    /// Whether the file system takes no change any more because its journal could not be written. It is read as before;
    /// a program that wants to write gets `EROFS` (`fs_late::only_read`), as on Linux.
    pub fn stopped(&self) -> bool {
        self.log.lock().as_ref().is_some_and(|l| l.broken)
    }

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
            if done.is_err() {
                l.stop();
            }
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
