//! End-to-end run of the desktop session with the shipped definitions: `ultar-init` (not
//! PID 1) starts the log service, the bus, the seat helper, the authentication, account and
//! session services, the compositor, the lock screen, the system dialogs and the desktop shell
//! from the **shipped service files** (paths moved below a work directory; `manual` and
//! `editions` dropped so that they start at once). The lock lifts only when the session service
//! lets the person in (`session.signed_in`) and the shell shows that person's desktop
//! (`shell.person`). Before that a test account gets its password through `ultar-authd passwd`
//! on standard input. The run checks that every service runs as its own user, then prints
//! `DESKTOP-TREIBER: BEREIT` and keeps the session up for `--hold` seconds:
//! the host (`tools/kern-test/desktop-qemu.py`) locks with Super+L, types the password through
//! the virtual keyboard and judges screenshots. The call service runs with a stand-in modem
//! (`modemdoppel`, tools/phone-e2e): console lines `modem <command>` go to it, so that the host can
//! let the phone ring while the session is locked. The launcher's part in signing in is a stand-in
//! too (no app runs here, so nobody's files are put in place). The console line `sperre toeten` ends the lock
//! screen's process with SIGKILL (OFFEN-PLAN 4.16): `SPERRE: beendet pid=<n>`, then `SPERRE: wieder da pid=<n>
//! nach <ms> ms` when ultar-init has started it again. Last line `DESKTOP-TREIBER: ENDE` or
//! `DESKTOP-TREIBER: FEHLER <what>`.
//!
//! ```text
//! desktoptest --bin DIR --work DIR [--group-root DIR] [--hold SECONDS] [--password-file FILE]
//! ```
//!
//! Runs as root on the Ultar kernel (`tools/kern-test/desktop-e2e.sh`) and on Linux.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{Exit, ServiceState, ServiceStatus, Status};
use ultar_bus::messages::launcher::{
    PersonEnd, PersonEnded, PersonFront, PersonOutcome, PersonReply,
};
use ultar_bus::{Client, ClientOptions, ErrorCode};
use ultar_hal_system::seat_nodes;

/// The services of the session and the user each must run as (rootfs/etc/ultar/ids.toml).
const SERVICES: [(&str, &str, u32); 11] = [
    (
        "logd",
        include_str!("../../../rootfs/etc/ultar/services/logd.toml"),
        802,
    ),
    (
        "bus",
        include_str!("../../../rootfs/etc/ultar/services/bus.toml"),
        801,
    ),
    (
        "seat",
        include_str!("../../../rootfs/etc/ultar/services/seat.toml"),
        848,
    ),
    (
        "authd",
        include_str!("../../../rootfs/etc/ultar/services/authd.toml"),
        813,
    ),
    (
        "accountd",
        include_str!("../../../rootfs/etc/ultar/services/accountd.toml"),
        818,
    ),
    (
        "sessiond",
        include_str!("../../../rootfs/etc/ultar/services/sessiond.toml"),
        820,
    ),
    (
        "compositor",
        include_str!("../../../rootfs/etc/ultar/services/compositor.toml"),
        811,
    ),
    (
        "lock",
        include_str!("../../../rootfs/etc/ultar/services/lock.toml"),
        814,
    ),
    (
        "sysdialog",
        include_str!("../../../rootfs/etc/ultar/services/sysdialog.toml"),
        815,
    ),
    (
        "desktop",
        include_str!("../../../rootfs/etc/ultar/services/desktop.toml"),
        816,
    ),
    (
        "call",
        include_str!("../../../rootfs/etc/ultar/services/call.toml"),
        829,
    ),
];
/// Configuration files the services read, by their name below `/etc/ultar/`.
const ETC: [(&str, &str); 4] = [
    (
        "bus-policy.toml",
        include_str!("../../../rootfs/etc/ultar/bus-policy.toml"),
    ),
    (
        "compositor-rights.toml",
        include_str!("../../../rootfs/etc/ultar/compositor-rights.toml"),
    ),
    (
        "devd-seat.toml",
        include_str!("../../../rootfs/etc/ultar/devd-seat.toml"),
    ),
    (
        "ids.toml",
        include_str!("../../../rootfs/etc/ultar/ids.toml"),
    ),
];
/// The test account.
const USER: &str = "tester";
/// Its password unless `--password-file` names another (digits: the same keys in every layout).
const PASSWORD: &str = "739104826153";
const WAIT: Duration = Duration::from_secs(240);
const CALL: Duration = Duration::from_secs(30);

struct Run {
    bin: PathBuf,
    work: PathBuf,
    groups: Option<PathBuf>,
}

impl Run {
    fn at(&self, path: &str) -> PathBuf {
        self.work.join(path)
    }

    /// A shipped file with its paths moved below the work directory.
    fn moved(&self, text: &str) -> String {
        let work = self.work.display().to_string();
        text.replace("/run/ultar/", &format!("{work}/run/"))
            .replace("/data/ultar/", &format!("{work}/data/"))
            .replace("/etc/ultar/", &format!("{work}/etc/"))
            .replace("\"/home\"", &format!("\"{work}/home\""))
            .replace("/usr/bin/", &format!("{}/", self.bin.display()))
    }

    /// The shipped definition, moved, started at once on any edition (`manual = true` dropped,
    /// a `[profiles]` table's `system = "manual"` made `start`).
    fn service(&self, text: &str) -> String {
        self.moved(text)
            .lines()
            .filter(|l| !l.starts_with("manual") && !l.starts_with("editions"))
            .map(|l| {
                if l.trim() == "system = \"manual\"" {
                    "system = \"start\""
                } else {
                    l
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Where the compositor writes how many key events it took.
    fn ack(&self) -> PathBuf {
        self.at("run/ui/input-ack")
    }

    fn layout(&self) -> std::io::Result<PathBuf> {
        let services = self.at("etc/services");
        std::fs::create_dir_all(&services)?;
        std::fs::create_dir_all(self.at("home"))?;
        for (name, text, _) in SERVICES {
            let mut service = self.service(text);
            if name == "compositor" {
                // The test's input acknowledgement: the compositor counts the key events it
                // took (tools/kern-test/desktop-qemu.py waits for each key instead of guessing).
                let ack = format!("\"--input-ack\", \"{}\",\n]", self.ack().display());
                service = service.replacen("\n]", &format!("\n{ack}"), 1);
            }
            std::fs::write(services.join(format!("{name}.toml")), service)?;
        }
        for (name, text) in ETC {
            std::fs::write(self.at(&format!("etc/{name}")), self.moved(text))?;
        }
        // The group tree of the machine (the kernel's or Linux's cgroup root), given by the host.
        let group_root = match &self.groups {
            Some(root) => format!("group_root = \"{}\"\n", root.display()),
            None => String::new(),
        };
        let config = self.at("etc/init.toml");
        std::fs::write(
            &config,
            format!(
                "shutdown_grace_ms = 5000\nservice_dirs = [\"{}\"]\noutput_socket = \"{}\"\nbus_socket = \"{}\"\n\
                 bus_policy = \"{}\"\ncontrol_socket = \"{}\"\n{group_root}",
                services.display(),
                self.at("run/log/init.sock").display(),
                self.at("run/bus/init.sock").display(),
                self.at("etc/bus-policy.toml").display(),
                self.at("ctl.sock").display(),
            ),
        )?;
        Ok(config)
    }

    /// The test account, its password typed twice on standard input (never an argument).
    fn account(&self, password: &str) -> Result<(), String> {
        let dir = self.at("data/auth");
        std::fs::create_dir_all(&dir).map_err(|e| format!("auth dir {e}"))?;
        let mut child = Command::new(self.bin.join("ultar-authd"))
            .args(["--dir"])
            .arg(&dir)
            .args(["passwd", USER, "--display", "Tester", "--lang", "en"])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("authd passwd {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            writeln!(stdin, "{password}\n{password}").map_err(|e| format!("stdin {e}"))?;
        }
        let status = child.wait().map_err(|e| format!("passwd {e}"))?;
        if !status.success() {
            return Err(format!("passwd ended {status}"));
        }
        // The service owns its directory (it runs as 813).
        own_tree(&dir, 813)
    }
}

fn own_tree(path: &Path, uid: u32) -> Result<(), String> {
    std::os::unix::fs::chown(path, Some(uid), Some(uid)).map_err(|e| format!("chown {e}"))?;
    if path.is_dir() {
        for entry in std::fs::read_dir(path).map_err(|e| format!("read_dir {e}"))? {
            own_tree(&entry.map_err(|e| e.to_string())?.path(), uid)?;
        }
    }
    Ok(())
}

/// Group of the seat's device nodes (`seat` in rootfs/etc/ultar/ids.toml).
const SEAT_GROUP: u32 = 812;

/// What the seat service (user 848, the kernel right `device_nodes` alone) made of the seat's
/// nodes: its verdict `kept`, the screen and at least one input node as root:seat `0660`, and
/// no input node open to anybody else.
fn seat_nodes(run: &Run) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let state = run.at("run/seat/modes");
    let deadline = Instant::now() + WAIT;
    let word = loop {
        match std::fs::read_to_string(&state) {
            Ok(word) => break word.trim().to_owned(),
            Err(e) if Instant::now() > deadline => return Err(format!("seat state {e}")),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    };
    if word != "kept" {
        return Err(format!("seat modes {word}"));
    }
    let owner = |path: &Path| {
        std::fs::metadata(path)
            .map(|m| (m.uid(), m.gid(), m.mode() & 0o7777))
            .map_err(|e| format!("{}: {e}", path.display()))
    };
    let seat = (0, SEAT_GROUP, 0o660);
    let root = Path::new("/");
    let screen = seat_nodes::node_path(root, "fb0");
    if owner(&screen)? != seat {
        return Err(format!("{} {:?}", screen.display(), owner(&screen)));
    }
    let input_dir = seat_nodes::node_path(root, "input");
    let input_err = |e: std::io::Error| format!("{} {e}", input_dir.display());
    let mut inputs = 0;
    for entry in std::fs::read_dir(&input_dir).map_err(input_err)? {
        let path = entry.map_err(input_err)?.path();
        match owner(&path)? {
            found if found == seat => inputs += 1,
            (0, 0, 0o600) => {}
            found => return Err(format!("{} {found:?}", path.display())),
        }
    }
    if inputs == 0 {
        return Err("no input node belongs to the seat".to_owned());
    }
    println!("desktoptest: seat modes=kept, fb0 and {inputs} input nodes root:{SEAT_GROUP} 0660");
    Ok(())
}

/// Whether a service runs, or ran until nobody needed it any more (the dialogs, `idle_stop`).
fn is_up(s: &ServiceStatus) -> bool {
    s.state == ServiceState::Running
        || (s.state == ServiceState::Resting && s.last_exit == Some(Exit::Code(0)))
}

/// Waits until every service of the session runs, each as its user.
fn wait_running(admin: &Client) -> Result<(), String> {
    let deadline = Instant::now() + WAIT;
    loop {
        // init registers its bus endpoint a moment after the bus is up
        let status = match admin.call(&Status {}, CALL) {
            Ok(status) => status,
            Err(e) if Instant::now() > deadline => return Err(format!("init.status {e}")),
            Err(_) => {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };
        let missing: Vec<String> = SERVICES
            .iter()
            .filter(|(name, _, uid)| {
                !status
                    .services
                    .iter()
                    .any(|s| s.name == *name && is_up(s) && (*uid == 0 || s.uid == *uid))
            })
            .map(|(name, _, _)| (*name).to_owned())
            .collect();
        if missing.is_empty() {
            for s in &status.services {
                println!(
                    "desktoptest: {} pid={} uid={} {}",
                    s.name,
                    s.pid,
                    s.uid,
                    s.state.word()
                );
            }
            return Ok(());
        }
        if Instant::now() > deadline {
            let seen: Vec<String> = status
                .services
                .iter()
                .map(|s| format!("{}={:?}/{}", s.name, s.state, s.uid))
                .collect();
            return Err(format!(
                "not running as their users: {missing:?} ({seen:?})"
            ));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Prints `EINGABE: <n>` each time the compositor's count of key events changes (the host
/// waits for it after every key it sends; a count only – never which key) and, behind it, how many
/// presses were followed by a picture, their sum and the longest in µs (`BILD: <n> <sum> <max>`).
fn relay_acks(path: PathBuf) {
    let _ = std::thread::Builder::new()
        .name("acks".into())
        .spawn(move || {
            let mut last = String::new();
            loop {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    let now = text.trim().to_owned();
                    if now != last && !now.is_empty() {
                        let (events, latency) = now.split_once(' ').unwrap_or((&now, ""));
                        println!("EINGABE: {events}");
                        if !latency.is_empty() {
                            println!("BILD: {latency}");
                        }
                        last = now;
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
}

/// The stand-in modem on the bus; the console's lines `modem <command>` are its commands.
fn modem(run: &Run) -> Result<Child, String> {
    let mut child = Command::new(run.bin.join("modemdoppel"))
        .arg("--bus")
        .arg(run.at("run/bus/ril.sock"))
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("modemdoppel {e}"))?;
    let mut commands = child.stdin.take().ok_or("modemdoppel without stdin")?;
    let bus = run.at("run/bus/system.sock");
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if line.contains("sperre toeten") {
                if let Err(what) = kill_lock(&bus) {
                    println!("SPERRE: FEHLER {what}");
                }
                continue;
            }
            let told = line.split_once("modem ").map(|(_, c)| c.trim().to_owned());
            if told.is_some_and(|c| writeln!(commands, "{c}").is_err()) {
                return;
            }
        }
    });
    Ok(child)
}

/// The launcher's part when somebody signs in or leaves: the session service asks it to put the
/// person's files in place first. There are no apps and no files of theirs here.
fn launcher(run: &Run) -> Result<(), String> {
    let options = ClientOptions {
        connect_retry_for: WAIT,
        ..ClientOptions::named("desktoptest-launcher")
    };
    let bus = Client::connect(&run.at("run/bus/launcher.sock"), options)
        .map_err(|e| format!("launcher socket {e}"))?;
    let service = bus
        .register("launcher")
        .map_err(|e| format!("launcher {e}"))?;
    std::thread::spawn(move || {
        let _connected = bus;
        while let Ok(request) = service.recv() {
            let _ = match request.method() {
                "person_front" => request.respond::<PersonFront>(|_| {
                    let outcome = PersonOutcome::Done;
                    Ok(PersonReply { outcome })
                }),
                "person_end" => request.respond::<PersonEnd>(|_| Ok(PersonEnded::default())),
                _ => request.fail(ErrorCode::UnknownMethod),
            };
        }
    });
    Ok(())
}

/// How often the host ended the lock screen: so many restarts of it are not a fault.
static KILLED: AtomicU32 = AtomicU32::new(0);

/// Ends the lock screen's process as a crash does and waits until another one runs.
fn kill_lock(bus: &Path) -> Result<(), String> {
    let admin = Client::connect(bus, ClientOptions::named("desktoptest-lock"))
        .map_err(|e| format!("bus {e}"))?;
    let running = || -> Result<Option<u32>, String> {
        let status = admin
            .call(&Status {}, CALL)
            .map_err(|e| format!("status {e}"))?;
        let lock = status.services.iter().find(|s| s.name == "lock");
        Ok(lock
            .filter(|s| s.state == ServiceState::Running)
            .map(|s| s.pid))
    };
    let old = running()?.ok_or("the lock screen does not run")?;
    let pid = i32::try_from(old)
        .ok()
        .and_then(rustix::process::Pid::from_raw);
    KILLED.fetch_add(1, Ordering::SeqCst);
    let at = Instant::now();
    rustix::process::kill_process(pid.ok_or("pid 0")?, rustix::process::Signal::KILL)
        .map_err(|e| format!("kill {e}"))?;
    println!("SPERRE: beendet pid={old}");
    while at.elapsed() < WAIT {
        if let Some(new) = running()?.filter(|new| *new != old) {
            let ms = at.elapsed().as_millis();
            println!("SPERRE: wieder da pid={new} nach {ms} ms");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("not started again".into())
}

/// Ends the session: init and, with it, its services (the host has its verdict by now).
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

fn test(run: &Run, hold: Duration, password: &str) -> Result<(), String> {
    let config = run.layout().map_err(|e| format!("layout {e}"))?;
    run.account(password)?;
    let init = Command::new(run.bin.join("ultar-init"))
        .arg("--config")
        .arg(config)
        // the console's lines are the driver's
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| format!("init {e}"))?;
    let options = ClientOptions {
        connect_retry_for: WAIT,
        ..ClientOptions::named("desktoptest")
    };
    let checked = Client::connect(&run.at("run/bus/system.sock"), options)
        .map_err(|e| format!("bus {e}"))
        .and_then(|admin| {
            wait_running(&admin)?;
            seat_nodes(run)?;
            launcher(run)?;
            let mut modem = modem(run)?;
            println!("DESKTOP-TREIBER: BEREIT");
            relay_acks(run.ack());
            let end = Instant::now() + hold;
            while Instant::now() < end {
                std::thread::sleep(Duration::from_secs(5));
                // Still up: the lock screen and the shell must survive the user's steps.
                let status = admin
                    .call(&Status {}, CALL)
                    .map_err(|e| format!("status {e}"))?;
                let restarted: Vec<&str> = status
                    .services
                    .iter()
                    .filter(|s| {
                        let ended = KILLED.load(Ordering::SeqCst);
                        s.restarts > if s.name == "lock" { ended } else { 0 }
                    })
                    .map(|s| s.name.as_str())
                    .collect();
                if !restarted.is_empty() {
                    return Err(format!("restarted: {restarted:?}"));
                }
                println!("desktoptest: alive");
            }
            let _ = modem.kill();
            let _ = modem.wait();
            Ok(())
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
    let (Some(bin), Some(work)) = (value("--bin"), value("--work")) else {
        println!(
            "DESKTOP-TREIBER: FEHLER usage: desktoptest --bin DIR --work DIR [--group-root DIR] [--hold S]"
        );
        return;
    };
    let hold = value("--hold")
        .and_then(|s| s.parse().ok())
        .map_or(Duration::from_secs(600), Duration::from_secs);
    let password = value("--password-file")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map_or(PASSWORD.to_owned(), |s| s.trim().to_owned());
    let groups = value("--group-root").map(PathBuf::from);
    let run = Run {
        bin: PathBuf::from(bin),
        work: PathBuf::from(work),
        groups,
    };
    match test(&run, hold, &password) {
        Ok(()) => println!("DESKTOP-TREIBER: ENDE"),
        Err(what) => println!("DESKTOP-TREIBER: FEHLER {what}"),
    }
}
