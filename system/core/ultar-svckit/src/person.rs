//! Whose things a service keeps (`docs/archiv/architecture/adr-personen.md`, OFFEN-PLAN 1.6): what the
//! person in front decided or made lies in a folder of its own below the service's state,
//! `people/<account name>`, as the helper keeps its notes. The session service says who is in
//! front (`session.state`); an account name is never given to a second account, so the name is
//! enough to tell people apart.

use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::session::SessionState;
use ultar_bus::{RawEvent, Topic};

/// The folder of the persons' folders.
pub const PEOPLE: &str = "people";

/// The person in front, as `session.state` has told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InFront {
    user: Option<String>,
}

impl InFront {
    /// Takes the news; `true` when somebody else is in front now (or nobody any more).
    pub fn follow(&mut self, state: SessionState) -> bool {
        let changed = self.user != state.user;
        self.user = state.user;
        changed
    }

    /// Takes the news; `true` when the person who was in front has left. (Whoever comes after
    /// nobody finds what came meanwhile: it is no other person's.)
    pub fn left(&mut self, state: SessionState) -> bool {
        let was = self.user.is_some();
        self.follow(state) && was
    }

    /// The account name of the person in front (`None`: nobody, or not told yet).
    pub fn user(&self) -> Option<&str> {
        self.user.as_deref()
    }
}

/// Whether `name` is an account name (as the account service makes them) – and so one plain
/// folder name, never a path.
pub fn is_account(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c);
    name.len() <= 32
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(plain)
}

fn folder(dir: &Path) -> bool {
    let made = std::fs::DirBuilder::new().mode(0o700).create(dir);
    made.is_ok() || std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir())
}

/// Where the person in front (`user`) keeps things below a service's folder `state`: their own
/// folder, made when it is missing. What lay in `state` for the device as a whole until people
/// were told apart (`before`, by name) goes to the first person in front – several people
/// shared it until then, from then on it is only theirs. While nobody ever was in front (a
/// device without accounts) it is `state` itself; with nobody in front later, or without a
/// folder, it is `None`: nothing is kept.
pub fn own_folder(state: &Path, user: Option<&str>, before: &[&str]) -> Option<PathBuf> {
    let people = state.join(PEOPLE);
    let first = std::fs::symlink_metadata(&people).is_err();
    let Some(user) = user else {
        return first.then(|| state.to_owned());
    };
    let own = people.join(user);
    if !is_account(user) || !folder(&people) || !folder(&own) {
        return None;
    }
    if first {
        for name in before {
            let _ = std::fs::rename(state.join(name), own.join(name));
        }
    }
    Some(own)
}

/// [`own_folder`] for a service that keeps one file: the one of the person in front.
pub fn own_file(file: &Path, user: Option<&str>) -> Option<PathBuf> {
    let name = file.file_name()?;
    let own = own_folder(file.parent()?, user, &[name.to_str()?])?;
    Some(own.join(name))
}

/// The accounts on `account.removed` (`None`: another topic). They are gone for good, and
/// nobody gets their name: what a service keeps for them is deleted – now, or when a service
/// that rested or was off hears of it.
pub fn removed(event: &RawEvent) -> Option<Vec<String>> {
    if event.topic != RemovedAccounts::TOPIC {
        return None;
    }
    let names = event.decode::<RemovedAccounts>().ok()?.names;
    Some(names.into_iter().filter(|name| is_account(name)).collect())
}

/// Deletes the folders of the removed accounts `names` below `state` ([`own_folder`]).
pub fn forget(state: &Path, names: &[String]) {
    for name in names.iter().filter(|name| is_account(name)) {
        let _ = std::fs::remove_dir_all(state.join(PEOPLE).join(name));
    }
}

/// [`forget`] for a service that hears of them as an event; `true` when `event` was about them.
pub fn forget_removed(state: Option<&Path>, event: &RawEvent) -> bool {
    let Some(names) = removed(event) else {
        return false;
    };
    if let Some(state) = state {
        forget(state, &names);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(user: Option<&str>) -> SessionState {
        SessionState {
            user: user.map(str::to_owned),
            signed_in: Vec::new(),
        }
    }

    #[test]
    fn a_change_of_the_person_in_front_is_told_once() {
        let mut front = InFront::default();
        assert!(!front.follow(state(None)), "nobody, as before");
        assert!(front.follow(state(Some("amal"))));
        assert!(!front.follow(state(Some("amal"))));
        assert_eq!(front.user(), Some("amal"));
        assert!(front.left(state(Some("omar"))));
        assert!(!front.left(state(Some("omar"))));
        assert!(front.left(state(None)));
        assert_eq!(front.user(), None);
        assert!(!front.left(state(Some("amal"))), "nobody was there");
    }

    #[test]
    fn each_person_has_a_file_and_the_first_one_gets_the_old_one() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("svckit-person-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("apps");
        std::fs::write(&file, "camera\n").unwrap();
        // nobody was ever in front: the file of the device
        assert_eq!(own_file(&file, None), Some(file.clone()));
        let amal = own_file(&file, Some("amal")).unwrap();
        assert_eq!(std::fs::read(&amal).unwrap(), b"camera\n");
        assert!(!file.exists());
        let mode = std::fs::metadata(amal.parent().unwrap()).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o700);
        // the next one starts with nothing, also when something lies there again
        std::fs::write(&file, "web\n").unwrap();
        let omar = own_file(&file, Some("omar")).unwrap();
        assert!(!omar.exists() && omar != amal);
        assert_eq!(own_file(&file, Some("amal")), Some(amal));
        // the sign-in screen keeps nothing
        assert_eq!(own_file(&file, None), None);
        // no account name, a link in place of the folder: nowhere
        std::os::unix::fs::symlink("/tmp", dir.join("people/eve")).unwrap();
        for bad in ["../omar", "", "a/b", "eve", "Omar", &"x".repeat(33)] {
            assert_eq!(own_file(&file, Some(bad)), None, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_removed_account_leaves_nothing_and_the_others_stay() {
        let dir = std::env::temp_dir().join(format!("svckit-removed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["amal", "omar"] {
            let own = own_file(&dir.join("apps"), Some(name)).unwrap();
            std::fs::write(own, "camera\n").unwrap();
        }
        let event = |topic: &str, names: &[&str]| RawEvent {
            topic: topic.to_owned(),
            version: 1,
            retained: true,
            payload: ultar_bus::encode(&RemovedAccounts {
                names: names.iter().map(|n| (*n).to_owned()).collect(),
            })
            .unwrap(),
        };
        assert!(!forget_removed(
            Some(&dir),
            &event("account.users", &["amal"])
        ));
        assert!(dir.join("people/amal/apps").exists());
        let gone = event(
            RemovedAccounts::TOPIC,
            &["amal", "..", "../people", "never"],
        );
        assert!(forget_removed(Some(&dir), &gone) && forget_removed(None, &gone));
        assert!(!dir.join("people/amal").exists());
        assert!(dir.join("people/omar/apps").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
