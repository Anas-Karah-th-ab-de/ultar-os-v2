//! Catalog parts and language packs.
//!
//! Every program part (a crate with a `locales/` folder) is a [`Part`]: its Arabic and English
//! catalogs are built into the program, every other language is read at run time from the
//! language's pack, `<pack>/<part>.ftl` (the pack folder comes from [`crate::registry`]). A
//! language is therefore added without building anything: install the pack folder, done.
//!
//! Packs are distributed like theme packs: inside a signed `.uap` package (kind `locale`) that
//! `ultar-pkg` verifies against the trusted keys before it unpacks the folder to
//! `/data/ultar/locales/<tag>/`; shipped packs come with the signed system image. This module
//! never reads a pack the package system did not put there.
//!
//! Debug builds also read `<crate>/locales/<tag>.ftl` of the source tree for a part whose pack
//! file is missing (development and tests, so German keeps working without an installed pack).

use crate::catalog::Catalog;
use crate::lang::Lang;

/// One program part's catalogs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// Name of the part = name of its file in a pack (`<name>.ftl`), the crate's package name.
    pub name: &'static str,
    /// Built-in Arabic catalog source.
    pub ar: &'static str,
    /// Built-in English catalog source.
    pub en: &'static str,
    /// Debug builds: the part's `locales/` folder in the source tree.
    pub dev_dir: Option<&'static str>,
}

impl Part {
    /// The built-in source of `lang` (`None` for languages that come as packs).
    pub fn built_in(&self, lang: Lang) -> Option<&'static str> {
        if lang == Lang::Ar {
            Some(self.ar)
        } else if lang == Lang::En {
            Some(self.en)
        } else {
            None
        }
    }
}

/// Helper of [`part!`]: the source folder only in debug builds.
pub const fn dev_dir(debug: bool, dir: &'static str) -> Option<&'static str> {
    if debug {
        Some(dir)
    } else {
        None
    }
}

/// The [`Part`] of the calling crate: `part!()` takes `locales/{ar,en}.ftl` of the crate and its
/// package name; `part!("name", "relative/locales")` names another crate's folder (relative to
/// the calling crate) and that crate's package name.
#[macro_export]
macro_rules! part {
    () => {
        $crate::part!(env!("CARGO_PKG_NAME"), "locales")
    };
    ($name:expr, $dir:literal) => {
        $crate::packs::Part {
            name: $name,
            ar: include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $dir, "/ar.ftl")),
            en: include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $dir, "/en.ftl")),
            dev_dir: $crate::packs::dev_dir(
                cfg!(debug_assertions),
                concat!(env!("CARGO_MANIFEST_DIR"), "/", $dir),
            ),
        }
    };
}

#[cfg(feature = "std")]
mod disk {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    /// Largest catalog file read from a pack.
    pub const MAX_FTL_BYTES: u64 = 1 << 20;

    static CACHE: Mutex<BTreeMap<PathBuf, Option<Catalog>>> = Mutex::new(BTreeMap::new());

    fn read_catalog(file: &Path) -> Option<Catalog> {
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = cache.get(file) {
            return known.clone();
        }
        let parsed = std::fs::metadata(file)
            .ok()
            .filter(|m| m.is_file() && m.len() <= MAX_FTL_BYTES)
            .and_then(|_| std::fs::read_to_string(file).ok())
            .and_then(|text| Catalog::parse(&text).ok());
        cache.insert(file.to_path_buf(), parsed.clone());
        parsed
    }

    /// The catalog of `part` in `lang` from the language's pack (or, in debug builds, from the
    /// source tree). `None` for built-in languages, unavailable languages and missing or broken
    /// files – the translator then falls back to English and Arabic.
    pub fn pack_catalog(lang: Lang, part: &Part) -> Option<Catalog> {
        if lang.is_built_in() || !lang.is_available() {
            return None;
        }
        let file = format!("{}.ftl", part.name);
        let from_pack = crate::registry::dir(lang).and_then(|dir| read_catalog(&dir.join(&file)));
        from_pack.or_else(|| {
            let dev = part.dev_dir?;
            read_catalog(&Path::new(dev).join(format!("{}.ftl", lang.code())))
        })
    }

    /// Drops the parsed pack files (after packs were installed, removed or rescanned).
    pub fn forget_cached() {
        CACHE.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

#[cfg(feature = "std")]
pub use disk::{forget_cached, pack_catalog, MAX_FTL_BYTES};

/// Without `std` there are no packs.
#[cfg(not(feature = "std"))]
pub fn pack_catalog(_lang: Lang, _part: &Part) -> Option<Catalog> {
    None
}
