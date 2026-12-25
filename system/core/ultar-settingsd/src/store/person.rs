//! Values per person (OFFEN-PLAN 1.6): which person's file holds the user values, and the
//! files of the people not in front.

use super::load::{load_file, Notices};
use super::{
    person_file, FileContent, FileId, Notice, Slot, Store, StoreError, MAX_PARKED, MAX_VALUES,
};
use crate::schema::{is_valid_segment, Registry};
use crate::value::Value;
use std::io;

impl Store {
    /// Puts the own values of `person` in place of the user values (`None`: nobody signed
    /// in – the default file). A person without a file yet starts with a copy of the
    /// default file, which is written as the person's file at the next write: what one
    /// person had before values were kept per person is taken over, nothing is lost. The
    /// file of the person before stays in memory with its unwritten changes until they are
    /// written. Returns what loading the file found.
    pub fn switch_person(
        &mut self,
        person: Option<&str>,
        registry: &Registry,
    ) -> Result<Vec<Notice>, StoreError> {
        let name = match person {
            Some(person) if is_valid_segment(person) => person_file(person),
            Some(_) => return Err(StoreError::InvalidUser),
            None => self.default_name.clone(),
        };
        let mut notices = Vec::new();
        if name != self.names[FileId::User as usize] {
            let (content, dirty) = match self.parked.remove(&name) {
                Some(parked) => parked,
                None => self.load_user(&name, registry, &mut notices),
            };
            let user = FileId::User as usize;
            let old_name = std::mem::replace(&mut self.names[user], name);
            let old_content = std::mem::replace(&mut self.files[user], content);
            let old_dirty = std::mem::replace(&mut self.dirty[user], dirty);
            self.parked.insert(old_name, (old_content, old_dirty));
            self.trim_parked();
        }
        self.person = person.map(str::to_owned);
        if self.is_dirty() {
            self.schedule();
        }
        Ok(notices)
    }

    /// Stores a value in the default file, whoever is in front: it is the one read while
    /// nobody is signed in. Returns `false` when it was stored already or the file is full.
    pub fn set_default(&mut self, key: &str, value: Value, registry: &Registry) -> bool {
        if self.names[FileId::User as usize] == self.default_name {
            return self.set(Slot::User, key, value);
        }
        let name = self.default_name.clone();
        if !self.parked.contains_key(&name) {
            // what loading it finds was reported when the store was opened
            let loaded = self.load_user(&name, registry, &mut Vec::new());
            self.parked.insert(name.clone(), loaded);
        }
        let Some((content, dirty)) = self.parked.get_mut(&name) else {
            return false;
        };
        let old = content.values.get(key);
        if old == Some(&value) || (old.is_none() && content.values.len() >= MAX_VALUES) {
            return false;
        }
        content.values.insert(key.to_owned(), value);
        *dirty = true;
        self.stats.changes += 1;
        self.schedule();
        true
    }

    /// Loads the user file `name`; a person's file that does not exist yet is a copy of the
    /// default file (marked as changed, so it is written).
    fn load_user(
        &self,
        name: &str,
        registry: &Registry,
        notices: &mut Vec<Notice>,
    ) -> (FileContent, bool) {
        let missing = matches!(
            std::fs::symlink_metadata(self.dir.join(name)),
            Err(err) if err.kind() == io::ErrorKind::NotFound
        );
        if missing && name != self.default_name {
            let start = if self.names[FileId::User as usize] == self.default_name {
                Some(self.files[FileId::User as usize].clone())
            } else {
                self.parked
                    .get(&self.default_name)
                    .map(|(content, _)| content.clone())
            };
            let start = start.unwrap_or_else(|| {
                let mut collector = Notices {
                    file: &self.default_name,
                    list: notices,
                };
                load_file(&self.dir, FileId::User, registry, &mut collector).content
            });
            return (start, true);
        }
        let mut collector = Notices {
            file: name,
            list: notices,
        };
        let loaded = load_file(&self.dir, FileId::User, registry, &mut collector);
        (loaded.content, loaded.rewrite)
    }

    /// The account `person` was removed: their file goes, and what waits to be written into it.
    /// Never that of the person in front (a signed-in account cannot be removed).
    pub fn forget_person(&mut self, person: &str) {
        if !is_valid_segment(person) || self.person.as_deref() == Some(person) {
            return;
        }
        let name = person_file(person);
        self.parked.remove(&name);
        let _ = std::fs::remove_file(self.dir.join(name));
    }

    /// Forgets files of people not in front beyond [`MAX_PARKED`], never one with
    /// unwritten changes.
    pub(super) fn trim_parked(&mut self) {
        while self.parked.len() > MAX_PARKED {
            let Some(name) = self
                .parked
                .iter()
                .find(|(_, (_, dirty))| !*dirty)
                .map(|(name, _)| name.clone())
            else {
                break;
            };
            self.parked.remove(&name);
        }
    }
}
