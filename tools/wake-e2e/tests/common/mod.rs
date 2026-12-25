//! The real service manager on one shipped service file, the shipped bus rules, and the tests'
//! clients in the places of the other services.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_svckit::testkit::{is_root, wait_until};

/// Longest wait of a test step.
pub const WAIT: Duration = Duration::from_secs(30);
/// The quiet the services get here (the shortest the service manager accepts), in seconds.
pub const QUIET: u64 = 5;
/// The user the dialogs run as when the tests run as root (they refuse to run as root).
pub const USER: u32 = 899;
/// The two programs without the word `--allow-root`: the updater runs as root by itself.
const UPDATER: &str = "ultar-updated";
const DIALOGS: &str = "ultar-sysdialog";
/// The packages whose programs run here.
const PACKAGES: [&str; 8] = [
    "ultar-init",
    "ultar-update",
    "ultar-mediad",
    "ultar-screend",
    "ultar-btd",
    "ultar-volumed",
    "ultar-mesh",
    "ultar-desktop",
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The program `name`, built if needed (a test of another package has no `CARGO_BIN_EXE_` for
/// it).
pub fn program(name: &str) -> PathBuf {
    static BUILT: Once = Once::new();
    BUILT.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let mut build = Command::new(cargo);
        build.args(["build", "-q", "--bins"]);
        for package in PACKAGES {
            build.args(["-p", package]);
        }
        assert!(build.status().expect("cargo runs").success());
    });
    let exe = std::env::current_exe().unwrap();
    let debug = exe.parent().and_then(Path::parent).unwrap();
    debug.join(name)
}

/// The shipped service file `name` as it runs here: another program and folder, its own user
/// and kernel rights left out (the test may not give them), a short quiet, and `clock` as the
/// time of its timer (empty: the shipped one). What wakes it and how it is started again is
/// what is shipped.
fn shipped(name: &str, program: &Path, args: &[String], root: &Path, clock: &str) -> String {
    let file = repo().join(format!("rootfs/etc/ultar/services/{name}.toml"));
    let shipped: toml::Table = std::fs::read_to_string(file).unwrap().parse().unwrap();
    let mut out = toml::Table::new();
    for key in ["manual", "restart", "notify"] {
        if let Some(value) = shipped.get(key) {
            out.insert(key.into(), value.clone());
        }
    }
    let quiet = shipped["idle_stop"].as_integer().unwrap();
    assert!(quiet >= 5, "{name} may be quiet for {quiet} s");
    out.insert("idle_stop".into(), (QUIET as i64).into());
    let wake = |entry: &toml::Value| {
        let entry = entry.as_str().unwrap();
        toml::Value::from(match entry.split_once(':') {
            Some(("timer", _)) if !clock.is_empty() => format!("timer:{clock}"),
            Some(("path", path)) => format!("path:{}{path}", root.display()),
            _ => entry.to_owned(),
        })
    };
    let wakes = shipped["wake"].as_array().unwrap().iter().map(wake);
    out.insert("wake".into(), wakes.collect::<Vec<_>>().into());
    out.insert("exec".into(), program.display().to_string().into());
    if is_root() && program.ends_with(DIALOGS) {
        out.insert("user".into(), i64::from(USER).into());
    }
    let args = args.iter().cloned().map(toml::Value::from);
    out.insert("args".into(), args.collect::<Vec<_>>().into());
    toml::to_string(&out).unwrap()
}

/// The service manager with one service.
pub struct World {
    /// The folder of everything.
    pub dir: PathBuf,
    service: String,
    /// The time of the service's timer (`10s`; empty: as shipped).
    pub clock: &'static str,
    broker: Option<Broker>,
    init: Option<Child>,
    journal: Arc<Mutex<Vec<String>>>,
}

impl World {
    /// The bus with a socket for `identity` (the service's) and each of `others`.
    pub fn new(service: &str, identity: &str, others: &[&str]) -> World {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::SeqCst);
        let name = format!("wake-{service}-{}-{number}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["services", "bus", "root", "run", "state"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o711)).unwrap();
        let rules = repo().join("rootfs/etc/ultar/bus-policy.toml");
        let mut broker = Broker::builder(Policy::load(&rules).unwrap());
        for name in ["system.init", identity].iter().chain(others) {
            let who = FixedIdentity::new(Identity::new(name).unwrap());
            // (the service may run as another user than the test)
            let path = dir.join("bus").join(name);
            broker = broker.listen_with_mode(&path, Arc::new(who), 0o666);
        }
        World {
            broker: Some(broker.start().unwrap()),
            dir,
            service: service.to_owned(),
            clock: "",
            init: None,
            journal: Arc::default(),
        }
    }

    /// `path` below the test's folder, as text.
    pub fn at(&self, path: &str) -> String {
        self.dir.join(path).display().to_string()
    }

    /// The bus socket of `identity`.
    pub fn socket(&self, identity: &str) -> String {
        self.at(&format!("bus/{identity}"))
    }

    /// A connection as `identity`.
    pub fn client(&self, identity: &str) -> Client {
        let options = ClientOptions::named(identity);
        Client::connect(&self.dir.join("bus").join(identity), options).unwrap()
    }

    /// Starts the service manager on the service's shipped file, with its program `exec` and
    /// `args`; it is on the bus when this returns, and so is a service that starts with the
    /// system. As root the services get `--allow-root`; the updater and the dialogs know no
    /// such word (the updater runs as root by itself, the dialogs as [`USER`]).
    pub fn start(&mut self, exec: &str, args: &[&str]) {
        let mut args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        if is_root() && ![UPDATER, DIALOGS].contains(&exec) {
            args.push("--allow-root".into());
        }
        let root = self.dir.join("root");
        let text = shipped(&self.service, &program(exec), &args, &root, self.clock);
        let file = self.at(&format!("services/{}.toml", self.service));
        std::fs::write(file, &text).unwrap();
        let names = self.names() + 1 + usize::from(!text.contains("manual = true"));
        let config = self.at("init.toml");
        let text = format!(
            "shutdown_grace_ms = 2000\nservice_dirs = [\"{}\"]\noutput_socket = \"{}\"\n\
             control_socket = \"{}\"\nbus_socket = \"{}\"\n",
            self.at("services"),
            self.at("no-log.sock"),
            self.at("ctl.sock"),
            self.socket("system.init"),
        );
        std::fs::write(&config, text).unwrap();
        let mut init = Command::new(program("ultar-init"))
            .args(["--config", &config])
            .env("ULTAR_EDITION", "desktop")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(init.stderr.take().unwrap()).lines();
        let journal = self.journal.clone();
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let text = line.split_once("] ").map_or(&*line, |(_, text)| text);
                journal.lock().unwrap().push(text.to_owned());
            }
        });
        self.init = Some(init);
        assert!(wait_until(WAIT, || self.names() >= names), "nobody came");
    }

    /// How many services are offered on the bus.
    fn names(&self) -> usize {
        self.broker.as_ref().map_or(0, |b| b.stats().services)
    }

    /// The journal so far.
    pub fn journal(&self) -> Vec<String> {
        self.journal.lock().unwrap().clone()
    }

    /// The journal lines about the service that begin with `word`.
    pub fn lines(&self, word: &str) -> Vec<String> {
        let begin = format!("{word} {} ", self.service);
        let mut lines = self.journal();
        lines.retain(|line| line.starts_with(&begin));
        lines
    }

    /// Waits until the service was started `times` times in all; its process.
    pub fn started(&self, times: usize) -> u32 {
        let there = wait_until(WAIT, || self.lines("start").len() >= times);
        let starts = self.lines("start");
        assert!(
            there && starts.len() == times,
            "{times}: {:#?}",
            self.journal()
        );
        let pid = starts[times - 1].split("pid=").nth(1).unwrap();
        pid.split(' ').next().unwrap().parse().unwrap()
    }

    /// Waits until the service rests after its start number `times`: it ended by itself, with
    /// success, and nobody starts it again.
    pub fn rests(&self, times: usize) {
        let there = wait_until(WAIT, || self.lines("exit").len() >= times);
        let ends = self.lines("exit");
        assert!(
            there && ends.len() == times,
            "{times}: {:#?}",
            self.journal()
        );
        let last = &ends[times - 1];
        assert!(last.ends_with(" at rest"), "{last}");
        assert_eq!(self.lines("start").len(), times, "{:#?}", self.journal());
    }

    /// The service still runs (start number `times`) a good while after its quiet is over.
    pub fn stays(&self, times: usize) {
        std::thread::sleep(Duration::from_secs(QUIET + 2));
        let (starts, ends) = (self.lines("start").len(), self.lines("exit").len());
        let journal = self.journal();
        assert_eq!((starts, ends), (times, times - 1), "{journal:#?}");
    }

    /// The last line that says what woke it holds `who`.
    pub fn woken_by(&self, who: &str) {
        let wakes = self.lines("wake");
        let last = wakes.last().map_or("", String::as_str);
        assert!(last.contains(who), "{who}: {last}");
    }

    /// Notes the memory the process `pid` of the service holds ([`crate`] documentation).
    pub fn memory(&self, pid: u32) {
        let Ok(file) = std::env::var("WAKE_E2E_MEMORY") else {
            return;
        };
        std::thread::sleep(Duration::from_secs(1));
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
        let field = |name: &str| {
            let line = status.lines().find(|l| l.starts_with(name)).unwrap();
            line.split_whitespace().nth(1).unwrap().to_owned()
        };
        let rollup = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"));
        let rollup = rollup.unwrap_or_default();
        let own = rollup.lines().filter(|l| l.starts_with("Private_"));
        let own = own.filter_map(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok());
        let mut out = std::fs::File::options()
            .create(true)
            .append(true)
            .open(file)
            .unwrap();
        writeln!(
            out,
            "{}: {} kB resident, {} kB of its own; at rest no process",
            self.service,
            field("VmRSS:"),
            own.sum::<u64>()
        )
        .unwrap();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Some(mut init) = self.init.take() {
            let id = init.id().to_string();
            let _ = Command::new("kill").args(["-TERM", &id]).status();
            let end = Instant::now() + Duration::from_secs(10);
            while Instant::now() < end && matches!(init.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = init.kill();
            let _ = init.wait();
        }
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
