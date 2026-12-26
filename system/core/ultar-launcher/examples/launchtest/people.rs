//! One person at a time on the running system (OFFEN-PLAN 1.6, `docs/archiv/architecture/adr-personen.md`).
//!
//! In every run ([`checked`]), with real cells – own users, own mounts: an app writes into its
//! data and into the documents of the person in front; the same app of the next person sees
//! nothing of it, and everything is back for the first. The launcher is killed again and again
//! while it changes persons; each time the next one has one person's things in place.
//!
//! `--personen DIR` ([`all`], `tools/kern-test/personen.sh`): the services' data lie on a disk in
//! DIR. The first run puts the things of two people there; every later one changes persons while
//! the writes of the disk are recorded, with a socket among an app's files that nobody serves any
//! more ([`left_behind`]). `--nachsehen DIR` ([`look_after`]) then runs on the
//! computer that recorded them, on the folder of every state a power cut could have left: the
//! launcher starts on it, and exactly one person's things lie in place, whole, the other's are
//! put away, whole.

use super::{install, Packages, Run, CALL, WAIT};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{
    Grant, PersonFront, PersonOutcome, Role, Start, ERROR_NOBODY, PERSON_CALL_SECONDS,
};
use ultar_bus::messages::log::Query;
use ultar_bus::{BusError, Client, ClientOptions, ErrorCode};
use ultar_launcher::config::Config;
use ultar_launcher::platform::Platform;
use ultar_launcher::Launcher;
use ultar_service::log::Logger;

/// The first one is the administrator.
const PEOPLE: [(&str, u32); 2] = [("anas", 1000), ("leila", 1002)];
const APP: &str = "notes";
const EXTRA: &str = "[open]\nschemes = [\"trash\"]\n[permissions]\nfiles = [\"documents:rw\"]\n";
/// An app that asks for the network: only the first person allows it.
const ASKS: &str = "store.asks";
/// How often the launcher is killed (the service manager waits longer before each new start).
const KILLS: u64 = 7;
/// The launcher's own user: the areas are its.
const LAUNCHER: u32 = 805;
/// Changes of persons while the writes are recorded.
const CHANGES: usize = 12;
/// The socket an ended app left among the first person's files: a node of its folder that lies on
/// no disk.
const SOCKET: &str = "appdata/notes/.cache/instance.sock";
/// What each person has on the disk of the recorded run.
const FILES: [&str; 6] = [
    "areas/documents/a/brief.txt",
    "areas/downloads/b.txt",
    "areas/desktop/.hidden",
    "areas/media-pictures/c",
    "appdata/notes/data",
    "appdata/store.asks/data",
];

fn text(error: impl std::fmt::Display) -> String {
    format!("people: {error}")
}

/// A connection as the session service.
fn sessiond(run: &Run) -> Result<Client, String> {
    let options = ClientOptions {
        connect_retry_for: WAIT,
        ..ClientOptions::named("launchtest")
    };
    Client::connect(&run.at("run/bus/sessiond.sock"), options).map_err(text)
}

fn person((user, uid): (&str, u32)) -> PersonFront {
    PersonFront {
        user: user.into(),
        uid: Some(uid),
        owner: Some(PEOPLE[0].1),
    }
}

/// `who` signs in: their things are put in place.
fn front(sessiond: &Client, who: (&str, u32)) -> Result<(), String> {
    let wait = Duration::from_secs(PERSON_CALL_SECONDS);
    match sessiond.call(&person(who), wait).map(|r| r.outcome) {
        Ok(PersonOutcome::Done) => Ok(()),
        other => Err(format!("people: {} in front: {other:?}", who.0)),
    }
}

/// The notes app, opened anew by whoever is in front.
struct Notes<'a> {
    admin: &'a Client,
    read: usize,
}

impl Notes<'_> {
    fn open(&self, note: &str) -> Result<(), BusError> {
        let start = Start {
            app: APP.into(),
            role: Role::Ui,
            activation_token: None,
            uri: (!note.is_empty()).then(|| format!("trash:///{note}")),
            new_window: false,
        };
        self.admin.call(&start, CALL).map(|_| ())
    }

    /// It writes `note` (when not empty) into its data and the documents; what it sees there.
    fn look(&mut self, note: &str) -> Result<String, String> {
        self.open(note).map_err(text)?;
        let deadline = Instant::now() + WAIT;
        loop {
            let query = Query {
                service: Some(format!("app-{APP}")),
                ..Query::default()
            };
            let records = self
                .admin
                .call(&query, CALL)
                .map_or(Vec::new(), |r| r.records);
            let said = records.into_iter().filter_map(|r| r.text);
            let mut said: Vec<String> = said.filter(|l| l.starts_with("NOTES ")).collect();
            if said.len() > self.read {
                self.read = said.len();
                return Ok(said.pop().unwrap_or_default());
            }
            if Instant::now() > deadline {
                return Err("people: the notes app says nothing".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// `who` opens it, writes `note` and must see `sees`, in both places.
    fn must_see(&mut self, who: &str, note: &str, sees: &str) -> Result<(), String> {
        let said = self.look(note)?;
        if said == format!("NOTES data=[{sees}] documents=[{sees}]") {
            return Ok(());
        }
        Err(format!("people: {who} sees {said:?}, not [{sees}]"))
    }
}

/// The process of the launcher of this run (its cells have other arguments).
fn launcher_pid(run: &Run) -> Result<u32, String> {
    let config = run.at("etc/launcher.toml").display().to_string();
    let processes = std::path::Path::new("/proc");
    let entries = std::fs::read_dir(processes).map_err(text)?.flatten();
    let pids = entries.filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok());
    let is = |pid: &u32| {
        let line =
            std::fs::read(processes.join(pid.to_string()).join("cmdline")).unwrap_or_default();
        let line = String::from_utf8_lossy(&line).into_owned();
        let mut words = line.split('\0');
        let program = words.next().unwrap_or_default();
        program.ends_with("/ultar-launcher") && words.any(|w| w == config)
    };
    pids.into_iter()
        .find(is)
        .ok_or_else(|| "people: no launcher".into())
}

/// The launcher is killed at different moments of a change.
fn killed(run: &Run, sessiond: &Client, notes: &mut Notes) -> Result<(), String> {
    for round in 0..KILLS {
        let who = PEOPLE[(round % 2) as usize];
        let sees = ["note-a", "note-b"][(round % 2) as usize];
        let pid = launcher_pid(run)?;
        let asking = sessiond.clone();
        let change = std::thread::spawn(move || front(&asking, who).is_ok());
        std::thread::sleep(Duration::from_millis(3 * round * round));
        ultar_sys::cell::send_signal(pid, ultar_sys::cell::StopSignal::Kill).map_err(text)?;
        let done = change.join().unwrap_or_default();
        super::checks::wait_ready(notes.admin)?;
        let lies = places(run)?;
        let after = 3 * round * round;
        println!("LAUNCHER: killed {after} ms into a change (done {done}): {lies} lies there");
        // the new launcher knows nobody in front: no app starts on anybody's files
        match notes.open("") {
            Err(BusError::Remote(ErrorCode::Service(ERROR_NOBODY))) => {}
            other => return Err(format!("people: nobody in front, and an app: {other:?}")),
        }
        front(sessiond, who)?;
        notes.must_see(who.0, "", sees)?;
    }
    Ok(())
}

/// The one note in the data of the app and in the documents: the same person's in both.
fn places(run: &Run) -> Result<String, String> {
    let note = |at: &str| {
        let entries = std::fs::read_dir(run.data().join(at))
            .into_iter()
            .flatten()
            .flatten();
        let names = entries.map(|e| e.file_name().to_string_lossy().into_owned());
        names
            .filter(|n| n.starts_with("note-"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let (data, documents) = (note(&format!("appdata/{APP}")), note("areas/documents"));
    if data == documents && ["note-a", "note-b"].contains(&data.as_str()) {
        return Ok(data);
    }
    Err(format!("people: mixed up: {data:?} and {documents:?}"))
}

/// Apps belong to somebody's session: before the first sign-in none starts, whoever asks. Then
/// the first person of the run is in front.
pub fn first(run: &Run, admin: &Client) -> Result<(), String> {
    let notes = Notes { admin, read: 0 };
    match notes.open("") {
        Err(BusError::Remote(ErrorCode::Service(ERROR_NOBODY))) => {}
        other => {
            return Err(format!(
                "people: nobody signed in yet, and an app: {other:?}"
            ))
        }
    }
    println!("LAUNCHER: people: nothing starts before the first sign-in");
    front(&sessiond(run)?, PEOPLE[0])
}

/// The part of every run.
pub fn checked(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    let package = packages.make(&run.bin, APP, &["notes"], EXTRA, true)?;
    install(admin, package)?;
    let (sessiond, mut notes) = (sessiond(run)?, Notes { admin, read: 0 });
    let [anas, leila] = PEOPLE;
    for (who, note, sees) in [
        (anas, "note-a", "note-a"),
        (leila, "", ""),
        (anas, "", "note-a"),
        (leila, "note-b", "note-b"),
        (anas, "", "note-a"),
    ] {
        front(&sessiond, who)?;
        notes.must_see(who.0, note, sees)?;
    }
    println!("LAUNCHER: people: each sees only their own notes, in the data and the documents");
    killed(run, &sessiond, &mut notes)
}

/// `--personen DIR`: the first run prepares the disk, every later one changes persons.
pub fn all(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    super::checks::wait_ready(admin)?;
    let sessiond = sessiond(run)?;
    if run.data().join("people/state").exists() {
        for n in 0..CHANGES {
            let who = PEOPLE[n % 2];
            front(&sessiond, who)?;
            if n == 0 {
                left_behind(&run.data().join(SOCKET)).map_err(text)?;
            }
            went_along(&run.data(), who)?;
            println!("PERSONEN: change {} done", n + 1);
        }
        return Ok(());
    }
    let notes = install(
        admin,
        packages.make(&run.bin, APP, &["notes"], EXTRA, true)?,
    )?;
    let extra = "[permissions]\nnetwork = \"ask\"\n";
    let asks = install(
        admin,
        packages.make(&run.bin, ASKS, &["info"], extra, false)?,
    )?;
    for who in PEOPLE.into_iter().rev() {
        front(&sessiond, who)?;
        for at in FILES {
            let owner = match at.split('/').nth(1) {
                Some(APP) => notes,
                Some(ASKS) => asks,
                _ => LAUNCHER,
            };
            put(&run.data(), at, owner, &who.1.to_string()).map_err(text)?;
        }
    }
    let grant = Grant {
        app: ASKS.into(),
        permission: "network".into(),
    };
    admin.call(&grant, CALL).map(|_| ()).map_err(text)
}

/// Leaves a socket at `at` as the office app did on the G1 (25.12.2026): made in a folder of the
/// app's, and its program is gone. The kernel did not move that folder, and the second person
/// could not sign in.
fn left_behind(at: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{chown, MetadataExt};
    let below = at.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let app = below.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let owner = std::fs::metadata(app)?.uid();
    let _ = std::fs::create_dir(below);
    let _ = std::fs::remove_file(at);
    drop(std::os::unix::net::UnixListener::bind(at)?);
    for own in [below, at] {
        chown(own, Some(owner), None)?;
    }
    Ok(())
}

/// [`SOCKET`] lies with the other things of the first person, wherever these are now.
fn went_along(data: &Path, front: (&str, u32)) -> Result<(), String> {
    use std::os::unix::fs::FileTypeExt;
    let away = data.join("people").join(PEOPLE[0].1.to_string());
    let (here, there) = (data.join(SOCKET), away.join(SOCKET));
    let is = |at: &Path| std::fs::symlink_metadata(at).is_ok_and(|m| m.file_type().is_socket());
    let wanted = front == PEOPLE[0];
    if (is(&here), is(&there)) == (wanted, !wanted) {
        return Ok(());
    }
    let lies = (is(&here), is(&there));
    let name = front.0;
    Err(format!(
        "people: {name} in front, the socket the app left: (here, away) {lies:?}"
    ))
}

/// Writes the file `at` below `root` as an app would have: what is made for it is `owner`'s.
fn put(root: &Path, at: &str, owner: u32, text: &str) -> std::io::Result<()> {
    let mut path = root.to_path_buf();
    for part in Path::new(at) {
        path.push(part);
        if path == root.join(at) {
            std::fs::write(&path, text)?;
            std::fs::File::open(&path)?.sync_all()?;
        } else if std::fs::create_dir(&path).is_err() {
            continue;
        }
        std::os::unix::fs::chown(&path, Some(owner), None)?;
    }
    Ok(())
}

fn contents(below: &Path, all: &mut BTreeSet<(PathBuf, String)>) {
    for entry in std::fs::read_dir(below).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            contents(&path, all);
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            all.insert((path, text));
        }
    }
}

/// Whose things lie below `root`: every file of one person, or none.
fn owner(root: &Path) -> Result<Option<u32>, String> {
    let mut all = BTreeSet::new();
    for own in ["areas", "appdata"] {
        contents(&root.join(own), &mut all);
    }
    let owners: BTreeSet<&String> = all.iter().map(|(_, text)| text).collect();
    match owners.first() {
        None => Ok(None),
        Some(one) if owners.len() == 1 && all.len() == FILES.len() => {
            one.parse().map(Some).map_err(text)
        }
        _ => Err(format!("people: mixed up or not whole: {all:?}")),
    }
}

/// The launcher on the folder of a disk after a power cut, without cells (nothing is started).
fn launcher_on(dir: &Path) -> Result<std::sync::Arc<Launcher>, String> {
    let d = dir.display();
    // the launcher reads what it kept only for the range of user ids it was made for: the device's
    let uids = Config::parse(super::CONFIG).map_err(text)?.uids;
    let config = format!(
        "uid_first = {}\nuid_last = {}\nsystem_view = [\"/usr\"]\n\
         accept_missing = [\"ids\", \"cell\", \"groups\", \"net\"]\n[paths]\n\
         state_dir = \"{d}/launcher\"\ndata_root = \"{d}/appdata\"\ncell_root = \"{d}/cells\"\n\
         system_keys = \"{d}/keys/system\"\nstore_keys = \"{d}/keys\"\n\
         programs_root = \"{d}/programs\"\nident_secret = \"{d}/ident\"\n\
         areas_root = \"{d}/areas\"\npeople_root = \"{d}/people\"\n",
        uids.first, uids.last
    );
    for sub in ["keys/system", "cells"] {
        std::fs::create_dir_all(dir.join(sub)).map_err(text)?;
    }
    let config = Config::parse(&config).map_err(text)?;
    let helper = std::env::current_exe().map_err(text)?;
    let platform = Platform::seen(None, None);
    Launcher::open(config, platform, helper, Logger::discard()).map_err(text)
}

/// `--nachsehen DIR`: whose things lie in place after the launcher's start on DIR.
pub fn look_after(dir: &Path) -> Result<u32, String> {
    let mut before = BTreeSet::new();
    for own in ["areas", "appdata"] {
        contents(&dir.join(own), &mut before);
    }
    let owners: BTreeSet<&String> = before.iter().map(|(_, text)| text).collect();
    if owners.len() > 1 {
        return Err(format!("people: two people in one place: {before:?}"));
    }
    let launcher = launcher_on(dir)?;
    let first = owner(dir)?.ok_or("people: nobody's things lie in place")?;
    let home = |uid: u32| dir.join("people").join(uid.to_string());
    let [anas, leila] = PEOPLE;
    let other = if first == anas.1 { leila } else { anas };
    let back = if first == anas.1 { anas } else { leila };
    for (who, away) in [(back, other), (other, back), (back, other)] {
        let outcome = launcher.person_front(&person(who));
        if outcome != PersonOutcome::Done {
            return Err(format!("people: {} in front: {outcome:?}", who.0));
        }
        let (here, there) = (owner(dir)?, owner(&home(away.1))?);
        if (here, there) != (Some(who.1), Some(away.1)) || owner(&home(who.1))?.is_some() {
            return Err(format!(
                "people: {who:?} in front: {here:?}, away {there:?}"
            ));
        }
        let declared = launcher.permissions(ASKS).map_err(text)?.declared;
        if declared.iter().any(|p| p.granted) != (who == anas) {
            return Err(format!("people: {who:?} in front: {declared:?}"));
        }
    }
    Ok(first)
}
