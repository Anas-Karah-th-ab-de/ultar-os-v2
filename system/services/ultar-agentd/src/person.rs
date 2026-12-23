//! Whose helper it is right now (OFFEN-PLAN 5.3a): notes, tasks, flows and the list of what was
//! done belong to one person and lie in a folder of their own, `<state>/people/<name>`. The
//! person is the one in front (`session.state`, from the session service only). At the sign-in
//! screen, or while nobody told who is in front, the helper has no such folder: it keeps
//! nothing and shows nothing kept.

use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

/// The folder of the persons' folders.
const PEOPLE: &str = "people";
/// What the helper kept for the device as a whole until 23.12.2026.
const BEFORE: [&str; 4] = ["memory", "tasks", "flows", "activity.json"];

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

/// The folder of `name` below the helper's folder `state` (made when it is missing). `None`: no
/// account name, or it cannot be made – then nothing is kept. What was kept before persons were
/// told apart goes to the first one who is in front: on a device with one person that is whose
/// it is; with several everybody could read it until now, from then on only this one can.
pub fn home(state: &Path, name: &str) -> Option<PathBuf> {
    if !is_account(name) {
        return None;
    }
    let people = state.join(PEOPLE);
    let first = !people.exists();
    let own = people.join(name);
    if !(folder(&people) && folder(&own)) {
        return None;
    }
    if first {
        for kept in BEFORE {
            let _ = std::fs::rename(state.join(kept), own.join(kept));
        }
    }
    Some(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_account_names_become_folders() {
        for good in ["amal", "a.b-c_1"] {
            assert!(is_account(good), "{good}");
        }
        for bad in [
            "",
            ".",
            "..",
            "../x",
            "a/b",
            "Amal",
            "1a",
            "a b",
            &"x".repeat(33),
        ] {
            assert!(!is_account(bad), "{bad}");
        }
    }

    #[test]
    fn each_person_has_a_folder_and_the_first_one_gets_what_was_there() {
        use std::os::unix::fs::PermissionsExt;
        let state = std::env::temp_dir().join(format!("ultar-person-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        std::fs::create_dir_all(state.join("memory")).unwrap();
        std::fs::write(state.join("memory/1.note"), "x").unwrap();
        std::fs::write(state.join("activity.json"), "{}").unwrap();
        let amal = home(&state, "amal").unwrap();
        assert!(amal.join("memory/1.note").exists() && amal.join("activity.json").exists());
        assert!(!state.join("memory").exists());
        let mode = std::fs::metadata(&amal).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        // the next person starts with nothing, also when something lies there again
        std::fs::create_dir_all(state.join("memory")).unwrap();
        let omar = home(&state, "omar").unwrap();
        assert!(!omar.join("memory").exists());
        assert_eq!(home(&state, "amal"), Some(amal));
        // a link in place of the folder is not followed
        std::os::unix::fs::symlink("/tmp", state.join("people/eve")).unwrap();
        assert_eq!(home(&state, "eve"), None);
        assert_eq!(home(&state, "../omar"), None);
        let _ = std::fs::remove_dir_all(&state);
    }
}
