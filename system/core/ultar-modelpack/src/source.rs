//! Where the parts come from. The bytes are never trusted: every part is checked against the
//! signed manifest when it arrives ([`crate::store::Store::receive`]).
//!
//! * [`FolderSource`]: a folder or a USB stick that holds the parts by their SHA-256.
//! * `net::Server` (feature `net`): the store server, HTTP `Range` for resume.
//!
//! A stick holds `ultar-models/<id>.modelpack.toml`, its `.sig` and the parts next to them.

use crate::manifest::{is_sha256, Manifest, SUFFIX};
use crate::store::open_at;
use crate::Error;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The folder on a stick or in a download area that holds packs.
pub const STICK_FOLDER: &str = "ultar-models";

/// A source of parts.
pub trait Source {
    /// The bytes of part `sha256` from `offset` on.
    fn open(&self, sha256: &str, offset: u64) -> Result<Box<dyn Read>, Error>;
}

/// Parts as files named by their SHA-256 in one folder.
pub struct FolderSource(pub PathBuf);

impl Source for FolderSource {
    fn open(&self, sha256: &str, offset: u64) -> Result<Box<dyn Read>, Error> {
        if !is_sha256(sha256) {
            return Err(Error::Missing(sha256.to_owned()));
        }
        Ok(Box::new(open_at(&self.0.join(sha256), offset)?))
    }
}

/// A pack found on a stick or in a folder: where, what, and who signed it.
#[derive(Debug, Clone)]
pub struct Found {
    /// The folder with the manifest and the parts.
    pub dir: PathBuf,
    /// The checked manifest.
    pub manifest: Manifest,
    /// Id of the key that signed it.
    pub signer: String,
    /// The server that has it (`net::Server`); `None`: it lies in `dir`.
    pub server: Option<String>,
}

/// Every signed pack in `<dir>/ultar-models/` and in `<media>/<stick>/ultar-models/` for each
/// stick below `media` (one level, symlinks not followed). Unsigned or damaged manifests are
/// skipped and answered as reasons, so the setup can say why a stick shows nothing.
pub fn find(media: &Path, trusted: &Path) -> (Vec<Found>, Vec<(PathBuf, Error)>) {
    let mut dirs = vec![media.join(STICK_FOLDER)];
    if let Ok(rd) = std::fs::read_dir(media) {
        for e in rd.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(e.path().join(STICK_FOLDER));
            }
        }
    }
    let mut found = Vec::new();
    let mut bad = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().ends_with(SUFFIX))
            .collect();
        names.sort();
        for path in names {
            match crate::sign::load(&path, trusted) {
                Ok((manifest, signer)) => found.push(Found {
                    dir: dir.clone(),
                    manifest,
                    signer,
                    server: None,
                }),
                Err(e) => bad.push((path, e)),
            }
        }
    }
    (found, bad)
}
