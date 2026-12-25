//! The files of a version, written into a new folder. (The library's own way back ends the whole
//! program when the drive is full or a piece is damaged; here everything that fails is told.)
//!
//! A file comes back as an app of the person would make it now: with its name, what is in it, its
//! date, and whether it is a program. Whose it was and who else could read it is not taken over;
//! links come back as links where there are any, pipes and devices do not.

use crate::drive::Meter;
use rustic_core::repofile::{Node, NodeType};
use rustic_core::{IndexedFull, LsOptions, Repository, RusticError};
use std::fs::{File, FileTimes, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::SystemTime;

/// Why nothing came back.
#[derive(Debug)]
pub enum Trouble {
    /// The backup cannot be read.
    Backup(Box<RusticError>),
    /// The new folder cannot be written.
    Folder(io::Error),
}

impl From<Box<RusticError>> for Trouble {
    fn from(e: Box<RusticError>) -> Trouble {
        Trouble::Backup(e)
    }
}

impl From<io::Error> for Trouble {
    fn from(e: io::Error) -> Trouble {
        Trouble::Folder(e)
    }
}

/// A new file that is being written, with the first error it met.
struct New<'a> {
    file: File,
    meter: &'a Meter,
    failed: Option<io::Error>,
}

impl Write for New<'_> {
    fn write(&mut self, piece: &[u8]) -> io::Result<usize> {
        let written = self.meter.stopped().and_then(|()| self.file.write(piece));
        match written {
            Ok(n) => {
                self.meter.done.fetch_add(n as u64, Ordering::Relaxed);
                Ok(n)
            }
            Err(e) => {
                let kind = e.kind();
                self.failed.get_or_insert(e);
                Err(kind.into())
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Where the entry called `name` of a version goes below `to`: a name that leads out of it (a
/// backup from somebody else) goes nowhere.
fn below(to: &Path, name: &Path) -> io::Result<PathBuf> {
    let plain = |c: Component<'_>| matches!(c, Component::Normal(_));
    match name.components().all(plain) && name.components().next().is_some() {
        true => Ok(to.join(name)),
        false => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// Gives a file or folder the date it had.
fn dated(file: &File, node: &Node) {
    if let Some(time) = node.meta.mtime {
        // (a date the file system cannot hold: it keeps today's)
        let _ = file.set_times(FileTimes::new().set_modified(SystemTime::from(time)));
    }
}

fn file<S: IndexedFull>(
    repo: &Repository<S>,
    node: &Node,
    path: &Path,
    meter: &Meter,
) -> Result<(), Trouble> {
    let mut how = OpenOptions::new();
    let file = how.write(true).create_new(true).open(path)?;
    let mut new = New {
        file,
        meter,
        failed: None,
    };
    let written = repo.dump(node, &mut new);
    if let Some(e) = new.failed {
        return Err(Trouble::Folder(e));
    }
    written?;
    if node.meta.mode.is_some_and(|m| m & 0o111 != 0) {
        let mode = new.file.metadata()?.permissions().mode();
        let program = std::fs::Permissions::from_mode(mode | (mode & 0o444) >> 2);
        new.file.set_permissions(program)?;
    }
    dated(&new.file, node);
    Ok(())
}

/// Writes everything below `from` into the folder `to`, which is there and empty.
pub fn bring<S: IndexedFull>(
    repo: &Repository<S>,
    from: &Node,
    to: &Path,
    meter: &Meter,
) -> Result<(), Trouble> {
    let entries = repo.ls(from, &LsOptions::default())?;
    let mut total = 0;
    for entry in entries.clone() {
        let (_, node) = entry?;
        if node.node_type == NodeType::File {
            total += node.meta.size;
        }
    }
    meter.done.store(0, Ordering::Relaxed);
    meter.total.store(total, Ordering::Relaxed);
    let mut folders = Vec::new();
    for entry in entries {
        meter.stopped()?;
        let (name, node) = entry?;
        // each is new: two entries of one name (or a link in place of a folder) end it
        let path = below(to, &name)?;
        match &node.node_type {
            NodeType::File => file(repo, &node, &path, meter)?,
            NodeType::Dir => {
                std::fs::create_dir(&path)?;
                folders.push((path, node));
            }
            // (a file system without links: the files are what counts)
            link @ NodeType::Symlink { .. } => {
                let _ = std::os::unix::fs::symlink(link.to_link(), &path);
            }
            _ => {}
        }
    }
    // the date of a folder changes with what is put into it: the inner ones last put in first
    for (path, node) in folders.iter().rev() {
        if let Ok(folder) = File::open(path) {
            dated(&folder, node);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_name_leads_out_of_the_new_folder() {
        let to = Path::new("/areas/documents/neu");
        assert_eq!(below(to, Path::new("a/b.txt")).unwrap(), to.join("a/b.txt"));
        for name in ["../x", "/etc/passwd", "a/../../x", "", "./x"] {
            assert!(below(to, Path::new(name)).is_err(), "{name}");
        }
    }
}
