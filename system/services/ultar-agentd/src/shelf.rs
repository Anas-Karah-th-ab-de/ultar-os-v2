//! A private shelf of the helper: one small file per entry, in a folder only the helper
//! opens (folder 0700, files 0600). It holds a fixed number of entries of a fixed size;
//! a file that is broken, too large or not a plain file counts as not there. An entry is
//! written whole or not at all (written beside, then renamed).

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Largest file read from a shelf, in bytes.
pub const MAX_FILE: u64 = 4096;

/// Why an entry was not put on the shelf.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The shelf holds as many entries as it may.
    Full,
    /// The file could not be written.
    NotWritten,
}

/// One shelf: the files `<number>.<ext>` of one folder.
#[derive(Clone, Debug)]
pub struct Shelf {
    dir: PathBuf,
    ext: &'static str,
    max: usize,
}

impl Shelf {
    /// The shelf `home/name` with files ending in `ext`, holding `max` entries at most.
    pub fn open(home: &Path, name: &str, ext: &'static str, max: usize) -> Self {
        Self {
            dir: home.join(name),
            ext,
            max,
        }
    }

    fn file(&self, id: u32) -> PathBuf {
        self.dir.join(format!("{id}.{}", self.ext))
    }

    /// The numbers of the files on the shelf, oldest first (also of broken ones: they
    /// take a place until they are removed).
    fn ids(&self) -> Vec<u32> {
        let Ok(dir) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut ids: Vec<u32> = dir
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let id: u32 = name
                    .strip_suffix(self.ext)?
                    .strip_suffix('.')?
                    .parse()
                    .ok()?;
                // a link is not followed, and "007" is not the file of entry 7
                let plain = entry.metadata().is_ok_and(|m| m.is_file());
                (plain && self.file(id).file_name() == Some(&entry.file_name())).then_some(id)
            })
            .collect();
        ids.sort_unstable();
        ids
    }

    /// Whether a file with this number is on the shelf.
    pub fn has(&self, id: u32) -> bool {
        self.ids().contains(&id)
    }

    /// How many places are taken.
    pub fn count(&self) -> usize {
        self.ids().len()
    }

    /// The entry with this number.
    pub fn get<T: DeserializeOwned>(&self, id: u32) -> Option<T> {
        let file = self.file(id);
        let meta = std::fs::symlink_metadata(&file).ok()?;
        if !meta.is_file() || meta.len() > MAX_FILE {
            return None;
        }
        serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
    }

    /// Every readable entry with its number, oldest first.
    pub fn list<T: DeserializeOwned>(&self) -> Vec<(u32, T)> {
        let ids = self.ids();
        let newest = ids.iter().skip(ids.len().saturating_sub(self.max));
        newest
            .filter_map(|id| Some((*id, self.get(*id)?)))
            .collect()
    }

    fn write(&self, id: u32, text: &str) -> bool {
        let private = std::fs::Permissions::from_mode(0o700);
        let mut maker = std::fs::DirBuilder::new();
        let made = maker.recursive(true).mode(0o700).create(&self.dir).is_ok()
            && std::fs::set_permissions(&self.dir, private).is_ok();
        let part = self.dir.join(format!("{id}.part"));
        // a leftover (or a link someone put there) is never written through
        let _ = std::fs::remove_file(&part);
        let mut options = std::fs::OpenOptions::new();
        let file = options.write(true).create_new(true).mode(0o600).open(&part);
        let written = made && file.and_then(|mut f| f.write_all(text.as_bytes())).is_ok();
        written && std::fs::rename(&part, self.file(id)).is_ok()
    }

    /// Writes the entry with this number (new, or in place of the one there).
    pub fn put<T: Serialize>(&self, id: u32, entry: &T) -> bool {
        let text = serde_json::to_string(entry).unwrap_or_default();
        !text.is_empty() && text.len() as u64 <= MAX_FILE && self.write(id, &text)
    }

    /// Puts a new entry on the shelf; its number.
    pub fn add<T: Serialize>(&self, entry: &T) -> Result<u32, Refused> {
        let ids = self.ids();
        let next = ids.last().map_or(Some(1), |last| last.checked_add(1));
        match next {
            Some(id) if ids.len() < self.max => {
                self.put(id, entry).then_some(id).ok_or(Refused::NotWritten)
            }
            _ => Err(Refused::Full),
        }
    }

    /// Removes the entry with this number; whether there was one.
    pub fn remove(&self, id: u32) -> bool {
        self.has(id) && std::fs::remove_file(self.file(id)).is_ok()
    }

    /// Removes everything, broken files too; how many files went.
    pub fn clear(&self) -> usize {
        let ids = self.ids();
        let gone = ids
            .iter()
            .filter(|id| std::fs::remove_file(self.file(**id)).is_ok());
        gone.count()
    }
}
