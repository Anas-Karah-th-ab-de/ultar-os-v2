//! Font packs: fonts for a script that is not built in, read at run time
//! (`docs/integration/sprachpakete.md`, "Schriftpakete").
//!
//! The embedded fonts cover Arabic (Noto Naskh/Kufi/Sans Arabic) and – with Noto Sans and Noto Sans
//! Mono – Latin, Greek and Cyrillic. Every other script comes as a pack: a folder
//! `<root>/<Script>/` (ISO 15924, `Hebr`, …) with up to [`MAX_FILES`] font files (`.ttf`, `.otf`,
//! static instances) and their licence. A language names its script in its `lang.toml`; the text
//! engine loads the script's pack the first time it lays out text of such a language, and its
//! faces join the end of the fallback chain for every character the embedded faces lack.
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
}
