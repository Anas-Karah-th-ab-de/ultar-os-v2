//! What happens to the things of a person whose account was removed (`launcher.person_remove`),
//! and to an app's data in everybody's folder when the app is removed.
//!
//! The app data always goes. The files are deleted, or – "keep the files" – handed on to an
//! administrator: moved by name into a folder named after the person below the administrator's
//! documents. The name of that folder is written down first ([`KEEP`]), so a removal that was
//! cut short goes on in the same folder when it is asked for again. The rest of the person's
//! folder is set aside under a hidden name and deleted beside the work; a deletion that was cut
//! short goes on at the next start.

use super::{io, swap, People};
use crate::appid::AppId;
use crate::areas;
use crate::datadir::{self, DirError};
use crate::error::LaunchError;
use crate::launcher::{lock, Core, Launcher};
use crate::msg::{lang_of, words};
use rustix::fs::{fsync, open, renameat, statat, AtFlags, Mode, CWD};
use std::path::{Path, PathBuf};
use ultar_bus::messages::account_local::RemoveData;
use ultar_bus::messages::launcher::{PersonOutcome, PersonRemove};
use ultar_service::log::{Level, Logger, Record};

/// Start of the hidden name of a folder that is being deleted.
const GOING: &str = ".going-";
/// The file in a person's folder that names the folder their files are handed on to.
const KEEP: &str = "keep";
const MAX_KEEP: u64 = 4096;
/// Longest shown name taken into the folder's name (characters).
const MAX_SHOWN: usize = 48;
/// Names tried for the folder.
const MAX_FOLDERS: u32 = 1000;
/// The areas that are handed on, with the key of the folder's name.
const HANDED_ON: [(&str, &str); 7] = [
    ("home", "launcher.people.home"),
    ("documents", "launcher.people.documents"),
    ("downloads", "launcher.people.downloads"),
    ("media-pictures", "launcher.people.pictures"),
    ("media-music", "launcher.people.music"),
    ("media-videos", "launcher.people.videos"),
    ("desktop", "launcher.people.desktop"),
];

/// A shown name as part of a folder's name: no path, nothing hidden, no control character.
fn plain(name: &str) -> String {
    let part: String = name
        .chars()
        .map(|c| if c == '/' || c.is_control() { ' ' } else { c })
        .take(MAX_SHOWN)
        .collect();
    part.trim_matches([' ', '.']).to_owned()
}

fn is_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
}

impl People {
    /// The own folders of everybody who is not in front (and of the person in front, which
    /// holds what is written down about them).
    fn homes(&self) -> Vec<PathBuf> {
        let Some(root) = &self.root else {
            return Vec::new();
        };
        let entries = std::fs::read_dir(root).into_iter().flatten().flatten();
        let uid = |name: &std::ffi::OsStr| name.to_str().is_some_and(|n| n.parse::<u32>().is_ok());
        entries
            .filter(|e| uid(&e.file_name()) && e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect()
    }

    /// The app `id` was removed: what everybody gave it is forgotten, and with `data` its data
    /// goes in everybody's folder (that of the person in front is the caller's).
    pub(crate) fn forget_app(&self, id: &AppId, data: bool) -> Result<(), DirError> {
        for home in self.homes() {
            if data {
                datadir::remove_app_dir(&home.join(swap::APPDATA), id.as_str())?;
            }
            super::grants::forget(&home, id)?;
        }
        Ok(())
    }

    /// Deletes what an earlier removal left, beside the start.
    pub(super) fn finish_removals(&self, logger: &Logger) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let entries = std::fs::read_dir(&root).into_iter().flatten().flatten();
        let left: Vec<PathBuf> = entries
            .filter(|e| e.file_name().to_string_lossy().starts_with(GOING))
            .map(|e| e.path())
            .collect();
        delete(left, logger.clone());
    }

    /// Where the documents of the administrator `heir` lie: in place, or in their own folder.
    fn documents_of(&self, core: &Core, heir: u32, group: u32) -> Result<PathBuf, LaunchError> {
        let areas_root = (self.place.areas.as_deref()).ok_or(LaunchError::Invalid)?;
        if self.front.as_ref().is_some_and(|p| p.uid == heir) {
            return Ok(areas::host(areas_root, "documents"));
        }
        let root = self.root.as_deref().ok_or(LaunchError::Invalid)?;
        if core.config.uids.contains(heir) || heir == 0 {
            return Err(LaunchError::Invalid);
        }
        let own = swap::home(root, heir).map_err(io)?.join(swap::AREAS);
        swap::private(&own).map_err(io)?;
        let documents = areas::host(&own, "documents");
        areas::shared_dir(&documents, group);
        Ok(documents)
    }

    /// Moves the files in `home` into a folder named after the person below `documents`.
    fn hand_on(
        &self,
        home: &Path,
        documents: &Path,
        (name, lang): (&str, ultar_bus::msg::Lang),
        group: u32,
    ) -> std::io::Result<()> {
        let from = home.join(swap::AREAS);
        let wanted = |area: &str| from.join(area).is_dir() && !is_empty(&from.join(area));
        let areas: Vec<_> = HANDED_ON.iter().filter(|(a, _)| wanted(a)).collect();
        if areas.is_empty() {
            return Ok(());
        }
        let folder = documents.join(folder_name(home, documents, name, lang)?);
        areas::shared_dir(&folder, group);
        // (this very folder: an app that works in the documents may put a link in its place)
        let into = open(&folder, areas::DIR, Mode::empty())?;
        let taken = |n: &String| statat(&into, n.as_str(), AtFlags::SYMLINK_NOFOLLOW).is_ok();
        for (area, key) in areas {
            let label = words(lang, key);
            let free = (1..MAX_FOLDERS)
                .map(|n| numbered(&label, n))
                .find(|n| !taken(n))
                .ok_or(std::io::ErrorKind::AlreadyExists)?;
            renameat(CWD, from.join(area), &into, free.as_str())?;
        }
        fsync(&into)?;
        std::fs::File::open(documents)?.sync_all()
    }
}

fn numbered(name: &str, n: u32) -> String {
    if n < 2 {
        name.to_owned()
    } else {
        format!("{name} ({n})")
    }
}

/// The folder for the person's files: the one written down by an earlier try, else a free name
/// in `documents`, written down before anything moves.
fn folder_name(
    home: &Path,
    documents: &Path,
    name: &str,
    lang: ultar_bus::msg::Lang,
) -> std::io::Result<String> {
    let file = home.join(KEEP);
    if let Ok(bytes) = crate::atomic::read(&file, MAX_KEEP) {
        let kept = String::from_utf8(bytes).unwrap_or_default();
        if !kept.is_empty() && !kept.contains(['/', '\0']) && !kept.starts_with('.') {
            return Ok(kept);
        }
    }
    let title = format!(
        "{} {}",
        words(lang, "launcher.people.files_of"),
        plain(name)
    );
    let free = (1..MAX_FOLDERS)
        .map(|n| numbered(title.trim(), n))
        .find(|n| std::fs::symlink_metadata(documents.join(n)).is_err())
        .ok_or(std::io::ErrorKind::AlreadyExists)?;
    crate::atomic::write(&file, free.as_bytes(), 0o600)?;
    Ok(free)
}

/// Sets `home` aside under a hidden name; the folder to delete.
fn set_aside(root: &Path, home: &Path, uid: u32) -> std::io::Result<PathBuf> {
    for n in 1..MAX_FOLDERS {
        let going = root.join(format!("{GOING}{uid}-{n}"));
        if std::fs::symlink_metadata(&going).is_err() {
            std::fs::rename(home, &going)?;
            std::fs::File::open(root)?.sync_all()?;
            return Ok(going);
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// Deletes `folders` on a thread of its own (a home folder takes a while).
fn delete(folders: Vec<PathBuf>, logger: Logger) {
    if folders.is_empty() {
        return;
    }
    let work = move || {
        let left = folders
            .iter()
            .filter(|dir| std::fs::remove_dir_all(dir).is_err())
            .count();
        if left > 0 {
            // tried again at the next start
            let record = Record::new(Level::Error, "launcher.person_not_deleted");
            logger.emit(record.count("folders", left as u64));
        }
    };
    let _ = std::thread::Builder::new()
        .name("ultar-launcher-remove".into())
        .spawn(work);
}

impl Launcher {
    /// `launcher.person_remove`: deletes or hands on what the removed person left.
    pub fn person_remove(&self, call: &PersonRemove) -> PersonOutcome {
        let _turn = lock(&self.turns.turn);
        let outcome = self.remove_person(call);
        self.logger.emit(
            Record::new(Level::Info, "launcher.person_remove")
                .count("uid", u64::from(call.uid))
                .flag("kept", call.data == RemoveData::Keep)
                .word("outcome", super::word(outcome)),
        );
        outcome
    }

    fn remove_person(&self, call: &PersonRemove) -> PersonOutcome {
        let core = lock(&self.core);
        let people = &core.people;
        let Some(root) = people.root.clone() else {
            return PersonOutcome::Done;
        };
        if people.front.as_ref().is_some_and(|p| p.uid == call.uid) {
            return PersonOutcome::InFront;
        }
        if !people.whole() {
            return PersonOutcome::Failed;
        }
        let home = root.join(call.uid.to_string());
        if !home.is_dir() {
            // never signed in, or gone already
            return PersonOutcome::Done;
        }
        if call.data == RemoveData::Keep && self.keep_files(&core, &home, call).is_err() {
            return PersonOutcome::Failed;
        }
        drop(core);
        match set_aside(&root, &home, call.uid) {
            Ok(going) => {
                delete(vec![going], self.logger.clone());
                PersonOutcome::Done
            }
            Err(_) => PersonOutcome::Failed,
        }
    }

    fn keep_files(&self, core: &Core, home: &Path, call: &PersonRemove) -> Result<(), LaunchError> {
        let Some(group) = core.config.areas_group else {
            return Ok(());
        };
        let front = core.people.front.as_ref().map(|p| p.uid);
        let heir = call.heir.filter(|heir| *heir != call.uid).or(front);
        let heir = heir.ok_or(LaunchError::Invalid)?;
        let documents = core.people.documents_of(core, heir, group)?;
        let lang = lang_of(core.look.lang());
        let named = (call.name.as_str(), lang);
        core.people
            .hand_on(home, &documents, named, group)
            .map_err(io)?;
        // files an app kept to itself before 23.12.2026 open for the files group
        if let (true, Some(root)) = (Some(heir) == front, core.config.paths.areas_root.clone()) {
            let _ = std::thread::Builder::new()
                .name("areas-share".into())
                .spawn(move || areas::share(&root, group));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shown_name_becomes_a_plain_part_of_a_folder_name() {
        assert_eq!(plain("Leila K."), "Leila K");
        assert_eq!(plain("../../etc\u{7}"), "etc");
        assert_eq!(plain(" .. "), "");
        assert_eq!(plain(&"x".repeat(200)).len(), MAX_SHOWN);
    }

    #[test]
    fn the_folder_is_named_once_and_never_takes_an_existing_one() {
        let dir = std::env::temp_dir().join(format!("ulaunch-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (home, documents) = (dir.join("1002"), dir.join("documents"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(documents.join("Files of Leila")).unwrap();
        let en = lang_of("en");
        let name = || folder_name(&home, &documents, "Leila", en).unwrap();
        assert_eq!(name(), "Files of Leila (2)");
        // a second try, after files went there: the same folder
        std::fs::create_dir(documents.join("Files of Leila (2)")).unwrap();
        assert_eq!(name(), "Files of Leila (2)");
        // what is written down is a name, never a path
        std::fs::write(home.join(KEEP), "../x").unwrap();
        assert_eq!(name(), "Files of Leila (3)");
        let de = folder_name(&dir, &documents, "ليلى", lang_of("de")).unwrap();
        assert_eq!(de, "Dateien von ليلى");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
