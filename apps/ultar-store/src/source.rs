//! Where a catalogue comes from (DESKTOP-SPEC §7.3 "Offline-Quelle").
//!
//! Local sources never contact the internet; the optional online source
//! ([`crate::online`], feature `online`) fetches the same signed files over HTTPS and keeps a
//! verified copy, so it always falls back to them. A catalogue is a TOML body plus a detached
//! Ed25519 signature, verified against the trusted keys of the device.
//!
//! The data model, the signature check and the file source ([`FileCatalogSource`]) live in the
//! shared crate `ultar-catalog` (`system/core/ultar-catalog`), which the shell's overview search
//! uses too; this module re-exports them and adds the Store's own sources: the [`CatalogSource`]
//! trait (with package download), the embedded image catalogue and the stick discovery.

use crate::catalog::Catalog;
use crate::error::SourceError;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub use crate::signature::{
    catalog_message, key_id, sign_catalog, signature_blob, verify_signature, CATALOG_MAGIC,
};
pub use ultar_catalog::source::{
    trusted_dir_from_env, FileCatalogSource, LoadedCatalog, CATALOG_FILE, CATALOG_SIG_SUFFIX,
    MAX_CATALOG_BYTES,
};

/// A source of catalogues: the built-in one, a folder, a USB stick, or a test double.
///
/// Implementations must never block on the network (there is none) and must classify
/// failures as [`SourceError`] so the model can show offline/error correctly.
pub trait CatalogSource: Send + Sync {
    /// Human-readable name of the source (data, e.g. a volume label).
    fn name(&self) -> String;
    /// Loads and parses the catalogue.
    fn load(&self) -> Result<LoadedCatalog, SourceError>;

    /// Whether the last [`CatalogSource::load`] is what the source offers now; `false`: its
    /// server did not answer, and the catalogue is an earlier copy or the image's own.
    fn reached(&self) -> bool {
        true
    }

    /// Makes sure the package file at `path` (built from [`LoadedCatalog::dir`] and the entry's
    /// `package`) is present before it goes to the launcher. Local sources have every file
    /// already; the online source downloads it and checks it against the signed catalogue.
    ///
    /// `watch` follows a download: the loaded share, the person's cancel and whether the
    /// disk ran full. A cancelled download answers an error; the caller reads the cancel
    /// flag to tell it from a failure.
    fn ensure_package(
        &self,
        _path: &Path,
        _watch: &mut PackageWatch<'_>,
    ) -> Result<(), SourceError> {
        Ok(())
    }

    /// Streams a file that lies next to the catalogue (a runtime component's small file or
    /// its archive) into `sink`: from byte `from`, at most `max` bytes. Nothing read this
    /// way is trusted: [`crate::component::fetch`] checks size and SHA-256 against the
    /// signed catalogue. A source without such files answers "not found".
    fn read_file(
        &self,
        _name: &str,
        _from: u64,
        _max: u64,
        _sink: &mut dyn std::io::Write,
    ) -> Result<u64, crate::online::FetchError> {
        Err(crate::online::FetchError::Status(404))
    }
}

/// What follows the download of one app package ([`CatalogSource::ensure_package`]).
#[derive(Default)]
pub struct PackageWatch<'a> {
    /// Set by the window when the person cancels: the download stops at the next block.
    pub cancel: Option<&'a AtomicBool>,
    /// Told the loaded share (0.0 … 1.0) once per percent – only when the signed catalogue
    /// names the size (`size_download`); without it nothing is reported, never a guess.
    pub progress: Option<&'a mut dyn FnMut(f32)>,
    /// Set by the source when writing the package stopped because the disk is full.
    pub disk_full: bool,
}

impl PackageWatch<'_> {
    /// Did the person cancel?
    pub fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|c| c.load(Ordering::Relaxed))
    }
}

/// A catalogue source as the place a runtime component's files come from.
pub struct SourceFiles<'a>(pub &'a dyn CatalogSource);

impl crate::component::fetch::FileSource for SourceFiles<'_> {
    fn read_file(
        &self,
        name: &str,
        from: u64,
        max: u64,
        sink: &mut dyn std::io::Write,
    ) -> Result<u64, crate::online::FetchError> {
        self.0.read_file(name, from, max, sink)
    }

    // Pieces over several connections stay off until they pass on a device: on G1 (18.12.2026)
    // joining the 659-MB Windows component failed twice with „could not read or write the
    // file“, the one stream before had brought the 254-MB Linux component in whole.
    fn parallel(&self) -> Option<&(dyn crate::component::fetch::FileSource + Sync)> {
        None
    }
}

/// The shared file source is one of the Store's catalogue sources (local files are already
/// present, so `ensure_package` does nothing).
impl CatalogSource for FileCatalogSource {
    fn name(&self) -> String {
        FileCatalogSource::name(self)
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        FileCatalogSource::load(self)
    }

    fn read_file(
        &self,
        name: &str,
        from: u64,
        max: u64,
        sink: &mut dyn std::io::Write,
    ) -> Result<u64, crate::online::FetchError> {
        use crate::component::fetch::{FileSource, FolderSource};
        FolderSource(self.dir()).read_file(name, from, max, sink)
    }
}

/// The catalogue that ships in the system image (read-only, trusted by being signed
/// into the image; loaded from the compiled-in file).
pub struct EmbeddedCatalogSource {
    name: &'static str,
    body: &'static str,
}

impl EmbeddedCatalogSource {
    /// The built-in source of the device catalogue.
    pub const fn new(name: &'static str, body: &'static str) -> Self {
        Self { name, body }
    }
}

impl CatalogSource for EmbeddedCatalogSource {
    fn name(&self) -> String {
        self.name.to_string()
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        let catalog = Catalog::parse(self.body)?;
        Ok(LoadedCatalog {
            catalog,
            verified: true,
            signer: None,
            dir: None,
        })
    }
}

/// What is known of the drive a source lies on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnDrive {
    /// What it is: `usb`, `card` or `disk`.
    pub kind: &'static str,
    /// Its label (data); empty when it has none.
    pub label: String,
    /// Its size in bytes; 0 when it is not known.
    pub bytes: u64,
}

/// A drive nobody told of: a USB drive, that is what the page is about.
impl Default for OnDrive {
    fn default() -> Self {
        Self {
            kind: "usb",
            label: String::new(),
            bytes: 0,
        }
    }
}

impl OnDrive {
    /// The name it is shown with, the same as everywhere.
    pub fn called(&self, tr: &ultar_i18n::Translator) -> String {
        ultar_i18n::units::drive_name(self.kind, &self.label, self.bytes, tr)
    }
}

/// One source found on the machine for the "Offline sources" page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundSource {
    /// The drive it lies on. Its folder has the kernel's name (`usb0-2048`), which says nothing.
    pub drive: OnDrive,
    /// Where to read it from.
    pub dir: PathBuf,
    /// Whether a catalogue signed by a trusted key is there (checked, not only found).
    pub has_catalog: bool,
    /// Why the catalogue there cannot be used.
    pub refused: Option<SourceError>,
}

/// Package files (`.uap`) sitting in a source directory, by name (shown on
/// the "Install from a file" page; the launcher re-verifies every signature).
pub fn package_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".uap") {
            out.push(name);
        }
    }
    out.sort();
    out
}

/// Lists removable media carrying a catalogue: every subdirectory of `media_dir`
/// that holds [`CATALOG_FILE`] (the mounted stick layout). Each is checked against the keys in
/// `trusted`: the page says "signed and trusted" of nothing else (until 23.12.2026 it said so of
/// every folder with a signature file).
pub fn find_sources(media_dir: &Path, trusted: &Path) -> Vec<FoundSource> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(media_dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let dir = entry.path();
        if dir.join(CATALOG_FILE).is_file() {
            let loaded = FileCatalogSource::new(&dir, trusted).load();
            out.push(FoundSource {
                drive: OnDrive::default(),
                dir,
                has_catalog: loaded.is_ok(),
                refused: loaded.err(),
            });
        }
    }
    out.sort_by(|a, b| a.dir.cmp(&b.dir));
    out
}

/// The catalogue source the environment asks for (the window and the background service use
/// the same): the stick/folder of `ULTAR_STORE_CATALOG` if set, else the store server
/// (`ULTAR_STORE_URL`, verified, cached in the Store's data area, offline first), else – also
/// with `ULTAR_STORE_OFFLINE=1` – the catalogue built into the image.
#[cfg(feature = "online")]
pub fn from_env() -> std::sync::Arc<dyn CatalogSource> {
    use crate::online::{self, OnlineCatalogSource, UreqFetch};
    use std::sync::Arc;
    let trusted = trusted_dir_from_env();
    if let Ok(dir) = std::env::var("ULTAR_STORE_CATALOG") {
        return Arc::new(FileCatalogSource::new(dir, trusted));
    }
    let image: Arc<dyn CatalogSource> =
        Arc::new(EmbeddedCatalogSource::new("image", crate::BUILT_IN_CATALOG));
    if std::env::var("ULTAR_STORE_OFFLINE").is_ok_and(|v| v == "1") {
        return image;
    }
    let (Some(data), Some(fetch)) = (crate::data_dir(), UreqFetch::new()) else {
        return image;
    };
    let url = std::env::var("ULTAR_STORE_URL").unwrap_or_else(|_| online::DEFAULT_URL.to_string());
    match OnlineCatalogSource::new(
        &url,
        data.join(crate::pkgcache::CACHE_DIR),
        trusted,
        Box::new(fetch),
        Arc::clone(&image),
    ) {
        Ok(source) => Arc::new(source),
        Err(_) => image,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "ultar-store-test-{}-{}-{}",
            tag,
            std::process::id(),
            {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                N.fetch_add(1, Ordering::SeqCst)
            }
        ));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn embedded_source_parses_the_built_in_catalog() {
        let src = EmbeddedCatalogSource::new("image", crate::BUILT_IN_CATALOG);
        let loaded = src.load().unwrap();
        assert!(loaded.verified);
        // the image ships no entry that cannot be installed
        assert!(loaded.catalog.apps.is_empty());
        assert!(loaded.catalog.components.is_empty());
    }

    #[test]
    fn find_sources_lists_sticks_with_a_catalog_and_package_files() {
        let media = unique_dir("media");
        let stick = media.join("USB");
        std::fs::create_dir_all(&stick).unwrap();
        let body = crate::BUILT_IN_CATALOG;
        std::fs::write(stick.join(CATALOG_FILE), body).unwrap();
        let key = ed25519_dalek::SigningKey::from_bytes(&[4u8; 32]);
        let sig = sign_catalog(body.as_bytes(), &key);
        std::fs::write(
            stick.join(format!("{CATALOG_FILE}{CATALOG_SIG_SUFFIX}")),
            sig,
        )
        .unwrap();
        let trusted = media.join("keys");
        std::fs::create_dir_all(&trusted).unwrap();
        std::fs::write(stick.join("tool.uap"), "z").unwrap();
        std::fs::create_dir_all(media.join("EMPTY")).unwrap();
        // a signature nobody here trusts is no "signed and trusted"
        let found = find_sources(&media, &trusted);
        assert_eq!(found.len(), 1);
        assert!(!found[0].has_catalog && found[0].refused.is_some());
        let public = hex::encode(key.verifying_key().to_bytes());
        std::fs::write(trusted.join("probe.ed25519"), public).unwrap();
        let found = find_sources(&media, &trusted);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].dir, stick);
        // the folder is no name for a person: without the bus it is some USB drive
        assert_eq!(found[0].drive, OnDrive::default());
        assert_eq!(found[0].refused, None);
        assert!(found[0].has_catalog);
        let files = package_files(&stick);
        assert_eq!(files, vec!["tool.uap".to_string()]);
        std::fs::remove_dir_all(&media).unwrap();
    }
}
