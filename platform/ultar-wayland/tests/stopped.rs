//! The launcher ends a cell (signing out, switching off, a new version of the app): what the
//! program saved last still reaches the person's file. The program is a script that asks for a
//! file as Wine's file dialog does (`src/files/slips.rs`).

mod common;

use common::launcher::{Choice, Launcher};
use common::Harness;
use rustix::process::{kill_process, Pid, Signal};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::cellfiles::{Ask, CHANNEL_ENV, UNSAVED, UNSAVED_LIST};
use ultar_wayland::files::Files;

const WAIT: Duration = Duration::from_secs(20);

/// Opens the person's file and saves into it, says so, and goes on with `then`.
fn program(dir: &Path, then: &str) -> String {
    let script = format!(
        "#!/bin/sh\ncd \"$HOME/.ultar-files\" || exit 9\n\
         echo open >ask/1.new; mv ask/1.new ask/1.ask\n\
         until [ -e ask/1.done ]; do sleep 0.05; done\n\
         copy=$(sed -n 2p ask/1.done)\n\
         printf 'the last word' >\"$copy\"; : >\"$HOME/saved\"\n{then}\n"
    );
    let path = dir.join("ultar-wine-app");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_str().unwrap().to_owned()
}

struct Ended {
    code: Option<i32>,
    /// From the request to the end.
    after: Duration,
    /// What the person's file holds.
    file: String,
    /// What was kept beside it.
    unsaved: Vec<PathBuf>,
    /// The list from which the launcher tells the person.
    list: String,
}

/// Asks the bridge to end right after the program has saved.
fn stopped(name: &str, then: &str) -> Ended {
    let dir = std::env::temp_dir().join(format!("uwl-stopped-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let person = dir.join("Brief.txt");
    std::fs::write(&person, "old").unwrap();
    let (_launcher, channel) = Launcher::start(vec![Choice::File(person.clone(), true)], true);
    let env = [(CHANNEL_ENV, "0"), ("HOME", home.to_str().unwrap())];
    let input = OwnedFd::from(channel).into();
    let mut h = Harness::start_input(name, &[&program(&dir, then)], &env, input);
    assert!(h.pump_until(WAIT, |_| home.join("saved").exists()));
    let begin = Instant::now();
    kill_process(Pid::from_child(&h.bridge), Signal::TERM).unwrap();
    let code = h.exit_code(WAIT);
    let after = begin.elapsed();
    let unsaved = std::fs::read_dir(home.join(UNSAVED));
    let unsaved = unsaved.into_iter().flatten().flatten();
    let ended = Ended {
        code,
        after,
        file: std::fs::read_to_string(&person).unwrap(),
        unsaved: unsaved.map(|e| e.path()).collect(),
        list: std::fs::read_to_string(home.join(UNSAVED_LIST)).unwrap_or_default(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    ended
}

#[test]
fn what_was_saved_right_before_the_end_reaches_the_persons_file() {
    // on its way out by itself, as after its last window closed
    let end = stopped("goes", "sleep 0.7; exit 3");
    assert_eq!((end.code, end.file.as_str()), (Some(3), "the last word"));
    assert!(end.unsaved.is_empty() && end.list.is_empty());
    // one that would stay is asked itself
    let end = stopped("stays", "exec sleep 30");
    assert_eq!((end.code, end.file.as_str()), (Some(143), "the last word"));
    assert!(end.after < Duration::from_secs(10), "{:?}", end.after);
}

#[test]
fn half_a_file_never_takes_the_place_of_the_persons() {
    // still writing when it is ended: the person's file stays, the rest is kept beside it
    let until = "end=$(($(date +%s) + 20)); until [ \"$(date +%s)\" -ge $end ]";
    let end = stopped("writes", &format!("{until}; do printf x >>\"$copy\"; done"));
    assert_eq!((end.code, end.file.as_str()), (Some(143), "old"));
    assert_eq!((end.unsaved.len(), end.list.as_str()), (1, "Brief.txt\n"));
}

#[test]
fn what_an_earlier_run_left_is_said_to_the_launcher_once() {
    let dir = std::env::temp_dir().join(format!("uwl-stopped-left-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (home, run) = (dir.join("home"), dir.join("run"));
    let left = home.join(".ultar-files/1");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(left.join("Brief.txt"), "work of an hour").unwrap();
    let start = || {
        let (launcher, bridge) = Launcher::start(vec![Choice::Nothing], true);
        let files = Files::with(bridge, &run, &home, false).unwrap();
        files.finish(false);
        let asked = launcher.asked.lock().unwrap().clone();
        asked
    };
    assert!(matches!(start()[..], [Ask::Kept { .. }]));
    let list = std::fs::read_to_string(home.join(UNSAVED_LIST));
    assert_eq!(list.unwrap(), "Brief.txt\n");
    assert!(start().is_empty(), "nothing new");
    let _ = std::fs::remove_dir_all(&dir);
}
