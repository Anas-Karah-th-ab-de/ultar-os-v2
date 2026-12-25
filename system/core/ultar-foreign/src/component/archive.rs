//! The archive of an area inside its cell: unpacked without devices and set-id bits, and emptied.

use crate::fault::{Cause, Fault};
use std::path::{Path, PathBuf};

/// Top directories of an area whose insides a cell mounts itself.
const MOUNTED: [&str; 5] = ["proc", "sys", "dev", "run", "tmp"];

/// Whether `path` (an entry of an archive) is unpacked: relative, normal, not the
/// root itself, not inside a directory a cell mounts.
pub fn entry_ok(path: &Path) -> bool {
    use std::path::Component;
    let mut parts = Vec::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            _ => return false,
        }
    }
    match parts.as_slice() {
        [] => false,
        [first, _, ..] if MOUNTED.contains(&first.as_str()) => false,
        _ => true,
    }
}

/// Unpacks the gzip'ed tar `archive` into `into` (in the unpacking cell: `/`). Owners are
/// kept when `owners` (root of the cell with `cell_chown`); device nodes, fifos and
/// sockets are left out; set-id bits are taken away. A damaged archive and a disk that does not
/// take the files are different faults ([`Fault::unpacking`]).
pub fn unpack(archive: &Path, into: &Path, owners: bool) -> Result<(), Fault> {
    let file = std::fs::File::open(archive)
        .map_err(|e| Fault::new(Cause::Cell, &format!("the archive is not open: {e}")))?;
    unpack_file(file, into, owners).map_err(|e| Fault::unpacking(&e))
}

fn unpack_file(file: std::fs::File, into: &Path, owners: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let gz = flate2::read::GzDecoder::new(std::io::BufReader::with_capacity(1 << 20, file));
    let mut ar = tar::Archive::new(gz);
    ar.set_preserve_permissions(true);
    ar.set_preserve_ownerships(owners);
    ar.set_preserve_mtime(true);
    ar.set_unpack_xattrs(false);
    if owners {
        // the area's root belongs to root, as every directory in it
        rustix::fs::chown(
            into,
            Some(rustix::fs::Uid::ROOT),
            Some(rustix::fs::Gid::ROOT),
        )?;
    }
    for entry in ar.entries()? {
        let mut e = entry?;
        let kind = e.header().entry_type();
        if !(kind.is_file() || kind.is_dir() || kind.is_symlink() || kind.is_hard_link()) {
            continue;
        }
        let path = e.path()?.into_owned();
        if !entry_ok(&path) {
            continue;
        }
        if !e.unpack_in(into)? {
            return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
        }
        if kind.is_file() {
            let at = into.join(&path);
            let mode = std::fs::symlink_metadata(&at)?.permissions().mode();
            if mode & 0o6000 != 0 {
                std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode & 0o1777))?;
            }
        }
    }
    Ok(())
}

/// How one entry goes: a file or link, or (`true`) a directory that is empty by then.
type Remove<'a> = &'a dyn Fn(&Path, bool) -> std::io::Result<()>;

/// What did not go, and the first refusal.
#[derive(Default)]
struct Stayed {
    entries: u64,
    first: Option<(PathBuf, std::io::Error)>,
}

impl Stayed {
    fn note(&mut self, at: &Path, e: std::io::Error) {
        self.entries += 1;
        self.first.get_or_insert_with(|| (at.to_owned(), e));
    }
}

/// Empties `dir` (in the cell that clears an area). An entry that refuses does not keep the others:
/// all that can go goes, so the next try has less to do.
pub fn empty(dir: &Path) -> Result<(), Fault> {
    empty_with(dir, &|at, is_dir| {
        if is_dir {
            std::fs::remove_dir(at)
        } else {
            std::fs::remove_file(at)
        }
    })
}

pub(super) fn empty_with(dir: &Path, remove: Remove<'_>) -> Result<(), Fault> {
    let mut stayed = Stayed::default();
    remove_below(dir, remove, &mut stayed);
    let Some((at, e)) = &stayed.first else {
        return Ok(());
    };
    let fault = Fault::writing(e);
    let said = format!(
        "{} entries stay, first {}: {}",
        stayed.entries,
        at.display(),
        fault.said
    );
    Err(Fault::new(fault.cause, &said))
}

fn remove_below(dir: &Path, remove: Remove<'_>, stayed: &mut Stayed) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => return stayed.note(dir, e),
    };
    for entry in entries {
        let (at, kind) = match entry {
            Ok(e) => (e.path(), e.file_type()),
            Err(e) => return stayed.note(dir, e),
        };
        let before = stayed.entries;
        // (what cannot be told is tried as a file: a directory refuses that)
        let is_dir = kind.is_ok_and(|k| k.is_dir());
        if is_dir {
            remove_below(&at, remove, stayed);
        }
        if stayed.entries > before {
            continue; // it still holds something
        }
        if let Err(e) = remove(&at, is_dir) {
            stayed.note(&at, e);
        }
    }
}
