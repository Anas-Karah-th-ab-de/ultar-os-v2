//! The archive of an area inside its cell: unpacked without devices and set-id bits, and emptied.

use crate::cellrun::{BAD_ARCHIVE, NO_ROOM, REFUSED};
use std::path::Path;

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
/// sockets are left out; set-id bits are taken away.
pub fn unpack(archive: &Path, into: &Path, owners: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let file = std::fs::File::open(archive)?;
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

/// The unpacking cell's exit code for an error of [`unpack`]. The digest of the archive was checked
/// before: what is not about its content is the device's own.
pub fn exit_code(kind: std::io::ErrorKind) -> i32 {
    use std::io::ErrorKind as K;
    match kind {
        K::StorageFull | K::QuotaExceeded => NO_ROOM,
        K::InvalidData | K::InvalidInput | K::UnexpectedEof | K::Other => BAD_ARCHIVE,
        K::NotFound | K::AlreadyExists | K::NotADirectory | K::IsADirectory => BAD_ARCHIVE,
        _ => REFUSED,
    }
}

/// Empties `dir` (in the cell that clears an area: `/`).
pub fn empty(dir: &Path) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            std::fs::remove_dir_all(e.path())?;
        } else {
            std::fs::remove_file(e.path())?;
        }
    }
    Ok(())
}
