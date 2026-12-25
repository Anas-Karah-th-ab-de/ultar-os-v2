//! `ultar-modelpack` – signed model packs for the helper (`ultar-llm`, `ultar-infer`) and the
//! voice control (`ultar-voiced`), installed at the first setup over the network or from a USB
//! stick (`docs/archiv/architecture/adr-modellpakete.md`).
//!
//! A pack is a **signed manifest** (`<id>.modelpack.toml` + detached `.sig`, domain
//! `ultar-modelpack-v1`, the Store's trusted keys) and its files cut into **parts** (at most
//! 1.5 GiB each, so every part fits a release asset of the delivery). Each part is named and
//! checked by its SHA-256, each whole file again by its own. The bytes may come from anywhere
//! (store server, stick, folder): only the hashes of the signed manifest decide.
//!
//! A pack carries **data only** (GGUF weights, the MTP subset, whisper weights). Programs
//! (`whisper`, `espeak-ng`, the graphics build of `ultar-llm`) come with the signed system
//! image or its updates, never with a model pack.
//!
//! | Module | Job |
//! |---|---|
//! | [`manifest`] | the manifest: tiers, files, parts, limits, parser and checks |
//! | [`sign`] | `ultar-modelpack-v1` signatures over the manifest body |
//! | [`choose`] | which pack fits a device (memory, graphics unit, free space) |
//! | [`store`] | staging parts with resume, assembling, atomic install, the record of installed packs |
//! | [`source`] | folder/stick source of parts and the search for packs on sticks |
//! | [`selection`] | the installer's choice for the assistant (`[models]` of `selection.toml`) |

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod choose;
pub mod manifest;
#[cfg(feature = "net")]
pub mod net;
pub mod selection;
pub mod sign;
pub mod source;
pub mod store;

pub use choose::{choose, Device, Fit, Gpu};
pub use manifest::{FileEntry, Manifest, Role, Tier};

/// Everything that can go wrong with a pack, as one plain error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The manifest is not well formed or breaks a limit (the reason, English, for logs).
    BadManifest(String),
    /// The signature blob cannot be read.
    BadSignature,
    /// No trusted key verifies the manifest.
    UnknownSigner,
    /// A part or a file does not hash to what the manifest pins.
    HashMismatch(String),
    /// A part or a file has another size than pinned.
    SizeMismatch(String),
    /// A part is not in the source.
    Missing(String),
    /// Not enough free space at the destination.
    NoSpace { need: u64, free: u64 },
    /// Input/output error (the text of the error).
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::BadManifest(r) => write!(f, "bad model pack manifest: {r}"),
            Error::BadSignature => write!(f, "model pack signature unreadable"),
            Error::UnknownSigner => write!(f, "model pack not signed by a trusted key"),
            Error::HashMismatch(w) => write!(f, "checksum differs: {w}"),
            Error::SizeMismatch(w) => write!(f, "size differs: {w}"),
            Error::Missing(w) => write!(f, "part missing: {w}"),
            Error::NoSpace { need, free } => {
                write!(f, "not enough space: need {need} bytes, {free} free")
            }
            Error::Io(e) => write!(f, "input/output: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}
