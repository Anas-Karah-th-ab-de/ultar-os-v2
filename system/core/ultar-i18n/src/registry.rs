//! The language registry: which languages exist in this process and where their packs lie.
//!
//! Slot 0 is Arabic and slot 1 English (built in, always available); slot 2 is German, whose
//! catalogs come as a pack like every other language. Packs are folders `<root>/<tag>/` with a
//! `lang.toml` and one `<part>.ftl` per program part (`docs/archiv/integration/sprachpakete.md`). The
//! roots are [`DATA_DIR`] (installed from the Store or USB, wins) and [`SYSTEM_DIR`] (shipped
//! in the image); debug builds also read the packs of the source tree (`rootfs/…`).
//!
//! Slots are never reused: a removed pack keeps its handle but is no longer available, so a
//! stored [`Lang`] can never point at another language.

use crate::lang::Lang;
use crate::langinfo::{LangInfo, ARABIC, ENGLISH, GERMAN};

/// Packs installed by the person (Store, USB); a pack here wins over a shipped one.
pub const DATA_DIR: &str = "/data/ultar/locales";
/// Packs shipped with the system image.
pub const SYSTEM_DIR: &str = "/usr/share/ultar/locales";
/// The roots searched for packs, in priority order.
pub const DIRS: [&str; 2] = [DATA_DIR, SYSTEM_DIR];

const BUILT_IN: [&LangInfo; 3] = [&ARABIC, &ENGLISH, &GERMAN];
const ALIASES: [(&str, &str); 4] = [("ara", "ar"), ("eng", "en"), ("deu", "de"), ("ger", "de")];

/// Turns `ar_SY.UTF-8`, ` "en-US" ` or `de_DE@euro` into candidate tags, longest first
/// (`ar-SY`, `ar`).
fn candidates(text: &str) -> impl Iterator<Item = alloc::string::String> {
    let cleaned = text.trim().trim_matches(|c| c == '"' || c == '\'');
    let head = cleaned
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .replace('_', "-");
    let parts: alloc::vec::Vec<alloc::string::String> =
        head.split('-').map(alloc::string::String::from).collect();
    let ok = crate::langinfo::valid_tag(&head);
    (1..=parts.len())
        .rev()
        .filter(move |_| ok)
        .map(move |n| parts[..n].join("-"))
        .map(|tag| {
            ALIASES
                .iter()
                .find(|(alias, _)| alias.eq_ignore_ascii_case(&tag))
                .map_or(tag, |(_, real)| alloc::string::String::from(*real))
        })
}

#[cfg(feature = "std")]
#[path = "registry_std.rs"]
mod imp;

#[cfg(not(feature = "std"))]
mod imp {
    //! Without `std` there are no packs: only the built-in descriptions.
    use super::*;
    use alloc::vec::Vec;

    pub fn info(lang: Lang) -> &'static LangInfo {
        BUILT_IN.get(lang.index()).copied().unwrap_or(&ENGLISH)
    }

    pub fn is_available(lang: Lang) -> bool {
        lang.is_built_in()
    }

    pub fn find(text: &str) -> Option<Lang> {
        candidates(text).find_map(|tag| {
            Lang::BUILT_IN
                .into_iter()
                .find(|lang| info(*lang).tag.eq_ignore_ascii_case(&tag))
        })
    }

    pub fn available() -> Vec<Lang> {
        Lang::BUILT_IN.to_vec()
    }
}

#[cfg(feature = "std")]
pub use imp::{dir, refresh, register_dir, rescan, PackError};

/// The description of a language.
pub fn info(lang: Lang) -> &'static LangInfo {
    imp::info(lang)
}

/// `true` if the language is built in or its pack is installed.
pub fn is_available(lang: Lang) -> bool {
    imp::is_available(lang)
}

/// The available language named by a tag or POSIX locale name.
pub fn find(text: &str) -> Option<Lang> {
    imp::find(text)
}

/// Every available language: Arabic, English, then packs sorted by tag.
pub fn available() -> alloc::vec::Vec<Lang> {
    imp::available()
}
