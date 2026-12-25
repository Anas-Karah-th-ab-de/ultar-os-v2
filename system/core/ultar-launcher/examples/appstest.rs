//! Every system app of the image through the launcher onto the screen, on the Ultar kernel:
//! `ultar-init` (not PID 1) starts the log service, the bus, the seat helper, the compositor and
//! the launcher from the **shipped service files** (data, configuration and programs moved
//! below a work directory; `/run/ultar` as shipped, so that every app finds the compositor and
//! the apps' bus where the image has them). The compositor runs as after the first unlock (no
//! `--start-locked-in`: this run has no lock screen). The manifests are the image's
//! (`tools/vm/system-apps.sh`, written by the host); each is signed here with a fresh system
//! key and installed over the bus as the administrator, as the image's `app-<id>` steps do.
//!
//! Then, app by app, the host and this driver take turns (the host judges the screen through the
//! QEMU monitor, `tools/kern-test/apps-qemu.py`, and answers with a line `weiter` on the console):
//!
//! 1. host: `weiter` (it has the empty screen) – driver: `launcher.start` (role ui, as the shell
//!    does for a tile), `APPTEST: START <id> pid=<pid> uid=<uid>`;
//! 2. host: the window on the screen with content, N seconds later still there, `weiter` –
//!    driver: the instance still runs with the same process and no restart,
//!    `APPTEST: LAEUFT <id> pid=<pid> nach <s> s` (else `APPTEST: LAEUFT-NICHT <id> …` with the
//!    app's last output lines), then `launcher.stop` and `APPTEST: GESTOPPT <id>`.
//!
//! Before the apps run, the revoked keys (B-06) on this kernel, as production reads them
//! (`appstest/widerruf.rs`): a package of a key on the signed list the Store published is refused at
//! installation, an installed app of that key is refused at start; the apps of the system key
//! then run with that list in force. `APPTEST: WIDERRUF OK …` or `APPTEST: FEHLER widerruf …`.
//!
//! An instance that ends on its own while the host looks is reported at once
//! (`APPTEST: BEENDET <id> <exit>`). Last line `APPTEST: ALLES OK` (every app ran until it was
//! stopped) or `APPTEST: FEHLER <what>`.
//!
//! ```text
//! appstest --bin DIR --work DIR --apps DIR [--group-root DIR] [--answer-wait SECONDS]
//!          [--konsole] [--shell BUSYBOX] [--wieder] [--laden KEY] [--dienste] [--verbund]
//!          [--fremd] [--huelle]
//! ```
//!
//! `--konsole`: the host drives with commands (`appstest/konsole.rs`,
//! `tools/kern-test/apps-funktion.sh`); the settings and the task service run too, and a stand-in for the
//! shell that hands out the sign for the windows the driver opens for the person.
//! `--wieder`: a second start over the same work directory (the machine was restarted): nothing
//! is installed again.
//!
//! `--laden KEY` (with `--konsole`): the Store's part – KEY is the public key of the test's publisher
//! (`<publisher>.ed25519`, trusted like a store key), the authentication service and the system
//! dialogs run too, with one administrator (`appstest/asking.rs`). `--dienste`: those two and the services behind
//! the apps for drives, phone, sound and camera, with a stand-in modem ([`BEHIND`]). `--verbund`: the device mesh
//! and the service that shows the screen to a paired device too ([`MESH`]). `--fremd`: those two and the service for
//! apps from other systems, with the Linux area at `<work>/data/foreign/linux`. `--huelle`: the desktop shell itself
//! in place of its stand-in.
//!
//! `--apps DIR`: `apps.txt` (the ids in order) and `<id>.toml` for each. Runs as root on the
//! Ultar kernel (`tools/kern-test/apps-e2e.sh`); it writes below `/run/ultar`, so it refuses to
//! run where a bus already lives there.

#[path = "appstest/asking.rs"]
mod asking;
#[path = "appstest/konsole.rs"]
mod konsole;
#[path = "appstest/layout.rs"]
mod layout;
#[path = "appstest/verbund.rs"]
mod verbund;
#[path = "appstest/widerruf.rs"]
mod widerruf;

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{ServiceState, Status};
use ultar_bus::messages::launcher::{
    AppStatus, Exit, Install, InstanceState, InstanceStatus, List, Role, Start, Stop,
};
use ultar_bus::messages::log::Query;
use ultar_bus::{Client, ClientOptions};

/// The services of the run and the user each must run as (rootfs/etc/ultar/ids.toml).
const SERVICES: [(&str, &str, u32); 5] = [
    (
        "logd",
        include_str!("../../../../rootfs/etc/ultar/services/logd.toml"),
        802,
    ),
    (
        "bus",
        include_str!("../../../../rootfs/etc/ultar/services/bus.toml"),
        801,
    ),
    (
        "seat",
        include_str!("../../../../rootfs/etc/ultar/services/seat.toml"),
        848,
    ),
    (
        "compositor",
        include_str!("../../../../rootfs/etc/ultar/services/compositor.toml"),
        811,
    ),
    (
        "launcher",
        include_str!("../../../../rootfs/etc/ultar/services/launcher.toml"),
        805,
    ),
];
/// The services only the function test needs (`--konsole`); the task service starts when it is called.
const MORE_SERVICES: [(&str, &str); 2] = [
    (
        "settingsd",
        include_str!("../../../../rootfs/etc/ultar/services/settingsd.toml"),
    ),
    (
        "taskd",
        include_str!("../../../../rootfs/etc/ultar/services/taskd.toml"),
    ),
];
/// The shell of the function test (`--konsole`): the shipped service of the desktop shell with the
/// stand-in `huelldoppel` (platform/ultar-shell-host) as its program. It shows nothing and hands out the
/// sign of the person's own wish: the windows the driver opens come to the front, as in the
/// ordinary system.
const SHELL: (&str, &str) = (
    "desktop",
    include_str!("../../../../rootfs/etc/ultar/services/desktop.toml"),
);
/// The services the parts `--laden` and `--dienste` need besides: the launcher asks an administrator in the
/// system dialog before it installs or removes for the Store.
const ASKING: [(&str, &str); 3] = [
    // who is in front: the question is that person's, and so are the drives
    (
        "sessiond",
        include_str!("../../../../rootfs/etc/ultar/services/sessiond.toml"),
    ),
    (
        "authd",
        include_str!("../../../../rootfs/etc/ultar/services/authd.toml"),
    ),
    (
        "sysdialog",
        include_str!("../../../../rootfs/etc/ultar/services/sysdialog.toml"),
    ),
];
/// The services behind the apps that show nothing without them (`--dienste`): the drives, the phone
/// (its modem is `modemdoppel`, tools/phone-e2e), the sound server, the camera and the screen reader.
const BEHIND: [(&str, &str); 5] = [
    (
        "volumed",
        include_str!("../../../../rootfs/etc/ultar/services/volumed.toml"),
    ),
    (
        "call",
        include_str!("../../../../rootfs/etc/ultar/services/call.toml"),
    ),
    (
        "audiod",
        include_str!("../../../../rootfs/etc/ultar/services/audiod.toml"),
    ),
    (
        "camerad",
        include_str!("../../../../rootfs/etc/ultar/services/camerad.toml"),
    ),
    (
        "reader",
        include_str!("../../../../rootfs/etc/ultar/services/reader.toml"),
    ),
];
/// The device mesh and the service that shows this screen to a paired device (`--verbund`).
const MESH: [(&str, &str); 2] = [
    (
        "mesh",
        include_str!("../../../../rootfs/etc/ultar/services/mesh.toml"),
    ),
    (
        "screend",
        include_str!("../../../../rootfs/etc/ultar/services/screend.toml"),
    ),
];
/// The service for apps from other systems (`--fremd`).
const FOREIGN: (&str, &str) = (
    "foreign",
    include_str!("../../../../rootfs/etc/ultar/services/foreign.toml"),
);
/// Behind the desktop shell itself (`--huelle`): what is told to the person.
const NOTICES: (&str, &str) = (
    "notifyd",
    include_str!("../../../../rootfs/etc/ultar/services/notifyd.toml"),
);
/// Configuration files the services read, by their name below `/etc/ultar/`.
const ETC: [(&str, &str); 3] = [
    (
        "bus-policy.toml",
        include_str!("../../../../rootfs/etc/ultar/bus-policy.toml"),
    ),
    (
        "compositor-rights.toml",
        include_str!("../../../../rootfs/etc/ultar/compositor-rights.toml"),
    ),
    (
        "devd-seat.toml",
        include_str!("../../../../rootfs/etc/ultar/devd-seat.toml"),
    ),
];
const LAUNCHER: &str = include_str!("../../../../rootfs/etc/ultar/launcher.toml");
/// The machine of the function test: a desktop with a display.
const PROFILE: &str =
    "device_id = \"appstest\"\nform_factor = \"desktop\"\nedition = \"desktop\"\n\
    [capabilities]\nflags = [\"keyboard\", \"pointer\"]\ndisplay_count = 1\nmemory_mb = 3072\n\
    [capabilities.primary_display]\nwidth_px = 1280\nheight_px = 800\n";
/// The person's areas, where the image has them.
const AREAS: &str = "/data/ultar/areas";
/// The shipped run directory: kept, the apps' arguments and defaults name it.
const RUN: &str = "/run/ultar";
/// The image's system key is named after its publisher (tools/vm/make-vmware.sh).
const SYSTEM_KEY: &str = "km-code-craft.ed25519";
/// Where the Store finds the trusted keys (its default, in every cell's view of the image).
const TRUSTED: &str = "/etc/ultar/trusted-keys";
const WAIT: Duration = Duration::from_secs(240);
const CALL: Duration = Duration::from_secs(30);

struct Run {
    bin: PathBuf,
    work: PathBuf,
    apps: PathBuf,
    groups: Option<PathBuf>,
    /// The host drives with commands (`konsole.rs`).
    console: bool,
    /// The shell program for the host's `sh` lines (`--shell`; none: they are refused).
    shell: Option<PathBuf>,
    /// A second start over the same work directory: the apps are installed.
    again: bool,
    /// The Store's part: the public key of the test's publisher.
    publisher: Option<PathBuf>,
    /// The part of the apps with their services.
    behind: bool,
    /// The part with a second machine.
    mesh: bool,
    /// The part of the apps from other systems.
    foreign: bool,
    /// The part with the desktop shell itself.
    desktop: bool,
}

/// Signs every manifest with a fresh system key (its public half trusted as the image's) and
/// installs the packages over the bus; answers the key's private half.
fn install_all(run: &Run, admin: &Client, ids: &[String]) -> Result<String, String> {
    let (secret, public) = ultar_pkg::keygen();
    std::fs::write(run.at("etc/trusted-keys/system").join(SYSTEM_KEY), public)
        .map_err(|e| format!("key {e}"))?;
    let payload = run.at("payload");
    std::fs::create_dir_all(&payload).map_err(|e| format!("payload {e}"))?;
    std::fs::write(
        payload.join("README"),
        "system app (program outside the package)\n",
    )
    .map_err(|e| format!("payload {e}"))?;
    for id in ids {
        // the launcher (805) reads the package: below the work directory, not on the boot medium
        let manifest = run.at(&format!("{id}.toml"));
        std::fs::copy(run.apps.join(format!("{id}.toml")), &manifest)
            .map_err(|e| format!("{id}: manifest {e}"))?;
        let package = run.at(&format!("{id}.uap"));
        ultar_pkg::pack_and_sign(&manifest, &payload, &package, &secret)
            .map_err(|e| format!("{id}: sign {e}"))?;
        let reply = admin
            .call(
                &Install {
                    package: package.display().to_string(),
                },
                CALL,
            )
            .map_err(|e| format!("install {id}: {e}"))?;
        println!(
            "appstest: installed {} uid={} profile={}",
            reply.app, reply.uid, reply.profile
        );
    }
    Ok(secret)
}

/// Waits until every service of the run is up, each as its user, and the launcher answers.
fn wait_running(admin: &Client) -> Result<(), String> {
    let deadline = Instant::now() + WAIT;
    loop {
        let missing: Vec<&str> = match admin.call(&Status {}, CALL) {
            Ok(status) => SERVICES
                .iter()
                .filter(|(name, _, uid)| {
                    !status.services.iter().any(|s| {
                        s.name == *name && s.state == ServiceState::Running && s.uid == *uid
                    })
                })
                .map(|(name, _, _)| *name)
                .collect(),
            Err(_) => vec!["init"],
        };
        if missing.is_empty() && admin.call(&List {}, CALL).is_ok() {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!("not running as their users: {missing:?}"));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn app(admin: &Client, id: &str) -> Result<AppStatus, String> {
    let list = admin
        .call(&List {}, CALL)
        .map_err(|e| format!("list {e}"))?;
    list.apps
        .into_iter()
        .find(|a| a.app == id)
        .ok_or_else(|| format!("{id} not installed"))
}

fn ui(status: &AppStatus) -> Option<&InstanceStatus> {
    status.instances.iter().find(|i| i.role == Role::Ui)
}

fn exit_word(exit: Option<Exit>) -> String {
    match exit {
        Some(Exit::Code(c)) => format!("code={c}"),
        Some(Exit::Signal(s)) => format!("signal={s}"),
        Some(Exit::Setup(c)) => format!("setup={c}"),
        None => "exit=none".into(),
    }
}

/// What the app wrote (the launcher hands its output to the log service).
fn output(admin: &Client, id: &str) -> Result<Vec<String>, String> {
    let query = Query {
        service: Some(format!("app-{}", id.replace('.', "_"))),
        ..Query::default()
    };
    let reply = admin.call(&query, CALL).map_err(|e| e.to_string())?;
    Ok(reply.records.into_iter().filter_map(|r| r.text).collect())
}

/// The last lines the app wrote.
fn last_output(admin: &Client, id: &str) {
    match output(admin, id) {
        Ok(lines) => {
            for line in lines.iter().rev().take(12).rev() {
                println!("appstest: {id} output: {line}");
            }
        }
        Err(e) => println!("appstest: {id} output not readable: {e}"),
    }
}

/// A line of the app that says a part of it could not start although its window is there: the
/// browser without Tor shows only its offline page (OFFEN-PLAN 7.20, CI 10.12.2026: Tor stopped
/// the whole app; now it reports `tor config: …`).
fn broken_part(admin: &Client, id: &str) -> Option<String> {
    let lines = output(admin, id).ok()?;
    lines.into_iter().find(|l| l.contains("tor config:"))
}

/// The host's answers: lines of the console. `None` when the console gives none (the driver
/// then goes on after `answer_wait`).
fn answers() -> Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("answers".into())
        .spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if line.contains("weiter") && tx.send(line).is_err() {
                    break;
                }
            }
        });
    rx
}

/// Waits for the host's `weiter`; while it waits, watches `watch` (app id, process) and says
/// at once when that instance ends on its own.
fn wait_host(
    host: &Receiver<String>,
    admin: &Client,
    watch: Option<(&str, u32)>,
    answer_wait: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + answer_wait;
    let mut told = false;
    loop {
        match host.recv_timeout(Duration::from_secs(1)) {
            Ok(_) => return Ok(()),
            Err(RecvTimeoutError::Disconnected) | Err(RecvTimeoutError::Timeout)
                if Instant::now() > deadline =>
            {
                return Err("no answer of the host".into());
            }
            Err(RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_secs(1)),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let (Some((id, pid)), false) = (watch, told) {
            let status = app(admin, id)?;
            if let Some(i) = ui(&status).filter(|i| !i.state.is_active() || i.pid != pid) {
                println!(
                    "APPTEST: BEENDET {id} state={} {}",
                    i.state.word(),
                    exit_word(i.last_exit)
                );
                last_output(admin, id);
                told = true;
            }
        }
    }
}

/// Whether the instance started as `pid` still runs, with no restart; says so on the console.
fn still_running(admin: &Client, id: &str, pid: u32, started: Instant) -> Result<bool, String> {
    let status = app(admin, id)?;
    match ui(&status) {
        Some(i) if i.state == InstanceState::Running && i.pid == pid && i.restarts == 0 => {
            if let Some(line) = broken_part(admin, id) {
                println!("APPTEST: LAEUFT-NICHT {id} teil-fehlt: {line}");
                return Ok(false);
            }
            let secs = started.elapsed().as_secs();
            println!("APPTEST: LAEUFT {id} pid={pid} nach {secs} s");
            Ok(true)
        }
        other => {
            let word = other.map_or("none".into(), |i| {
                format!(
                    "state={} pid={} restarts={} {}",
                    i.state.word(),
                    i.pid,
                    i.restarts,
                    exit_word(i.last_exit)
                )
            });
            println!("APPTEST: LAEUFT-NICHT {id} {word}");
            last_output(admin, id);
            Ok(false)
        }
    }
}

/// Stops the app (when it runs) and waits until its instance has ended.
fn stop(admin: &Client, id: &str, running: bool) -> Result<(), String> {
    if running {
        let stop = Stop {
            app: id.into(),
            role: Role::Ui,
        };
        admin
            .call(&stop, CALL)
            .map_err(|e| format!("stop {id}: {e}"))?;
    }
    let deadline = Instant::now() + WAIT;
    while ui(&app(admin, id)?).is_some_and(|i| i.state.is_active()) {
        if Instant::now() > deadline {
            return Err(format!("{id} did not stop"));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    println!("APPTEST: GESTOPPT {id}");
    Ok(())
}

/// One app: start, the host's look, still running, stop. `Ok(false)`: it did not run until
/// it was stopped.
fn one(
    admin: &Client,
    host: &Receiver<String>,
    id: &str,
    answer_wait: Duration,
) -> Result<bool, String> {
    wait_host(host, admin, None, answer_wait)?;
    let started = Instant::now();
    let start = Start {
        app: id.into(),
        role: Role::Ui,
        activation_token: None,
        uri: None,
        new_window: false,
    };
    let reply = admin
        .call(&start, CALL)
        .map_err(|e| format!("start {id}: {e}"))?;
    let uid = app(admin, id)?.uid;
    println!("APPTEST: START {id} pid={} uid={uid}", reply.pid);
    wait_host(host, admin, Some((id, reply.pid)), answer_wait)?;
    let ran = still_running(admin, id, reply.pid, started)?;
    stop(admin, id, ran)?;
    Ok(ran)
}

fn stop_init(mut init: Child) -> Result<(), String> {
    init.kill().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + WAIT;
    loop {
        match init.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) if Instant::now() > deadline => return Err("init did not stop".into()),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn test(run: &Run, answer_wait: Duration) -> Result<(), String> {
    // the kernel writes its network state below /run/ultar; a running system has its bus there
    if Path::new(&format!("{RUN}/bus")).exists() {
        return Err(format!("{RUN}/bus exists: another system runs here"));
    }
    let ids = run.app_ids()?;
    let config = run.layout()?;
    run.prepare()?;
    let init = Command::new(run.bin.join("ultar-init"))
        .arg("--config")
        .arg(config)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| format!("init {e}"))?;
    // the commands and the answers share the one console: only one of them reads it
    let host = if run.console {
        std::sync::mpsc::channel().1
    } else {
        answers()
    };
    let options = ClientOptions {
        connect_retry_for: WAIT,
        ..ClientOptions::named("appstest")
    };
    let checked = Client::connect(Path::new(&format!("{RUN}/bus/system.sock")), options)
        .map_err(|e| format!("bus {e}"))
        .and_then(|admin| {
            wait_running(&admin)?;
            asking::sign_in(&admin)?;
            if run.console {
                if !run.again {
                    install_all(run, &admin, &ids)?;
                }
                return konsole::run(&admin, run.shell.as_deref());
            }
            let system = install_all(run, &admin, &ids)?;
            let revoked = widerruf::check(run, &admin, &ids[0], &system)
                .map_err(|e| format!("widerruf {e}"))?;
            println!("APPTEST: WIDERRUF OK {revoked}");
            println!("APPTEST: BEREIT {} apps", ids.len());
            let mut failed = Vec::new();
            for id in &ids {
                if !one(&admin, &host, id, answer_wait)? {
                    failed.push(id.as_str());
                }
            }
            println!("APPTEST: ENDE");
            if failed.is_empty() {
                Ok(())
            } else {
                Err(format!("not running until stopped: {failed:?}"))
            }
        });
    let stopped = stop_init(init);
    checked.and(stopped)
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        let index = words.iter().position(|word| word == name)?;
        words.get(index + 1).cloned()
    };
    let (Some(bin), Some(work), Some(apps)) = (value("--bin"), value("--work"), value("--apps"))
    else {
        println!(
            "APPTEST: FEHLER usage: appstest --bin DIR --work DIR --apps DIR [--group-root DIR] [--answer-wait S] [--konsole] [--shell BUSYBOX] [--wieder] [--laden KEY] [--dienste] [--verbund] [--fremd] [--huelle]"
        );
        return;
    };
    let answer_wait = value("--answer-wait")
        .and_then(|s| s.parse().ok())
        .map_or(Duration::from_secs(900), Duration::from_secs);
    let run = Run {
        bin: PathBuf::from(bin),
        work: PathBuf::from(work),
        apps: PathBuf::from(apps),
        groups: value("--group-root").map(PathBuf::from),
        console: words.iter().any(|w| w == "--konsole"),
        shell: value("--shell").map(PathBuf::from),
        again: words.iter().any(|w| w == "--wieder"),
        publisher: value("--laden").map(PathBuf::from),
        behind: words.iter().any(|w| w == "--dienste"),
        mesh: words.iter().any(|w| w == "--verbund"),
        desktop: words.iter().any(|w| w == "--huelle"),
        foreign: words.iter().any(|w| w == "--fremd"),
    };
    match test(&run, answer_wait) {
        Ok(()) => println!("APPTEST: ALLES OK"),
        Err(what) => println!("APPTEST: FEHLER {what}"),
    }
}
