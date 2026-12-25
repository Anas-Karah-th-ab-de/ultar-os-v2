//! Tests of the reports from the bus: a broker with the shipped kind of rules, a stand-in
//! for the shell and one for the sound server, and the launcher's follow loop.

use super::decide::Signal;
use super::tests::FakeGroup;
use super::wired_tests::{open_launcher, tick, CHAT};
use super::{HEARD_SOUND, HEARD_WINDOWS};
use crate::launcher::{lock, Launcher};
use crate::windows::Fate;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::audio::AudioStreams;
use ultar_bus::messages::shell::ShellWindows;
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_service::{Lifecycle, StopCause};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
subscribe = ["shell.windows", "audio.streams"]

[[rule]]
identity = "system.shell"
publish = ["shell.windows"]

[[rule]]
identity = "system.audiod"
publish = ["audio.streams"]
"#;

const BOTH: u8 = HEARD_WINDOWS | HEARD_SOUND;

fn broker(dir: &Path) -> Broker {
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    Broker::builder(Policy::from_toml_str(POLICY).unwrap())
        .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
        .listen(&dir.join("shell.sock"), fixed("system.shell"))
        .listen(&dir.join("audiod.sock"), fixed("system.audiod"))
        .start()
        .unwrap()
}

fn connect(dir: &Path, socket: &str) -> Client {
    let options = ClientOptions {
        reconnect_min: Duration::from_millis(10),
        reconnect_max: Duration::from_millis(50),
        ..ClientOptions::named("stand-in")
    };
    Client::connect(&dir.join(socket), options).unwrap()
}

/// Waits until the launcher heard exactly `bits` (its follow loop polls every 200 ms).
fn heard(launcher: &Launcher, bits: u8) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while lock(&launcher.core).sleep.heard != bits {
        assert!(Instant::now() < deadline, "heard never became {bits}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The follow loop of `launcher` on a thread; the returned closure ends it.
fn follow(dir: &Path, launcher: &Arc<Launcher>) -> impl FnOnce() {
    let life = Lifecycle::new();
    let serving = {
        let (launcher, life) = (Arc::clone(launcher), life.clone());
        let socket = dir.join("launcher.sock");
        std::thread::spawn(move || crate::follow::serve(socket, launcher, life))
    };
    move || {
        life.request_stop(StopCause::Request);
        serving.join().unwrap();
    }
}

/// As shipped no cell sleeps. The windows are heard all the same: what became of an app that
/// ends by itself (`crate::unexpected`) depends on them.
#[test]
fn the_windows_are_heard_where_no_cell_sleeps() {
    let fake = FakeGroup::new("bus-off");
    let dir = fake.root().to_path_buf();
    let _broker = broker(&dir);
    let shell = connect(&dir, "shell.sock");
    let launcher = open_launcher(&fake, false);
    let chat = crate::appid::AppId::new(CHAT).unwrap();
    lock(&launcher.core).sleep.windows.starts(&chat);
    let fate = || {
        let core = lock(&launcher.core);
        let windows = &core.sleep.windows;
        windows.fate(&chat, Duration::from_secs(9), Instant::now())
    };
    assert_eq!(fate(), Some(Fate::NeverOpened));
    windows(&shell, &[CHAT]);
    let stop = follow(&dir, &launcher);
    eventually("the window was never heard", || {
        fate() == Some(Fate::Crashed)
    });
    assert_eq!(lock(&launcher.core).sleep.heard, 0, "not for the sleep");
    stop();
}

fn windows(shell: &Client, apps: &[&str]) {
    shell.publish(&ShellWindows::of(apps)).unwrap();
}

fn eventually(what: &str, mut holds: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !holds() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether only time is missing for [`CHAT`] to sleep: its window was shown and went away.
fn put_away(launcher: &Launcher) -> bool {
    let core = lock(&launcher.core);
    let rules = &core.sleep.rules;
    core.instances.values().all(|i| i.nap.due(rules).is_some())
}

/// The shell shows [`CHAT`]'s window and then none; the launcher saw both.
fn show_and_put_away(shell: &Client, launcher: &Launcher) {
    windows(shell, &[CHAT]);
    eventually("the window was never heard", || {
        lock(&launcher.core).sleep.heard & HEARD_WINDOWS != 0
    });
    windows(shell, &[]);
    eventually("the empty report never arrived", || put_away(launcher));
}

#[test]
fn the_reports_of_shell_and_sound_server_reach_the_decision() {
    let fake = FakeGroup::new("bus");
    let dir = fake.root().to_path_buf();
    let _broker = broker(&dir);
    let (shell, audiod) = (connect(&dir, "shell.sock"), connect(&dir, "audiod.sock"));
    // retained before the launcher listens: it hears both at once
    windows(&shell, &[CHAT]);
    audiod.publish(&AudioStreams::default()).unwrap();
    let launcher = open_launcher(&fake, true);
    let stop = follow(&dir, &launcher);
    heard(&launcher, BOTH);
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0", "its window is shown");
    // the window is minimised or closed: the shell names the app no more
    windows(&shell, &[]);
    eventually("the empty report never arrived", || put_away(&launcher));
    tick(&launcher, 31);
    assert_eq!(fake.freeze(), "1");
    // it plays: awake at once, and it stays so however long
    audiod.publish(&AudioStreams::of([CHAT])).unwrap();
    eventually("the stream did not wake it", || fake.freeze() == "0");
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    stop();
    assert_eq!(
        lock(&launcher.core).sleep.heard,
        0,
        "nobody listens any more"
    );
}

#[test]
fn without_the_windows_report_nothing_sleeps() {
    let fake = FakeGroup::new("no-windows");
    let dir = fake.root().to_path_buf();
    let _broker = broker(&dir);
    let audiod = connect(&dir, "audiod.sock");
    let launcher = open_launcher(&fake, true);
    let stop = follow(&dir, &launcher);
    audiod.publish(&AudioStreams::default()).unwrap();
    heard(&launcher, HEARD_SOUND);
    // even a cell that only waits for the time (put there by hand, no report said so)
    let mut core = lock(&launcher.core);
    for shown in [true, false] {
        core.sleep_feed(Instant::now(), |_, _| Some(Signal::Windows(shown)));
    }
    drop(core);
    assert!(put_away(&launcher));
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    stop();
}

#[test]
fn without_the_sound_report_every_app_counts_as_playing() {
    let fake = FakeGroup::new("no-sound");
    let dir = fake.root().to_path_buf();
    let _broker = broker(&dir);
    let shell = connect(&dir, "shell.sock");
    let launcher = open_launcher(&fake, true);
    let stop = follow(&dir, &launcher);
    show_and_put_away(&shell, &launcher);
    assert_eq!(lock(&launcher.core).sleep.heard, HEARD_WINDOWS);
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    stop();
}

#[test]
fn a_shell_that_ends_wakes_every_app_and_the_next_shell_is_enough() {
    let fake = FakeGroup::new("shell-gone");
    let dir = fake.root().to_path_buf();
    let _broker = broker(&dir);
    let (shell, audiod) = (connect(&dir, "shell.sock"), connect(&dir, "audiod.sock"));
    let launcher = open_launcher(&fake, true);
    let stop = follow(&dir, &launcher);
    audiod.publish(&AudioStreams::default()).unwrap();
    show_and_put_away(&shell, &launcher);
    heard(&launcher, BOTH);
    tick(&launcher, 31);
    assert_eq!(fake.freeze(), "1");
    // the shell dies while the bus and the sound server go on
    drop(shell);
    eventually("the end of the shell did not wake it", || {
        fake.freeze() == "0"
    });
    heard(&launcher, HEARD_SOUND);
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0", "nobody says which windows are shown");
    // a launcher that listens only now is not told what the dead shell had said
    let late = connect(&dir, "launcher.sock");
    let old = late.subscribe::<ShellWindows>().unwrap();
    assert!(matches!(old.try_recv(), Ok(None)));
    // the next shell reports; the sound server has nothing new to say
    let shell = connect(&dir, "shell.sock");
    show_and_put_away(&shell, &launcher);
    heard(&launcher, BOTH);
    tick(&launcher, 31);
    assert_eq!(fake.freeze(), "1");
    stop();
}

#[test]
fn a_sound_server_that_ends_wakes_every_app_until_the_next_one_reports() {
    let fake = FakeGroup::new("sound-gone");
    let dir = fake.root().to_path_buf();
    let _broker = broker(&dir);
    let (shell, audiod) = (connect(&dir, "shell.sock"), connect(&dir, "audiod.sock"));
    let launcher = open_launcher(&fake, true);
    let stop = follow(&dir, &launcher);
    audiod.publish(&AudioStreams::default()).unwrap();
    show_and_put_away(&shell, &launcher);
    heard(&launcher, BOTH);
    tick(&launcher, 31);
    assert_eq!(fake.freeze(), "1");
    drop(audiod);
    eventually("the end of the sound server did not wake it", || {
        fake.freeze() == "0"
    });
    heard(&launcher, HEARD_WINDOWS);
    // the next one knows a stream of the app: it stays awake, and sleeps when that ended
    let audiod = connect(&dir, "audiod.sock");
    audiod.publish(&AudioStreams::of([CHAT])).unwrap();
    heard(&launcher, BOTH);
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    audiod.publish(&AudioStreams::default()).unwrap();
    eventually("the end of the stream never arrived", || {
        put_away(&launcher)
    });
    tick(&launcher, 31);
    assert_eq!(fake.freeze(), "1");
    stop();
}

#[test]
fn a_lost_broker_and_a_report_that_is_no_set_forget_everything() {
    let fake = FakeGroup::new("lost");
    let dir = fake.root().to_path_buf();
    let first = broker(&dir);
    let (shell, audiod) = (connect(&dir, "shell.sock"), connect(&dir, "audiod.sock"));
    let launcher = open_launcher(&fake, true);
    let stop = follow(&dir, &launcher);
    audiod.publish(&AudioStreams::default()).unwrap();
    show_and_put_away(&shell, &launcher);
    heard(&launcher, BOTH);
    tick(&launcher, 31);
    assert_eq!(fake.freeze(), "1");
    // the broker goes: the cell wakes, and a new broker knows nothing of before
    first.shutdown();
    eventually("the loss did not wake it", || fake.freeze() == "0");
    heard(&launcher, 0);
    let _second = broker(&dir);
    assert!(shell.wait_connected(Duration::from_secs(10)));
    assert!(audiod.wait_connected(Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(lock(&launcher.core).sleep.heard, 0, "nobody said anything");
    tick(&launcher, 4000);
    assert_eq!(fake.freeze(), "0");
    // both say it again
    eventually("not heard on the new broker", || {
        windows(&shell, &[]);
        audiod.publish(&AudioStreams::default()).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        lock(&launcher.core).sleep.heard == BOTH
    });
    // a list no shell makes (not sorted): nothing is known any more
    let wrong = ShellWindows {
        apps: vec!["b".into(), "a".into()],
        ..ShellWindows::default()
    };
    shell.publish(&wrong).unwrap();
    heard(&launcher, 0);
    stop();
}
