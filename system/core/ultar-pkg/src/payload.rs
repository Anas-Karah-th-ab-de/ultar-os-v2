//! Unpacking an app's payload into the app's **own** directory (never into `/`).
//!
//! The app launcher calls this with the payload of a package whose signature it has
//! verified. The payload is still hostile input: a signed package of a store publisher must
//! not be able to write outside the directory it is given, to leave links or devices there,
//! or to fill the disk. So only directories and regular files are taken, every path must be
//! relative without `..`, and the entry count and the unpacked size are bounded.

use std::fmt;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

/// How much a payload may hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PayloadLimits {
    /// Sum of all file sizes, unpacked.
    pub max_bytes: u64,
    /// Files and directories.
    pub max_entries: usize,
}

impl PayloadLimits {
    /// The limits of an app: 1 GiB unpacked, 8192 entries.
    pub const APP: Self = Self {
        max_bytes: 1 << 30,
        max_entries: 8192,
    };
}

/// Why a payload was not unpacked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PayloadError {
    /// Not a gzip-compressed tar archive, or damaged.
    Archive,
    /// An entry's path is absolute, has a `..` part or names the directory itself as a file.
    Path,
    /// An entry is neither a directory nor a regular file (a link, a device, a pipe).
    Kind,
    /// More bytes than allowed.
    TooLarge,
    /// More entries than allowed.
    TooMany,
    /// Writing failed (also: the same file twice).
    Io,
    /// The file system of the target directory is full (or the caller's quota is used up).
    NoSpace,
}

impl PayloadError {
    /// Stable key.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Archive => "pkg.payload.archive",
            Self::Path => "pkg.payload.path",
            Self::Kind => "pkg.payload.kind",
            Self::TooLarge => "pkg.payload.too_large",
            Self::TooMany => "pkg.payload.too_many",
            Self::Io => "pkg.payload.io",
            Self::NoSpace => "pkg.payload.no_space",
        }
    }
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

impl std::error::Error for PayloadError {}

/// What a failed write means: no room left (`ENOSPC`, `EDQUOT`) is its own answer, every
/// other failure is `other`.
fn write_error(error: &std::io::Error, other: PayloadError) -> PayloadError {
    const ENOSPC: i32 = 28;
    const EDQUOT: i32 = 122;
    match error.raw_os_error() {
        Some(ENOSPC | EDQUOT) => PayloadError::NoSpace,
        _ => other,
    }
}

/// The entry's path below the target directory: only normal parts (`./` is dropped).
fn relative(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => out.push(name),
            _ => return None,
        }
    }
    Some(out)
}

/// Makes `dir` and its missing parents below `dest`, each `0755` whatever the umask is.
fn make_dirs(dest: &Path, rel: &Path) -> Result<(), PayloadError> {
    let mut at = dest.to_path_buf();
    for part in rel.components() {
        at.push(part);
        match std::fs::DirBuilder::new().mode(0o755).create(&at) {
            Ok(()) => std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| write_error(&e, PayloadError::Io))?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let meta = std::fs::symlink_metadata(&at).map_err(|_| PayloadError::Io)?;
                if !meta.file_type().is_dir() {
                    return Err(PayloadError::Path);
                }
            }
            Err(e) => return Err(write_error(&e, PayloadError::Io)),
        }
    }
    Ok(())
}

/// Longest body of an entry that only names the next one (a GNU long name, a pax header).
const MAX_NAME_BODY: u64 = 8192;

/// The path a GNU long-name entry or a pax header gives the entry after it. Read with a
/// bound: the archive reader itself would take such a body into memory whatever its size.
fn named_path<R: Read>(
    entry: &mut tar::Entry<'_, R>,
    kind: tar::EntryType,
) -> Result<Option<PathBuf>, PayloadError> {
    use std::os::unix::ffi::OsStrExt;
    if entry.size() > MAX_NAME_BODY {
        return Err(PayloadError::Path);
    }
    let mut body = Vec::new();
    entry
        .read_to_end(&mut body)
        .map_err(|_| PayloadError::Archive)?;
    let mut path: Option<&[u8]> = None;
    if kind.is_gnu_longname() {
        let end = body.iter().position(|b| *b == 0).unwrap_or(body.len());
        path = Some(&body[..end]);
    } else {
        for field in tar::PaxExtensions::new(&body) {
            let field = field.map_err(|_| PayloadError::Archive)?;
            match field.key_bytes() {
                b"path" => path = Some(field.value_bytes()),
                // another size or a link target: not what an app's file is
                b"size" | b"linkpath" => return Err(PayloadError::Kind),
                _ => {}
            }
        }
    }
    Ok(path.map(|bytes| PathBuf::from(std::ffi::OsStr::from_bytes(bytes))))
}

/// Writes the regular file `entry` as `rel` below `dest`; returns what is left of `left`.
fn write_file<R: Read>(
    entry: &mut tar::Entry<'_, R>,
    dest: &Path,
    rel: &Path,
    left: u64,
) -> Result<u64, PayloadError> {
    let Some(parent) = rel.parent() else {
        return Err(PayloadError::Path);
    };
    if rel.file_name().is_none() {
        return Err(PayloadError::Path);
    }
    make_dirs(dest, parent)?;
    let executable = entry.header().mode().is_ok_and(|m| m & 0o111 != 0);
    let mode = if executable { 0o755 } else { 0o644 };
    let target = dest.join(rel);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&target)
        .map_err(|e| write_error(&e, PayloadError::Io))?;
    // one byte more than allowed is read at most: a compressed bomb ends here; a failed
    // copy is a damaged archive unless the disk ran full
    let written = std::io::copy(&mut entry.take(left.saturating_add(1)), &mut file)
        .map_err(|e| write_error(&e, PayloadError::Archive))?;
    if written > left {
        return Err(PayloadError::TooLarge);
    }
    file.sync_all()
        .map_err(|e| write_error(&e, PayloadError::Io))?;
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode))
        .map_err(|_| PayloadError::Io)?;
    Ok(left - written)
}

/// Unpacks the gzip-compressed tar `payload` into the existing, empty directory `dest`.
///
/// Directories become `0755`, files `0644` – `0755` when the archive marks them executable;
/// owner and times of the archive are ignored (everything belongs to the caller). On an
/// error `dest` may hold a part of the payload: the caller removes it.
pub fn unpack_app_payload(
    payload: &[u8],
    dest: &Path,
    limits: PayloadLimits,
) -> Result<(), PayloadError> {
    unpack_tar(flate2::read::GzDecoder::new(payload), dest, limits)
}

/// Unpacks the tar archive `reader` yields (see [`unpack_app_payload`]) entry by entry: no
/// part of the archive is held in memory beyond one bounded name and the copy buffer.
pub(crate) fn unpack_tar<R: Read>(
    reader: R,
    dest: &Path,
    limits: PayloadLimits,
) -> Result<(), PayloadError> {
    let mut archive = tar::Archive::new(reader);
    let mut left = limits.max_bytes;
    let (mut count, mut headers) = (0usize, 0usize);
    let mut named: Option<PathBuf> = None;
    // raw: long names and pax headers come as entries of their own, read here with a bound
    let entries = archive.entries().map_err(|_| PayloadError::Archive)?;
    for entry in entries.raw(true) {
        let mut entry = entry.map_err(|_| PayloadError::Archive)?;
        let kind = entry.header().entry_type();
        headers += 1;
        if headers / 4 > limits.max_entries {
            return Err(PayloadError::TooMany);
        }
        if kind.is_pax_global_extensions() {
            continue;
        }
        if kind.is_gnu_longname() || kind.is_pax_local_extensions() {
            named = named_path(&mut entry, kind)?.or(named);
            continue;
        }
        count += 1;
        if count > limits.max_entries {
            return Err(PayloadError::TooMany);
        }
        let path = match named.take() {
            Some(path) => path,
            None => entry.path().map_err(|_| PayloadError::Path)?.into_owned(),
        };
        let rel = relative(&path).ok_or(PayloadError::Path)?;
        if kind.is_dir() {
            make_dirs(dest, &rel)?;
        } else if kind.is_file() {
            left = write_file(&mut entry, dest, &rel, left)?;
        } else {
            return Err(PayloadError::Kind);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gzip tar of `(path, kind, mode, bytes)` entries, written header by header so that
    /// hostile paths get in.
    fn archive(entries: &[(&str, tar::EntryType, u32, &[u8])]) -> Vec<u8> {
        let enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut tb = tar::Builder::new(enc);
        for (path, kind, mode, bytes) in entries {
            let mut h = tar::Header::new_gnu();
            // set the raw name: `set_path` refuses `..`
            let name = path.as_bytes();
            h.as_old_mut().name[..name.len()].copy_from_slice(name);
            h.set_entry_type(*kind);
            h.set_mode(*mode);
            h.set_size(bytes.len() as u64);
            if kind.is_symlink() || kind.is_hard_link() {
                h.set_link_name("/etc/passwd").unwrap();
            }
            h.set_cksum();
            tb.append(&h, *bytes).unwrap();
        }
        tb.into_inner().unwrap().finish().unwrap()
    }

    const FILE: tar::EntryType = tar::EntryType::Regular;
    const DIR: tar::EntryType = tar::EntryType::Directory;

    #[test]
    fn files_and_directories_land_below_the_target_with_fixed_modes() {
        let dir = tempfile::tempdir().unwrap();
        let data = archive(&[
            ("./", DIR, 0o700, b""),
            ("./bin/", DIR, 0o700, b""),
            ("./bin/tool", FILE, 0o700, b"#!x"),
            ("assets/icon.svg", FILE, 0o600, b"<svg/>"),
        ]);
        unpack_app_payload(&data, dir.path(), PayloadLimits::APP).unwrap();
        let mode = |p: &str| {
            std::fs::metadata(dir.path().join(p))
                .unwrap()
                .permissions()
                .mode()
                & 0o7777
        };
        assert_eq!(std::fs::read(dir.path().join("bin/tool")).unwrap(), b"#!x");
        assert_eq!(
            (mode("bin"), mode("bin/tool"), mode("assets/icon.svg")),
            (0o755, 0o755, 0o644)
        );
    }

    #[test]
    fn paths_that_leave_the_target_are_refused() {
        for path in ["../evil", "a/../../evil", "/abs/evil"] {
            let dir = tempfile::tempdir().unwrap();
            let inner = dir.path().join("app");
            std::fs::create_dir(&inner).unwrap();
            let data = archive(&[(path, FILE, 0o644, b"x")]);
            assert_eq!(
                unpack_app_payload(&data, &inner, PayloadLimits::APP),
                Err(PayloadError::Path),
                "{path}"
            );
            assert!(!dir.path().join("evil").exists(), "{path}");
        }
    }

    #[test]
    fn links_devices_and_pipes_are_refused() {
        for kind in [
            tar::EntryType::Symlink,
            tar::EntryType::Link,
            tar::EntryType::Char,
            tar::EntryType::Block,
            tar::EntryType::Fifo,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let data = archive(&[("x", kind, 0o644, b"")]);
            assert_eq!(
                unpack_app_payload(&data, dir.path(), PayloadLimits::APP),
                Err(PayloadError::Kind)
            );
            assert!(std::fs::symlink_metadata(dir.path().join("x")).is_err());
        }
    }

    #[test]
    fn size_count_and_duplicates_are_bounded() {
        let small = PayloadLimits {
            max_bytes: 4,
            max_entries: 2,
        };
        let dir = tempfile::tempdir().unwrap();
        let big = archive(&[("a", FILE, 0o644, b"12345")]);
        assert_eq!(
            unpack_app_payload(&big, dir.path(), small),
            Err(PayloadError::TooLarge)
        );
        let dir = tempfile::tempdir().unwrap();
        let sum = archive(&[("a", FILE, 0o644, b"123"), ("b", FILE, 0o644, b"45")]);
        assert_eq!(
            unpack_app_payload(&sum, dir.path(), small),
            Err(PayloadError::TooLarge)
        );
        let dir = tempfile::tempdir().unwrap();
        let many = archive(&[
            ("a", FILE, 0o644, b""),
            ("b", FILE, 0o644, b""),
            ("c", FILE, 0o644, b""),
        ]);
        assert_eq!(
            unpack_app_payload(&many, dir.path(), small),
            Err(PayloadError::TooMany)
        );
        let dir = tempfile::tempdir().unwrap();
        let twice = archive(&[("a", FILE, 0o644, b"1"), ("a", FILE, 0o644, b"2")]);
        assert_eq!(
            unpack_app_payload(&twice, dir.path(), PayloadLimits::APP),
            Err(PayloadError::Io)
        );
        assert_eq!(
            unpack_app_payload(b"not gzip", dir.path(), PayloadLimits::APP),
            Err(PayloadError::Archive)
        );
    }

    #[test]
    fn a_file_where_a_directory_is_needed_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let data = archive(&[("a", FILE, 0o644, b"1"), ("a/b", FILE, 0o644, b"2")]);
        assert_eq!(
            unpack_app_payload(&data, dir.path(), PayloadLimits::APP),
            Err(PayloadError::Path)
        );
    }

    #[test]
    fn long_paths_are_taken_and_their_names_are_bounded() {
        let long = format!("{}/{}", "d".repeat(90), "f".repeat(90));
        let mut tb = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_size(2);
        h.set_mode(0o644);
        // longer than a header's name field: the builder writes a long-name entry first
        tb.append_data(&mut h, &long, &b"ok"[..]).unwrap();
        let plain = tb.into_inner().unwrap();
        let dir = tempfile::tempdir().unwrap();
        unpack_tar(&plain[..], dir.path(), PayloadLimits::APP).unwrap();
        assert_eq!(std::fs::read(dir.path().join(&long)).unwrap(), b"ok");
        // a "name" of a megabyte is refused before it is read into memory
        let huge = vec![b'n'; 1 << 20];
        let data = archive(&[
            ("././@LongLink", tar::EntryType::GNULongName, 0o644, &huge),
            ("x", FILE, 0o644, b"1"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            unpack_app_payload(&data, dir.path(), PayloadLimits::APP),
            Err(PayloadError::Path)
        );
        // a long name cannot smuggle a path out either
        let data = archive(&[
            (
                "././@LongLink",
                tar::EntryType::GNULongName,
                0o644,
                b"../evil\0",
            ),
            ("x", FILE, 0o644, b"1"),
        ]);
        assert_eq!(
            unpack_app_payload(&data, dir.path(), PayloadLimits::APP),
            Err(PayloadError::Path)
        );
    }
}
