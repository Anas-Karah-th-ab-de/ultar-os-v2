//! One person at a time (OFFEN-PLAN 1.6, `docs/archiv/architecture/adr-personen.md`), end to end on
//! Linux: broker, settings, credential, account and session service and the launcher are real
//! processes with the shipped bus rules, people sign in with the state machine of the lock
//! screens. What one person wrote, chose and allowed is not there for the next and is all back
//! for them; without the launcher nobody else comes in; whenever it is killed while persons
//! change, exactly one person's things are in place; a removed account leaves nothing behind.

mod device;
mod lock;

use device::{root, until, Device, PEOPLE, WAIT};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::account_local::{
    CreateUser, LocalUsers, RemoveData, RemoveUser, UserKind, UsersReply,
};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::launcher::{Grant, Permissions, ShareList};
use ultar_bus::messages::session::{SessionOutcome, SignOut, SwitchUser};
use ultar_bus::messages::settings::{Get, Set, SettingValue};
use ultar_bus::{BusError, ErrorCode};
use ultar_lock_core::SignInError;

const THEME: &str = "appearance.theme";

/// Every file below `dir` with its text.
fn files(dir: &Path) -> BTreeMap<PathBuf, String> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            all.extend(files(&path));
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            all.insert(path, text);
        }
    }
    all
}

impl Device {
    fn password(name: &str) -> &'static str {
        PEOPLE.iter().find(|(n, _)| *n == name).unwrap().1
    }

    /// `name` signs in with their password; why not, when they are not let in.
    fn sign_in(&self, name: &str) -> Option<SignInError> {
        self.lock.sign_in(name, Self::password(name), || ())
    }

    fn comes(&self, name: &str) {
        assert_eq!(self.sign_in(name), None, "{name} is let in");
        assert_eq!(self.lock.in_front().as_deref(), Some(name));
    }

    /// The person in front signs out; afterwards the screen is locked and nobody is in front.
    fn leaves(&self) {
        assert_eq!(self.asks(&SignOut {}).outcome, SessionOutcome::Done);
        until("nobody is in front", || self.lock.in_front().is_none());
        assert!(self.lock.is_locked());
    }

    /// What lies in place: the files and the app data of whoever is in front.
    fn in_place(&self) -> BTreeMap<PathBuf, String> {
        let mut all = files(&self.dir.join("data/areas"));
        all.extend(files(&self.dir.join("data/appdata")));
        all
    }

    /// Three files of `name` where the apps of the person in front write.
    fn writes(&self, name: &str) {
        for at in [
            "areas/documents/letters/a.txt",
            "areas/desktop/.b",
            "appdata/viewer/c",
        ] {
            let at = self.dir.join("data").join(at);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, format!("secret of {name}")).unwrap();
        }
    }

    /// Whose files lie in place: all three of one person, or nobody's.
    fn owner(&self) -> Option<String> {
        let all = self.in_place();
        let secrets: Vec<&String> = all.values().filter(|t| t.contains("secret of")).collect();
        let first = secrets.first()?;
        assert!(
            secrets.iter().all(|s| s == first),
            "two people in one place: {all:?}"
        );
        assert_eq!(secrets.len(), 3, "not whole: {all:?}");
        Some(first.rsplit(' ').next().unwrap().to_owned())
    }

    fn theme(&self) -> SettingValue {
        let get = Get { key: THEME.into() };
        self.settings.call(&get, WAIT).unwrap().value.unwrap()
    }

    fn allowed(&self) -> bool {
        let app = "store.net".to_owned();
        let declared = self.asks(&Permissions { app }).declared;
        declared.iter().any(|p| p.name == "network" && p.granted)
    }
}

#[test]
fn what_one_person_leaves_the_next_never_finds() {
    let mut d = Device::new("change");
    assert!(d.lock.is_locked() && d.lock.in_front().is_none());
    // nobody signed in yet: no app starts, whoever asks; what lies there (an update brought it)
    // is the first administrator's
    let nobody = |d: &Device| {
        let opened = d.open_notes("");
        matches!(opened, Err(BusError::Remote(ErrorCode::Service(17))))
    };
    assert!(nobody(&d));
    d.writes("anas");
    d.comes("anas");
    assert_eq!(d.owner().as_deref(), Some("anas"));
    assert_eq!(d.notes("note-anas"), ["note-anas"]);
    let light = SettingValue::Text("light".into());
    let (key, value) = (THEME.to_owned(), light.clone());
    assert!(d.settings.call(&Set { key, value }, WAIT).unwrap().changed);
    // only locked, the session is his: her right password does not let her in (S-1)
    d.lock.lock();
    assert_eq!(d.sign_in("leila"), Some(SignInError::OtherUser));
    assert!(d.lock.is_locked() && d.app_runs(), "his app goes on");
    assert_eq!(
        d.notes(""),
        ["note-anas"],
        "and starts anew behind the lock"
    );
    d.comes("anas");
    // he signs out: his app ends, and while nobody is in front none starts
    d.leaves();
    assert!(!d.app_runs() && nobody(&d));
    // she comes: nothing of his is there, in no place and for no app
    d.comes("leila");
    assert_eq!(d.owner(), None);
    let seen = d.in_place();
    assert!(
        !seen.keys().any(|at| at.to_string_lossy().contains("anas")),
        "{seen:?}"
    );
    assert_eq!(d.notes(""), [""; 0]);
    assert_ne!(d.theme(), light);
    assert!(d.admin.call(&ShareList, WAIT).unwrap().shares.is_empty());
    d.writes("leila");
    assert_eq!(d.notes("note-leila"), ["note-leila"]);
    // she lets him in directly: she is signed out on the way, and he has all of his again
    let user = "anas".to_owned();
    assert_eq!(d.asks(&SwitchUser { user }).outcome, SessionOutcome::Done);
    d.comes("anas");
    assert_eq!(d.owner().as_deref(), Some("anas"));
    assert_eq!(d.notes(""), ["note-anas"]);
    assert_eq!(d.theme(), light);
    d.leaves();
    d.comes("leila");
    assert_eq!(d.owner().as_deref(), Some("leila"));
}

/// The counter-check: when the files cannot be changed over, nobody else is let in – the lock
/// screen says why, and what lies there stays the person's who was in front.
#[test]
fn without_the_change_of_the_files_nobody_else_comes_in() {
    let mut d = Device::new("nobody");
    d.comes("anas");
    d.writes("anas");
    d.leaves();
    d.kill("ultar-launcher");
    assert_eq!(d.sign_in("leila"), Some(SignInError::Files));
    assert!(d.lock.is_locked() && d.lock.in_front().is_none());
    assert_eq!(d.owner().as_deref(), Some("anas"));
    // with the launcher back she is let in, to nothing of his
    d.start("ultar-launcher");
    d.launcher_up();
    d.comes("leila");
    assert_eq!(d.owner(), None);
}

/// The session service starts again while a session is locked: it is still that person's.
#[test]
fn a_locked_session_stays_its_owners_when_the_session_service_starts_again() {
    let mut d = Device::new("again");
    d.comes("anas");
    d.writes("anas");
    d.lock.lock();
    d.kill("ultar-sessiond");
    d.start("ultar-sessiond");
    assert_eq!(d.sign_in("leila"), Some(SignInError::OtherUser));
    assert_eq!(d.owner().as_deref(), Some("anas"));
    d.comes("anas");
}

/// `kill -9` of the launcher at any moment of a change of persons: the next one has exactly one
/// person's things in place, whole, and whoever signs in then has their own.
#[test]
fn whenever_the_launcher_is_killed_nobody_gets_the_things_of_somebody_else() {
    let mut d = Device::new("kills");
    for (name, _) in PEOPLE {
        d.comes(name);
        d.writes(name);
        d.leaves();
    }
    let rounds = std::env::var("ULTAR_E2E_ROUNDS")
        .ok()
        .and_then(|n| n.parse().ok());
    let (mut let_in, mut kept_out) = (0, 0);
    for round in 0..rounds.unwrap_or(24) {
        let name = PEOPLE[round % 2].0;
        let (pid, after) = (d.pid("ultar-launcher"), 7 * round as u64 % 60);
        let mut killer = None;
        let refused = d.lock.sign_in(name, Device::password(name), || {
            killer = Some(std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(after));
                let _ = ultar_sys::cell::send_signal(pid, ultar_sys::cell::StopSignal::Kill);
            }));
        });
        killer.unwrap().join().unwrap();
        d.kill("ultar-launcher");
        d.start("ultar-launcher");
        d.launcher_up();
        let lies = d.owner().expect("one person's things");
        match refused {
            None => let_in += 1,
            Some(why) => {
                assert_eq!(why, SignInError::Files, "round {round}");
                assert!(d.lock.is_locked());
                kept_out += 1;
                d.comes(name);
            }
        }
        // (let in and killed right after: the session service has them put in place again)
        until("they have their own", || d.owner().as_deref() == Some(name));
        eprintln!("round {round}: killed after {after} ms, {lies}'s things lay there");
        d.leaves();
    }
    eprintln!("{let_in} let in, {kept_out} kept out until the launcher was back");
}

fn users(reply: Result<UsersReply, BusError>) -> LocalUsers {
    reply.unwrap().outcome.unwrap()
}

/// Her account is removed, her files are kept: they are with the administrator, and nothing else
/// of hers is anywhere; nobody gets her name again.
#[test]
fn a_removed_account_leaves_its_files_to_the_administrator_and_nothing_else() {
    let mut d = Device::new("removed");
    d.comes("leila");
    d.writes("leila");
    assert_eq!(d.notes("note-leila"), ["note-leila"]);
    let (key, value) = (THEME.to_owned(), SettingValue::Text("light".into()));
    d.settings.call(&Set { key, value }, WAIT).unwrap();
    let own = d.dir.join("data/settings/person-leila.toml");
    until("her own settings are kept", || own.exists());
    d.leaves();
    d.comes("anas");
    let user = "leila".to_owned();
    let data = RemoveData::Keep;
    let left = users(d.settings.call(&RemoveUser { user, data }, WAIT));
    assert_eq!(left.users.len(), 1);
    let kept: Vec<_> = d
        .in_place()
        .into_iter()
        .filter(|(_, t)| t == "secret of leila")
        .collect();
    assert_eq!(
        kept.len(),
        2,
        "her documents and her desktop, not her app's data: {kept:?}"
    );
    let place = d.dir.join("data/areas/documents");
    assert!(
        kept.iter().all(|(at, _)| at.starts_with(&place)),
        "{kept:?}"
    );
    until("her settings are gone", || !own.exists());
    let people = d.dir.join("data/people");
    until("her folder is gone", || {
        !files(&people).values().any(|text| text.contains("leila"))
    });
    d.lock.lock();
    assert_eq!(d.sign_in("leila"), Some(SignInError::Wrong));
    let again = CreateUser {
        name: "leila".into(),
        display_name: "Leila".into(),
        password: Secret::new("another-Sesame-3".into()),
        confirm: Secret::new("another-Sesame-3".into()),
        ..CreateUser::default()
    };
    let refused = d.settings.call(&again, WAIT).unwrap().outcome.unwrap_err();
    assert_eq!(refused.reason.key, "accountd.refused.name_retired");
}

/// Somebody new can sign in at once (the bug of 24.12.: "can only be removed"), and finds a
/// device with nothing of anybody on it. (Only root can give a home folder to somebody else.)
#[test]
fn somebody_new_signs_in_at_once() {
    if !root() {
        return eprintln!("not root: no home folder for somebody else");
    }
    let d = Device::new("new");
    d.comes("anas");
    d.writes("anas");
    let nora = CreateUser {
        name: "nora".into(),
        display_name: "Nora".into(),
        password: Secret::new("nora-Sesame-4".into()),
        confirm: Secret::new("nora-Sesame-4".into()),
        kind: UserKind::Standard,
    };
    let known = users(d.settings.call(&nora, WAIT));
    let her = known.users.iter().find(|u| u.name == "nora").unwrap();
    assert!(her.can_sign_in, "{known:?}");
    d.leaves();
    d.lock.know_people();
    assert_eq!(d.lock.sign_in("nora", "nora-Sesame-4", || ()), None);
    assert_eq!(d.owner(), None);
}

/// What the person allowed an app is theirs, too.
#[test]
fn a_permission_is_not_the_next_persons() {
    let d = Device::new("allowed");
    d.comes("anas");
    assert!(!d.allowed(), "asked for first");
    let grant = Grant {
        app: "store.net".into(),
        permission: "network".into(),
    };
    d.asks(&grant);
    assert!(d.allowed());
    d.leaves();
    d.comes("leila");
    assert!(!d.allowed(), "he allowed it, not she");
    d.leaves();
    d.comes("anas");
    assert!(d.allowed());
}
