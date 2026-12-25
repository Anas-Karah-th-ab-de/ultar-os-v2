//! Font packs: fonts for a script that is not built in, read at run time
//! (`docs/archiv/integration/sprachpakete.md`, "Schriftpakete").
//!
//! The embedded fonts cover Arabic (Noto Naskh/Kufi/Sans Arabic) and – with Noto Sans and Noto Sans
//! Mono – Latin, Greek and Cyrillic. Every other script comes as a pack: a folder
//! `<root>/<Script>/` (ISO 15924, `Hebr`, …) with up to [`MAX_FILES`] font files (`.ttf`, `.otf`,
//! static instances) and their licence. A language names its script in its `lang.toml`; the text
//! engine loads the script's pack the first time it lays out text of such a language, and its
//! faces join the end of the fallback chain for every character the embedded faces lack.
//!
//! Text of another script than the language's (a Hebrew name in an Arabic list) loads that
//! script's pack too, if it is installed ([`scripts_of`]); without a pack the character shows
//! as "missing". Emoji are the pack `Zsye`, drawn in their own colours (`colour.rs`) and read only when
//! a text has one (`emoji.rs`); symbols and the older emoticons come with the pack `Zsym`.
//! [`drawable`] tells what can be shown.
//!
//! Packs are installed like language packs (signed package, kind `font`, unpacked by the package
//! system into [`DATA_DIR`]); this module never reads anything the package system did not put
//! there. Every file is read once per process and kept (the faces borrow it for the program's
//! life), at most [`crate::text::FontId::PACK_SLOTS`] files in all.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Packs installed by the person (Store, USB); a pack here wins over a shipped one.
pub const DATA_DIR: &str = "/data/ultar/fonts";
/// Packs shipped with the system image.
pub const SYSTEM_DIR: &str = "/usr/share/ultar/fonts";
/// The packs of the source tree, read by debug builds (tests, development).
const DEV_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/packs");
/// Most font files of one pack.
pub const MAX_FILES: usize = 8;
/// Largest font file read.
pub const MAX_FILE_BYTES: u64 = 8 << 20;
/// The pack of the emoji.
pub const EMOJI: &str = "Zsye";
/// Scripts the embedded fonts cover completely: no pack needed.
pub const BUILT_IN_SCRIPTS: [&str; 4] = ["Arab", "Latn", "Grek", "Cyrl"];

/// One font file of a pack, kept for the life of the process.
#[derive(Debug, Clone, Copy)]
pub struct PackFont {
    /// The script folder it came from.
    pub script: &'static str,
    /// Its file name.
    pub file: &'static str,
    /// Its bytes.
    pub bytes: &'static [u8],
}

/// Every pack file read in this process, in slot order (the slot is its [`super::FontId`]).
static LOADED: Mutex<Vec<PackFont>> = Mutex::new(Vec::new());

/// `true` for an ISO 15924 code: four ASCII letters, the first upper case.
pub fn valid_script(script: &str) -> bool {
    let b = script.as_bytes();
    b.len() == 4 && b[0].is_ascii_uppercase() && b[1..].iter().all(u8::is_ascii_lowercase)
}

/// `true` when the embedded fonts cover the script.
pub fn built_in(script: &str) -> bool {
    BUILT_IN_SCRIPTS.contains(&script)
}

/// The folders searched for the pack of `script`, in priority order.
pub fn folders(script: &str) -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from(DATA_DIR), PathBuf::from(SYSTEM_DIR)];
    if cfg!(debug_assertions) {
        roots.push(PathBuf::from(DEV_DIR));
    }
    roots.into_iter().map(|root| root.join(script)).collect()
}

/// Slots kept free for the pack of the person's own language.
const RESERVED: usize = 3;

/// `true` while text of another script may load a pack.
pub(super) fn room_for_others() -> bool {
    let used = LOADED.lock().unwrap_or_else(PoisonError::into_inner).len();
    used + RESERVED < super::FontId::PACK_SLOTS
}

/// The packs that may hold `ch`, in the order to look (empty: a character of the embedded
/// scripts, or of a script no pack is named for).
pub fn scripts_of(ch: char) -> &'static [&'static str] {
    match u32::from(ch) {
        0..=0x052F | 0x0600..=0x06FF | 0x0750..=0x077F | 0x0870..=0x08FF => &[],
        0x0531..=0x058F | 0xFB13..=0xFB17 => &["Armn"],
        0x0591..=0x05F4 | 0xFB1D..=0xFB4F => &["Hebr"],
        0x0700..=0x074F | 0x0860..=0x086A => &["Syrc"],
        0x0780..=0x07B1 => &["Thaa"],
        0x07C0..=0x07FF => &["Nkoo"],
        0x0900..=0x097F | 0xA8E0..=0xA8FF => &["Deva"],
        0x0980..=0x09FE => &["Beng"],
        0x0A01..=0x0A76 => &["Guru"],
        0x0A81..=0x0AFF => &["Gujr"],
        0x0B01..=0x0B77 => &["Orya"],
        0x0B82..=0x0BFA => &["Taml"],
        0x0C00..=0x0C7F => &["Telu"],
        0x0C80..=0x0CF3 => &["Knda"],
        0x0D00..=0x0D7F => &["Mlym"],
        0x0D81..=0x0DF4 => &["Sinh"],
        0x0E01..=0x0E5B => &["Thai"],
        0x0E81..=0x0EDF => &["Laoo"],
        0x0F00..=0x0FDA => &["Tibt"],
        0x1000..=0x109F | 0xA9E0..=0xA9FE | 0xAA60..=0xAA7F => &["Mymr"],
        0x10A0..=0x10FF | 0x1C90..=0x1CBF | 0x2D00..=0x2D2D => &["Geor"],
        0x1200..=0x139F | 0x2D80..=0x2DDE | 0xAB01..=0xAB2E => &["Ethi"],
        0x1780..=0x17F9 | 0x19E0..=0x19FF => &["Khmr"],
        0x1800..=0x18AA => &["Mong"],
        0x2D30..=0x2D7F => &["Tfng"],
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97C | 0xAC00..=0xD7FB => &["Kore"],
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9D => &["Jpan"],
        0x2E80..=0x303F
        | 0x3100..=0x312F
        | 0x3190..=0x31EF
        | 0x3200..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF00..=0xFF65
        | 0x20000..=0x323AF => &["Hans", "Hant", "Jpan", "Kore"],
        0x2190..=0x27BF | 0x2900..=0x2BFF | 0x1F000..=0x1FAFF => &["Zsym", EMOJI],
        _ => &[],
    }
}

fn font_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(list) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = list
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            let small = std::fs::symlink_metadata(p)
                .is_ok_and(|m| m.file_type().is_file() && m.len() <= MAX_FILE_BYTES);
            small && (ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf"))
        })
        .collect();
    files.sort();
    files.truncate(MAX_FILES);
    files
}

fn leak_str(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

/// The pack files of `script` with their slots: read from the first folder that has fonts,
/// once per process; later calls answer from memory. Empty for built-in scripts, invalid
/// names, missing packs, and when every slot is taken.
pub fn load(script: &str) -> Vec<(usize, PackFont)> {
    if !valid_script(script) || built_in(script) {
        return Vec::new();
    }
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let known: Vec<(usize, PackFont)> = loaded
        .iter()
        .enumerate()
        .filter(|(_, f)| f.script == script)
        .map(|(slot, f)| (slot, *f))
        .collect();
    if !known.is_empty() {
        return known;
    }
    let Some(files) = folders(script)
        .iter()
        .map(|dir| font_files(dir))
        .find(|files| !files.is_empty())
    else {
        return Vec::new();
    };
    let script: &'static str = leak_str(script);
    let mut out = Vec::new();
    for path in files {
        if loaded.len() >= super::FontId::PACK_SLOTS {
            break;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if rustybuzz::Face::from_slice(&bytes, 0).is_none() {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let font = PackFont {
            script,
            file: leak_str(name),
            bytes: Box::leak(bytes.into_boxed_slice()),
        };
        out.push((loaded.len(), font));
        loaded.push(font);
    }
    out
}

/// Whether every character of `text` has a glyph in an embedded face or an installed pack (the
/// variation selectors and joiners between emoji need none). What is offered for choosing –
/// the characters of the search – is asked here, so that nobody is offered an empty box.
pub fn drawable(text: &str) -> bool {
    static KNOWN: Mutex<Vec<(char, bool)>> = Mutex::new(Vec::new());
    text.chars().all(|ch| {
        if matches!(ch, '\u{200D}' | '\u{FE0E}' | '\u{FE0F}') {
            return true;
        }
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, has)) = known.iter().find(|(c, _)| *c == ch) {
            return *has;
        }
        let has = has_glyph(ch);
        known.push((ch, has));
        has
    })
}

fn has_glyph(ch: char) -> bool {
    let has = |bytes: &'static [u8]| {
        rustybuzz::Face::from_slice(bytes, 0).is_some_and(|f| f.glyph_index(ch).is_some())
    };
    super::FontId::ALL.iter().any(|id| has(id.bytes()))
        || scripts_of(ch)
            .iter()
            .any(|script| load(script).iter().any(|(_, font)| has(font.bytes)))
}

/// The pack file in `slot`, if one was read.
pub fn slot(slot: usize) -> Option<PackFont> {
    LOADED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(slot)
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_checked_and_the_embedded_ones_need_no_pack() {
        for ok in ["Hebr", "Cyrl", "Grek", "Deva"] {
            assert!(valid_script(ok), "{ok}");
        }
        for bad in ["", "hebr", "HEBR", "Heb", "Hebrew", "../x", "He1r"] {
            assert!(!valid_script(bad), "{bad}");
        }
        assert!(built_in("Arab") && built_in("Latn") && built_in("Cyrl") && built_in("Grek"));
        assert!(!built_in("Hebr"));
        assert!(load("Latn").is_empty(), "built in: nothing is read");
        assert!(load("../..").is_empty());
        assert!(load("Zzzz").is_empty(), "no pack");
        let folders = folders("Hebr");
        assert!(folders[0].ends_with("fonts/Hebr"));
        assert!(folders[0].starts_with(DATA_DIR), "the person's packs win");
    }

    #[test]
    fn each_script_names_packs_and_the_embedded_ones_none() {
        for (ch, scripts) in [
            ('a', &[][..]),
            ('ع', &[]),
            ('ж', &[]),
            ('ω', &[]),
            ('ש', &["Hebr"]),
            ('न', &["Deva"]),
            ('한', &["Kore"]),
            ('か', &["Jpan"]),
            ('中', &["Hans", "Hant", "Jpan", "Kore"]),
            ('😀', &["Zsym", "Zsye"]),
        ] {
            assert_eq!(scripts_of(ch), scripts, "{ch}");
            assert!(scripts_of(ch)
                .iter()
                .all(|s| valid_script(s) && !built_in(s)));
        }
    }
}
