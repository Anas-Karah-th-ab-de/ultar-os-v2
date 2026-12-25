//! Files in a folder that is not finished yet (docs/OFFEN-PLAN.md 3.34): who unpacks thousands of them waits for the
//! medium once, before the folder gets its name, and not at every `close`.
//!
//! In this kernel a file is on the medium when `close` returns; programs rely on it and do not ask with `fsync`. An
//! unpacked Linux area paid for that 17 000 times, for a folder that is thrown away after a power cut anyway. A file is
//! stored without waiting only when all of this holds:
//! * Who made it holds [`Rights::LATE_FILES`]: the one service that unpacks. `ultar-init` gives the right to no other
//!   service, the launcher to no app, and a right is inherited or gone, never set.
//! * It was made by the very `open` whose description stores it. A file that was there already, and one of these opened
//!   again, are on the medium at `close`.
//! * The name of a folder above it ends in `.new`. From its renaming on `close` waits again.
//!
//! Such a file is in the journal as every change is (`ext4/journal.rs`): on the medium after a second or so and never
//! before what was done earlier, at once with `fsync` or `syncfs`, which also say when it was refused.

use super::OpenFile;
use crate::isolation::{calls::holds, rights::Rights};
use crate::proc::FdKind;
use alloc::sync::Arc;

/// The end of the name of a folder that is not finished.
const UNFINISHED: &str = ".new";

/// Whether a folder above `path` is not finished.
fn unfinished(path: &str) -> bool {
    path.split('/').rev().skip(1).any(|folder| folder.len() > UNFINISHED.len() && folder.ends_with(UNFINISHED))
}

impl OpenFile {
    /// The description of a file that was just made at `path` (`O_CREAT`): empty.
    pub fn open_new(path: &str) -> Option<Arc<OpenFile>> {
        let mut made = OpenFile::open_empty(path)?;
        if let Some(f) = Arc::get_mut(&mut made) {
            f.late = unfinished(path) && holds(Rights::LATE_FILES);
        }
        Some(made)
    }

    /// Whether a store under the name `path` need not wait for the medium.
    pub(super) fn may_wait(&self, path: &str) -> bool {
        self.late && unfinished(path)
    }
}

/// The description behind the descriptor `fd` of the calling process; `None`: it is no file's.
pub fn description(fd: u64) -> Option<Arc<OpenFile>> {
    let of = |d: &FdKind| match d {
        FdKind::File { of, .. } => Some(of.clone()),
        _ => None,
    };
    crate::syscall::with(|p| p.fd(fd).and_then(|d| of(&d.kind))).flatten()
}
