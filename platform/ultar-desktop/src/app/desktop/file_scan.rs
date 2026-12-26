//! The files source of the search at run time (`search.source.files`, `model::file_search`):
//! while the search is open, the names of the person's areas are walked on a worker thread –
//! never in the loop, which only looks for the finished walk – and read again when they are
//! older than [`STALE_MS`]. Switched off, no walk runs and the names are forgotten; a walk
//! that ends after that is dropped.

use super::{AppError, DesktopApp};
use crate::model::file_search::{walk, Budget, FileIndex};
use crate::model::{Desktop, Open};
use crate::shell::Outcome;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

/// How old the names may be before an open search walks the areas again (ms).
pub const STALE_MS: u64 = 30_000;

/// The walks through the person's areas.
#[derive(Debug, Default)]
pub struct FileScan {
    /// The root of the areas (`--areas`); `None`: no file is searched.
    root: Option<PathBuf>,
    /// The walk that runs, and the places it looks in.
    running: Option<(Vec<String>, Receiver<FileIndex>)>,
}

impl FileScan {
    /// Walks below `root` when asked.
    pub fn new(root: Option<PathBuf>) -> FileScan {
        FileScan {
            root,
            running: None,
        }
    }

    /// Starts a walk on a worker unless one runs (a worker that cannot start is tried again
    /// at the next turn).
    fn start(&mut self, places: &[String]) {
        let Some(root) = self.root.clone().filter(|_| self.running.is_none()) else {
            return;
        };
        let (tx, rx) = channel();
        let places = places.to_vec();
        let wanted = places.clone();
        let spawned = std::thread::Builder::new()
            .name("shell-files".into())
            .spawn(move || {
                let _ = tx.send(walk(&root, &places, Budget::default()));
            });
        if spawned.is_ok() {
            self.running = Some((wanted, rx));
        }
    }

    /// The walk that ended since the last look, if one did (a worker that died ends it
    /// without names; one through other places than `places` is dropped).
    fn finished(&mut self, places: &[String]) -> Option<FileIndex> {
        let (walked, rx) = self.running.as_ref()?;
        match rx.try_recv() {
            Ok(index) => {
                let same = walked == places;
                self.running = None;
                same.then_some(index)
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.running = None;
                None
            }
        }
    }
}

/// The search is open (the start surface or the overview, where results are shown).
fn searching(d: &Desktop) -> bool {
    matches!(d.open, Open::Start(_) | Open::Overview)
}

impl DesktopApp {
    /// Takes a finished walk and starts the next one when the search is open and the names
    /// are old; forgets the names when the source is off.
    pub(super) fn scan_files(&mut self) -> Result<(), AppError> {
        let now = self.now_ms();
        let overview = &mut self.shell.d.overview;
        let finished = self.side.files.finished(&overview.places);
        if !overview.sources.files {
            overview.files = FileIndex::default();
            return Ok(());
        }
        if let Some(mut index) = finished {
            index.read_at = Some(now);
            overview.files = index;
            if searching(&self.shell.d) && !self.shell.d.overview.query.trim().is_empty() {
                self.rebuild(Outcome {
                    popup: true,
                    ..Outcome::none()
                })?;
            }
            return Ok(());
        }
        let stale = overview
            .files
            .read_at
            .is_none_or(|at| now.saturating_sub(at) >= STALE_MS);
        if stale && searching(&self.shell.d) {
            self.side.files.start(&self.shell.d.overview.places);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_through_places_that_changed_meanwhile_is_dropped() {
        let root = std::env::temp_dir().join(format!("desk-scan-{}", std::process::id()));
        std::fs::create_dir_all(root.join("documents/A")).unwrap();
        std::fs::write(root.join("documents/A/a.txt"), "x").unwrap();
        std::fs::write(root.join("documents/b.txt"), "x").unwrap();
        let mut scan = FileScan::new(Some(root.clone()));
        let place = vec![root.join("documents/A").display().to_string()];
        let take = |scan: &mut FileScan, places: &[String]| {
            while scan.running.is_some() {
                if let Some(index) = scan.finished(places) {
                    return Some(index.files.len());
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            None
        };
        scan.start(&[]);
        assert_eq!(
            take(&mut scan, &place),
            None,
            "all areas, but one folder is wanted now"
        );
        scan.start(&place);
        assert_eq!(take(&mut scan, &place), Some(1));
        let _ = std::fs::remove_dir_all(&root);
    }
}
