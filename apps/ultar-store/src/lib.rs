//! `ultar-store` – the Ultar Store app (DESKTOP-SPEC §7.3, boards Store, SurfaceStates,
//! CompactStore, CompactStoreApp).
//!
//! The store discovers, searches, installs, updates and removes components from a **local
//! signed catalogue** (offline first; a USB stick or folder can be a catalogue source).
//! Nothing in here contacts the network, and the layers rules of `tools/check-layers.toml`
//! hold: the app uses only `platform/ultar-ui`, `system/core/ultar-bus` (client),
//! `system/core/ultar-i18n` and `system/core/ultar-brand`.
//!
//! | Module | Job |
//! |---|---|
//! | [`catalog`] | the catalogue data: apps, permissions in plain words, categories, file types |
//! | [`online`] | the store server as a catalogue source (signed, cached, offline first) |
//! | [`source`] | [`source::CatalogSource`]: where a catalogue comes from (file, embedded, tests) |
//! | [`search`] | tolerant search over name, description and file type (Arabic insensitive) |
//! | [`state`], [`action`], [`update`] | the UI-independent model: every page, every state, every click |
//! | [`component`] | runtime components („Linux programs“, „Windows programs“, „Android apps“): download, check, hand-over |
//! | [`backend`] | the one place that talks to the rest of the system (bus `launcher.*`, files) |
//! | [`patience`] | how long the launcher's answer may take before the board's lines stand in for it |
//! | [`pkgcache`] | the Store's own loaded package files: removed after installing, swept at the start, offered when space is short |
//! | [`view`] | the screens: desktop and compact, built with `ultar-ui` widgets only |
//! | [`i18n`] | the catalogs (Arabic first) |

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod action;
#[cfg(feature = "bus")]
pub mod ask;
pub mod backend;
pub mod catalog;
pub mod component;
pub mod deeplink;
pub mod error;
#[cfg(feature = "bus")]
pub mod follow;
pub mod i18n;
pub mod online;
#[cfg(feature = "online")]
pub mod online_https;
pub mod patience;
pub mod pkgcache;
pub mod scripted;
pub mod search;
#[cfg(all(feature = "bus", feature = "online"))]
pub mod service;
pub mod settings;
pub mod signature;
pub mod source;
#[cfg(feature = "bus")]
pub mod space;
pub mod state;
pub mod sticks;
pub mod update;
pub mod versions;
pub mod view;
pub mod watch;

/// Re-export so the binary and tests import one type; this app uses no other
/// event type.
pub use ultar_ui::event;

/// The catalogue that ships with the system image (read-only; a stick or an
/// update replaces it via `ULTAR_STORE_CATALOG`). It lists no app: every entry comes from a
/// signed catalogue that really offers its package.
pub const BUILT_IN_CATALOG: &str = include_str!("../assets/ultar-catalog.toml");

/// Sample entries for the unit tests (`tests/fixtures/sample-catalog.toml`, not shipped).
#[cfg(test)]
pub(crate) const SAMPLE_CATALOG: &str = include_str!("../tests/fixtures/sample-catalog.toml");

pub use state::Store;

/// The Store's own data area: `ULTAR_STORE_DATA` when set (tests, tools), else the `HOME`
/// the launcher gives every app (its data directory; `/data` inside its cell). The online
/// catalogue cache and the error reports live there. `None` when neither is set.
pub fn data_dir() -> Option<std::path::PathBuf> {
    ["ULTAR_STORE_DATA", "HOME"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .map(std::path::PathBuf::from)
}
