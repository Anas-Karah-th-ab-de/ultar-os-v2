//! Fetching the two files of a component into the person's Downloads area and checking them
//! before the service sees them.
//!
//! Every file is streamed into `<name>.part` while its SHA-256 is counted and becomes
//! `<name>` only when size and digest are the pinned ones. A download that broke off keeps
//! its `.part` and continues there next time (the part is hashed again first); one that
//! does not match is deleted. The archive is pinned twice: by the signed catalogue and by
//! the small file's own signed manifest – both must agree, and the small file's signature
//! must be valid for this device ([`check_signed`]), before the archive is fetched at all.

use super::segments::PARALLEL_MIN;
use super::{ComponentError, ComponentFiles};
use crate::error::{BackendError, SourceError, StoreError};
use crate::online::FetchError;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The id of a runtime component in its signed manifest.
pub const COMPONENT_ID: &str = "foreign.linux-runtime";
/// The largest archive the Store fetches (the signed size decides below it).
pub const MAX_ARCHIVE_BYTES: u64 = 8 << 30;

/// Where the files come from: the store server or the catalogue's folder.
pub trait FileSource {
    /// Streams the file `name` next to the catalogue into `sink`, from byte `from`, at most
    /// `max` bytes; answers the number of bytes written.
    fn read_file(
        &self,
        name: &str,
        from: u64,
        max: u64,
        sink: &mut dyn Write,
    ) -> Result<u64, FetchError>;

    /// The same source, when it can serve several reads at once (a large file is then
    /// fetched in pieces over several connections, `segments.rs`); `None`: one at a time.
    fn parallel(&self) -> Option<&(dyn FileSource + Sync)> {
        None
    }
}

/// How a fetch ended without the files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The person cancelled; a partial download stays for the next try.
    Cancelled,
    /// It failed.
    Failed(StoreError),
}

impl From<ComponentError> for Stop {
    fn from(e: ComponentError) -> Self {
        Self::Failed(StoreError::Backend(BackendError::Component(e)))
    }
}

fn mismatch() -> Stop {
    Stop::Failed(StoreError::Source(SourceError::PackageMismatch))
}

fn io() -> Stop {
    Stop::Failed(StoreError::Backend(BackendError::Io))
}

/// One file to fetch.
pub struct Wanted<'a> {
    /// Its plain name.
    pub name: &'a str,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256 (hex).
    pub sha256: &'a str,
}

/// A plain file name: nothing that leaves the folder.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// SHA-256 and length of a file (`None`: it cannot be read).
fn digest_of(path: &Path, hash: &mut Sha256) -> Option<u64> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            return Some(done);
        }
        hash.update(&buf[..n]);
        done += n as u64;
    }
}

/// Writes into the `.part` file, counts, hashes, reports and stops when cancelled.
struct Sink<'a> {
    file: std::fs::File,
    hash: Sha256,
    done: u64,
    total: u64,
    cancel: &'a AtomicBool,
    progress: &'a mut dyn FnMut(f32),
    shown: u64,
}

impl Write for Sink<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let n = self.file.write(buf)?;
        self.hash.update(&buf[..n]);
        self.done += n as u64;
        let percent = self.done.saturating_mul(100) / self.total.max(1);
        if percent != self.shown {
            self.shown = percent;
            (self.progress)(percent.min(100) as f32 / 100.0);
        }
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

/// Makes sure `dir/<name>` is the wanted file: there already, continued from its `.part`,
/// or fetched whole.
pub fn fetch_file(
    source: &dyn FileSource,
    dir: &Path,
    want: &Wanted<'_>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<(), Stop> {
    if !plain(want.name) {
        return Err(mismatch());
    }
    let (done, part) = (dir.join(want.name), dir.join(format!("{}.part", want.name)));
    let mut have = Sha256::new();
    if digest_of(&done, &mut have) == Some(want.size)
        && hex::encode(have.finalize()).eq_ignore_ascii_case(want.sha256)
    {
        return readable(&done);
    }
    let _ = std::fs::remove_file(&done);
    std::fs::create_dir_all(dir).map_err(|_| io())?;
    // a large file from a source that serves several reads at once: in pieces
    if let Some(parallel) = source.parallel().filter(|_| want.size >= PARALLEL_MIN) {
        use super::segments::{fetch_pieces, remove_pieces, Pieces};
        match fetch_pieces(parallel, dir, &part, want, cancel, progress) {
            Pieces::Joined => {
                std::fs::rename(&part, &done).map_err(|_| io())?;
                return readable(&done);
            }
            // the source cannot continue a file in the middle: in one piece below
            Pieces::NoRanges => remove_pieces(dir, want.name),
            Pieces::Broken => return Err(ComponentError::Download.into()),
            Pieces::Cancelled => return Err(Stop::Cancelled),
            Pieces::Mismatch => return Err(mismatch()),
            Pieces::Io => return Err(io()),
        }
    }
    // a part from an earlier try is continued; when the source cannot continue it, once more
    // from the beginning
    for fresh in [false, true] {
        if fresh {
            let _ = std::fs::remove_file(&part);
        }
        match fetch_part(source, &part, want, cancel, progress) {
            Ok(()) => {
                std::fs::rename(&part, &done).map_err(|_| io())?;
                return readable(&done);
            }
            Err(Attempt::Again) if !fresh => {}
            Err(Attempt::Again) => return Err(ComponentError::Download.into()),
            Err(Attempt::Stop(stop)) => return Err(stop),
        }
    }
    Err(ComponentError::Download.into())
}

/// The service `foreign` reads the files (its own user, the areas' group): the Store's cell
/// writes with umask 077, so a downloaded file was 0600 and the component „not accepted“
/// (G1, 17.12.2026). The area directory itself stays closed to everyone else (0770).
fn readable(path: &Path) -> Result<(), Stop> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).map_err(|_| io())
}

enum Attempt {
    /// The source could not continue the part: start again.
    Again,
    Stop(Stop),
}

fn fetch_part(
    source: &dyn FileSource,
    part: &Path,
    want: &Wanted<'_>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<(), Attempt> {
    let mut hash = Sha256::new();
    let mut from = digest_of(part, &mut hash).unwrap_or(0);
    if from > want.size {
        (hash, from) = (Sha256::new(), 0);
        let _ = std::fs::remove_file(part);
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(part)
        .map_err(|_| Attempt::Stop(io()))?;
    let mut sink = Sink {
        file,
        hash,
        done: from,
        total: want.size,
        cancel,
        progress,
        shown: u64::MAX,
    };
    let read = source.read_file(want.name, from, want.size - from, &mut sink);
    if cancel.load(Ordering::Relaxed) {
        return Err(Attempt::Stop(Stop::Cancelled));
    }
    match read {
        Ok(_) => {}
        // the connection broke: the part stays and is continued next time
        Err(FetchError::Unreachable) => return Err(Attempt::Stop(ComponentError::Download.into())),
        Err(FetchError::Io) => return Err(Attempt::Stop(io())),
        Err(FetchError::TooLarge) => {
            let _ = std::fs::remove_file(part);
            return Err(Attempt::Stop(mismatch()));
        }
        Err(FetchError::Status(_)) if from > 0 => return Err(Attempt::Again),
        Err(FetchError::Status(_)) => {
            let _ = std::fs::remove_file(part);
            return Err(Attempt::Stop(ComponentError::Download.into()));
        }
    }
    let digest = hex::encode(sink.hash.finalize());
    if sink.done != want.size || !digest.eq_ignore_ascii_case(want.sha256) {
        let _ = std::fs::remove_file(part);
        return Err(Attempt::Stop(mismatch()));
    }
    sink.file.sync_all().map_err(|_| Attempt::Stop(io()))
}

/// What the small file's signed manifest says.
#[derive(Deserialize)]
struct Signed {
    id: String,
    component: SignedArchive,
}

#[derive(Deserialize)]
struct SignedArchive {
    archive: String,
    size: u64,
    sha256: String,
}

/// Checks the small file: its signature against the device's trusted keys, and that its
/// signed manifest pins the same archive as the signed catalogue.
pub fn check_signed(uap: &Path, trusted: &Path, files: &ComponentFiles) -> Result<(), Stop> {
    let signed = ultar_pkg::verify_signed(uap, trusted)
        .map_err(|_| Stop::from(ComponentError::Signature))?;
    let manifest: Signed = std::str::from_utf8(&signed.bytes)
        .ok()
        .and_then(|text| toml::from_str(text).ok())
        .ok_or_else(mismatch)?;
    let same = manifest.id == COMPONENT_ID
        && manifest.component.archive == files.archive
        && manifest.component.size == files.size_archive
        && manifest
            .component
            .sha256
            .eq_ignore_ascii_case(&files.sha256_archive);
    same.then_some(()).ok_or_else(mismatch)
}

/// Removes both files of a component (and their parts) from the Downloads area.
pub fn remove_files(dir: &Path, files: &ComponentFiles) {
    for name in [&files.package, &files.archive] {
        if plain(name) {
            let _ = std::fs::remove_file(dir.join(name));
            let _ = std::fs::remove_file(dir.join(format!("{name}.part")));
            super::segments::remove_pieces(dir, name);
        }
    }
}

/// Fetches and checks both files of a component into `dir`; `phase(true)` when the checks
/// begin, `progress` with the fraction of the archive.
pub fn fetch_component(
    source: &dyn FileSource,
    dir: &Path,
    trusted: &Path,
    files: &ComponentFiles,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<(), Stop> {
    if files.size_archive > MAX_ARCHIVE_BYTES {
        return Err(mismatch());
    }
    let small = Wanted {
        name: &files.package,
        size: files.size_package,
        sha256: &files.sha256,
    };
    fetch_file(source, dir, &small, cancel, &mut |_| {})?;
    if let Err(stop) = check_signed(&dir.join(&files.package), trusted, files) {
        remove_files(dir, files);
        return Err(stop);
    }
    let archive = Wanted {
        name: &files.archive,
        size: files.size_archive,
        sha256: &files.sha256_archive,
    };
    fetch_file(source, dir, &archive, cancel, progress)
}

/// A folder as a source (a stick or folder with the catalogue: the files are copied).
pub struct FolderSource<'a>(pub &'a Path);

impl FileSource for FolderSource<'_> {
    fn read_file(
        &self,
        name: &str,
        from: u64,
        max: u64,
        sink: &mut dyn Write,
    ) -> Result<u64, FetchError> {
        use std::io::Seek;
        let mut file =
            std::fs::File::open(self.0.join(name)).map_err(|_| FetchError::Status(404))?;
        file.seek(std::io::SeekFrom::Start(from))
            .map_err(|_| FetchError::Io)?;
        let n = std::io::copy(&mut file.take(max.saturating_add(1)), sink)
            .map_err(|_| FetchError::Io)?;
        if n > max {
            return Err(FetchError::TooLarge);
        }
        Ok(n)
    }
}
