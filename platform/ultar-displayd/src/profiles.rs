//! The colour profiles the person has added: files `<id>.icc` in the service's own directory,
//! checked when they come in and again when they are read. The id is the profile's name, cleaned
//! for a file name; it is what `display.<id>.color_profile` holds and what the choice shows.

use crate::colour::Shows;
use crate::icc::{self, IccError};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use ultar_bus::messages::display_service::{code, MAX_NAME, MAX_PROFILES, PROFILE_OWN};

const ENDING: &str = "icc";

/// Why a profile was not taken.
#[derive(Debug)]
pub enum StoreError {
    /// It is none this service can use.
    Profile(IccError),
    /// There are as many as there may be.
    Full,
    /// No profile has this id.
    Unknown,
    /// It could not be written or deleted.
    Io(io::Error),
}

impl StoreError {
    /// The code of `display.add_profile` and `display.remove_profile`.
    pub fn code(&self) -> u32 {
        match self {
            StoreError::Profile(IccError::TablesOnly) => code::PROFILE_KIND,
            StoreError::Profile(_) => code::NO_PROFILE,
            StoreError::Full => code::TOO_MANY_PROFILES,
            StoreError::Unknown => code::UNKNOWN_PROFILE,
            StoreError::Io(_) => code::STORAGE,
        }
    }
}

/// The profiles of this device.
#[derive(Debug, Default)]
pub struct Store {
    dir: Option<PathBuf>,
    profiles: BTreeMap<String, Shows>,
}

/// A name as an id: at most [`MAX_NAME`] bytes, no character a path could be made of, never
/// hidden, never empty and never the word for the display's own data.
fn clean(name: &str) -> String {
    let allowed = |c: char| c.is_alphanumeric() || " -_.,+()".contains(c);
    let swapped = name.chars().map(|c| if allowed(c) { c } else { '-' });
    let mut id: String = swapped.collect();
    while id.len() > MAX_NAME - 4 {
        id.pop();
    }
    let id = id.trim_matches([' ', '.', '-']);
    if id.is_empty() || id == PROFILE_OWN {
        return "ICC".to_owned();
    }
    id.to_owned()
}

/// Reads at most one byte more than a profile may have.
fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let most = ultar_bus::messages::display_service::MAX_PROFILE_BYTES as u64 + 1;
    let mut data = Vec::new();
    fs::File::open(path)?.take(most).read_to_end(&mut data)?;
    Ok(data)
}

/// Writes beside, then puts it in place: after a power cut the file is whole or not there.
fn write_file(dir: &Path, id: &str, data: &[u8]) -> io::Result<()> {
    let part = dir.join(".new");
    let mut f = fs::File::create(&part)?;
    f.write_all(data)?;
    f.sync_all()?;
    fs::rename(&part, dir.join(format!("{id}.{ENDING}")))?;
    fs::File::open(dir)?.sync_all()
}

impl Store {
    /// The profiles in `dir` (`None`: this service keeps none). Files that are no profile any
    /// more are left alone and not offered.
    pub fn open(dir: Option<PathBuf>) -> Store {
        let mut profiles = BTreeMap::new();
        let listed = dir.as_deref().and_then(|d| fs::read_dir(d).ok());
        for entry in listed
            .into_iter()
            .flatten()
            .flatten()
            .take(4 * MAX_PROFILES)
        {
            let path = entry.path();
            let id = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned);
            let Some(id) = id.filter(|id| clean(id) == *id) else {
                continue;
            };
            if path.extension().is_none_or(|e| e != ENDING) || profiles.len() >= MAX_PROFILES {
                continue;
            }
            if let Some(p) = read_file(&path).ok().and_then(|d| icc::read(&d).ok()) {
                profiles.insert(id, Shows::profile(p));
            }
        }
        Store { dir, profiles }
    }

    /// Their ids in order.
    pub fn ids(&self) -> Vec<String> {
        self.profiles.keys().cloned().collect()
    }

    /// One of them.
    pub fn get(&self, id: &str) -> Option<&Shows> {
        self.profiles.get(id)
    }

    /// Checks and keeps a profile; its id. The same profile again gets the id it has; another one
    /// of the same name gets a number.
    pub fn add(&mut self, data: &[u8]) -> Result<String, StoreError> {
        let profile = icc::read(data).map_err(StoreError::Profile)?;
        let name = clean(&profile.name);
        let shows = Shows::profile(profile);
        let same = self.profiles.iter().find(|(_, s)| **s == shows);
        if let Some((id, _)) = same {
            return Ok(id.clone());
        }
        if self.profiles.len() >= MAX_PROFILES {
            return Err(StoreError::Full);
        }
        let numbered = (2..).map(|n| format!("{name} {n}"));
        let mut ids = std::iter::once(name.clone()).chain(numbered);
        let free = ids.find(|id| !self.profiles.contains_key(id));
        let id = free.ok_or(StoreError::Full)?;
        if let Some(dir) = &self.dir {
            write_file(dir, &id, data).map_err(StoreError::Io)?;
        }
        self.profiles.insert(id.clone(), shows);
        Ok(id)
    }

    /// Forgets one (only ids of the list are ever made into a path).
    pub fn remove(&mut self, id: &str) -> Result<(), StoreError> {
        if !self.profiles.contains_key(id) {
            return Err(StoreError::Unknown);
        }
        if let Some(dir) = &self.dir {
            match fs::remove_file(dir.join(format!("{id}.{ENDING}"))) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(StoreError::Io(e)),
                _ => {}
            }
        }
        self.profiles.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icc::tests::plain;

    fn named(name: &str, gamma: u8) -> Vec<u8> {
        let mut desc = b"desc\0\0\0\0".to_vec();
        desc.extend((name.len() as u32).to_be_bytes());
        desc.extend(name.as_bytes());
        let mut curve = b"curv\0\0\0\0\0\0\0\x01".to_vec();
        curve.extend([2, gamma]);
        plain().tag(b"desc", desc).tag(b"gTRC", curve).build()
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("displayd-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn profiles_stay_over_a_restart() {
        let dir = dir("stay");
        let mut store = Store::open(Some(dir.clone()));
        assert!(store.ids().is_empty());
        let id = store.add(&named("Dell U2720Q #1", 51)).unwrap();
        assert_eq!(id, "Dell U2720Q -1");
        // the same again, and another of the same name
        assert_eq!(store.add(&named("Dell U2720Q #1", 51)).unwrap(), id);
        let second = store.add(&named("Dell U2720Q #1", 90)).unwrap();
        assert_eq!(second, "Dell U2720Q -1 2");
        fs::write(dir.join("broken.icc"), b"nothing").unwrap();
        fs::write(dir.join("readme.txt"), b"nothing").unwrap();
        let again = Store::open(Some(dir.clone()));
        assert_eq!(again.ids(), [id.clone(), second.clone()]);
        assert_eq!(again.get(&second), store.get(&second));
        store.remove(&id).unwrap();
        assert_eq!(Store::open(Some(dir.clone())).ids(), [second]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_name_never_leads_out_of_the_directory() {
        let dir = dir("names");
        let mut store = Store::open(Some(dir.clone()));
        for (i, name) in ["../../etc/passwd", "/", "", ".hidden", "own", "a\0b\nc"]
            .iter()
            .enumerate()
        {
            let id = store.add(&named(name, i as u8)).unwrap();
            assert!(
                !id.contains(['/', '\0', '\n']) && !id.starts_with('.'),
                "{id:?}"
            );
            assert!(
                id != PROFILE_OWN && dir.join(format!("{id}.icc")).is_file(),
                "{id:?}"
            );
        }
        assert!(store.add(&named(&"ü".repeat(200), 77)).unwrap().len() <= MAX_NAME);
        let gone = store.remove("../names").unwrap_err();
        assert_eq!(gone.code(), code::UNKNOWN_PROFILE);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_is_no_profile_and_what_is_too_much_is_refused() {
        let mut store = Store::open(None);
        assert_eq!(store.add(b"GIF89a").unwrap_err().code(), code::NO_PROFILE);
        for i in 0..MAX_PROFILES {
            store.add(&named("P", i as u8)).unwrap();
        }
        let more = store.add(&named("P", 200)).unwrap_err();
        assert_eq!(more.code(), code::TOO_MANY_PROFILES);
        assert_eq!(store.ids().len(), MAX_PROFILES);
    }
}
