//! The registry with packs on disk (feature `std`).

use super::{candidates, BUILT_IN, DIRS};
use crate::lang::Lang;
use crate::langinfo::{valid_tag, LangInfo, LangTomlError, ENGLISH, MAX_LANG_TOML};
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

/// Most languages one process registers (packs beyond are ignored).
const MAX_LANGS: usize = 512;
/// Most folders read below one root.
const MAX_FOLDERS: usize = 256;

/// The packs of the source tree, read by debug builds (tests, development).
const DEV_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../rootfs/usr/share/ultar/locales"
);

struct Entry {
    info: &'static LangInfo,
    dir: Option<PathBuf>,
    available: bool,
}

struct Registry {
    entries: Vec<Entry>,
    /// Pack folders registered by path ([`register_dir`]); read again by [`rescan`].
    extra: Vec<PathBuf>,
}

static REGISTRY: RwLock<Option<Registry>> = RwLock::new(None);

/// Why a pack folder could not be registered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackError {
    /// `lang.toml` could not be read.
    Io(std::io::ErrorKind),
    /// `lang.toml` was refused.
    Toml(LangTomlError),
    /// The folder is not named after the tag of its `lang.toml`.
    NameMismatch,
    /// The process knows too many languages.
    Full,
}

impl PackError {
    /// Message key that describes this error in the catalogs.
    pub const fn message_key(&self) -> &'static str {
        match self {
            PackError::Io(_) => "i18n.pack.io",
            PackError::Toml(error) => error.message_key(),
            PackError::NameMismatch => "i18n.pack.name_mismatch",
            PackError::Full => "i18n.pack.full",
        }
    }
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackError::Io(kind) => write!(f, "lang.toml: {kind}"),
            PackError::Toml(error) => write!(f, "{error}"),
            PackError::NameMismatch => f.write_str("pack folder is not named after its tag"),
            PackError::Full => f.write_str("too many languages"),
        }
    }
}

impl std::error::Error for PackError {}

fn read_info(dir: &Path) -> Result<LangInfo, PackError> {
    let file = dir.join("lang.toml");
    let meta = std::fs::metadata(&file).map_err(|e| PackError::Io(e.kind()))?;
    if meta.len() > MAX_LANG_TOML as u64 {
        return Err(PackError::Toml(LangTomlError::TooLarge));
    }
    let text = std::fs::read_to_string(&file).map_err(|e| PackError::Io(e.kind()))?;
    let info = LangInfo::parse(&text).map_err(PackError::Toml)?;
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name != info.tag {
        return Err(PackError::NameMismatch);
    }
    Ok(info)
}

impl Registry {
    fn new() -> Registry {
        let entries = BUILT_IN
            .iter()
            .enumerate()
            .map(|(slot, info)| Entry {
                info,
                dir: None,
                available: slot < 2,
            })
            .collect();
        let mut registry = Registry {
            entries,
            extra: Vec::new(),
        };
        registry.scan();
        registry
    }

    fn roots() -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = DIRS.iter().map(PathBuf::from).collect();
        if cfg!(debug_assertions) {
            roots.push(PathBuf::from(DEV_DIR));
        }
        roots
    }

    /// Marks every pack unavailable, then reads the roots and the registered folders again.
    fn scan(&mut self) {
        for entry in self.entries.iter_mut().skip(2) {
            entry.available = false;
            entry.dir = None;
        }
        let mut folders: Vec<PathBuf> = self.extra.clone();
        for root in Self::roots() {
            let Ok(list) = std::fs::read_dir(&root) else {
                continue;
            };
            let mut found: Vec<PathBuf> = list
                .flatten()
                .take(MAX_FOLDERS)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(valid_tag)
                })
                .collect();
            found.sort();
            folders.extend(found);
        }
        for folder in folders {
            if let Ok(info) = read_info(&folder) {
                let _ = self.put(info, folder, false);
            }
        }
    }

    /// Records a pack; an earlier pack of the same tag wins unless `replace`.
    fn put(&mut self, info: LangInfo, dir: PathBuf, replace: bool) -> Result<Lang, PackError> {
        let slot = self
            .entries
            .iter()
            .position(|e| e.info.tag.eq_ignore_ascii_case(info.tag));
        match slot {
            Some(slot) if slot < 2 => Err(PackError::NameMismatch),
            Some(slot) => {
                let entry = &mut self.entries[slot];
                if replace || !entry.available {
                    if *entry.info != info {
                        entry.info = info.leak();
                    }
                    entry.dir = Some(dir);
                    entry.available = true;
                }
                Ok(slot_lang(slot))
            }
            None if self.entries.len() >= MAX_LANGS => Err(PackError::Full),
            None => {
                self.entries.push(Entry {
                    info: info.leak(),
                    dir: Some(dir),
                    available: true,
                });
                Ok(slot_lang(self.entries.len() - 1))
            }
        }
    }
}

fn slot_lang(slot: usize) -> Lang {
    Lang::from_index(u16::try_from(slot).unwrap_or(u16::MAX))
}

fn read<R>(f: impl FnOnce(&Registry) -> R) -> R {
    {
        let guard = REGISTRY.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(registry) = guard.as_ref() {
            return f(registry);
        }
    }
    write(|registry| f(registry))
}

fn write<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    let mut guard = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    f(guard.get_or_insert_with(Registry::new))
}

pub fn info(lang: Lang) -> &'static LangInfo {
    read(|r| r.entries.get(lang.index()).map_or(&ENGLISH, |e| e.info))
}

pub fn is_available(lang: Lang) -> bool {
    read(|r| r.entries.get(lang.index()).is_some_and(|e| e.available))
}

/// Shortest time between two rescans of [`refresh`].
const RESCAN_PAUSE: std::time::Duration = std::time::Duration::from_secs(2);

static LAST_RESCAN: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Finds an available language. A tag not known yet whose pack folder exists under one of the
/// roots makes the registry read the roots again at once, so a pack installed while a program
/// runs can be chosen without a restart.
pub fn find(text: &str) -> Option<Lang> {
    if let Some(lang) = find_known(text) {
        return Some(lang);
    }
    if !candidates(text).any(|tag| on_disk(&tag)) {
        return None;
    }
    rescan();
    find_known(text)
}

/// Whether a pack folder of `tag` with a `lang.toml` lies under one of the roots.
fn on_disk(tag: &str) -> bool {
    valid_tag(tag)
        && Registry::roots()
            .iter()
            .any(|root| root.join(tag).join("lang.toml").is_file())
}

/// Reads the pack roots again if the last reading is older than two seconds: packs installed
/// or removed since become available or unavailable. Cheap enough to call whenever a list of
/// languages is shown (settings, installer).
pub fn refresh() {
    let due = {
        let mut last = LAST_RESCAN.lock().unwrap_or_else(PoisonError::into_inner);
        let due = last.is_none_or(|at| at.elapsed() >= RESCAN_PAUSE);
        if due {
            *last = Some(std::time::Instant::now());
        }
        due
    };
    if due {
        rescan();
    }
}

fn find_known(text: &str) -> Option<Lang> {
    read(|r| {
        candidates(text).find_map(|tag| {
            r.entries
                .iter()
                .position(|e| e.available && e.info.tag.eq_ignore_ascii_case(&tag))
                .map(slot_lang)
        })
    })
}

pub fn available() -> Vec<Lang> {
    read(|r| {
        let mut packs: Vec<(&str, Lang)> = r
            .entries
            .iter()
            .enumerate()
            .skip(2)
            .filter(|(_, e)| e.available)
            .map(|(slot, e)| (e.info.tag, slot_lang(slot)))
            .collect();
        packs.sort();
        let mut out = Lang::BUILT_IN.to_vec();
        out.extend(packs.into_iter().map(|(_, lang)| lang));
        out
    })
}

/// The folder of a language's pack (`None`: built in, or not installed).
pub fn dir(lang: Lang) -> Option<PathBuf> {
    read(|r| {
        r.entries
            .get(lang.index())
            .filter(|e| e.available)
            .and_then(|e| e.dir.clone())
    })
}

/// Registers the pack in `dir` (a folder `<tag>/` with `lang.toml`), for example right after the
/// Store or the USB installer unpacked it, or a test pack. It replaces a pack of the same tag.
pub fn register_dir(dir: &Path) -> Result<Lang, PackError> {
    let info = read_info(dir)?;
    let lang = write(|r| {
        let lang = r.put(info, dir.to_path_buf(), true)?;
        if !r.extra.iter().any(|p| p == dir) {
            r.extra.push(dir.to_path_buf());
        }
        Ok(lang)
    });
    crate::packs::forget_cached();
    lang
}

/// Reads all pack roots again: new packs become available, removed packs unavailable (their
/// texts then fall back to English, then Arabic).
pub fn rescan() {
    write(Registry::scan);
    crate::packs::forget_cached();
}
