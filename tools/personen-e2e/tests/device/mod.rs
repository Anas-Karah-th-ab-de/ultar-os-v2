//! A device on this machine: the broker, the settings, credential, account and session services
//! and the launcher as processes of their own, with the shipped bus rules and the shipped
//! launcher configuration, moved below a scratch folder. As root the apps run in real cells;
//! without root the operator's `accept_missing` lets the same code run unconfined (as in the
//! launcher's own tests), then an app sees its data but no `/areas`.

use crate::lock::Lock;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Install, InstanceState, List, Role, Start, Stop};
use ultar_bus::messages::sysdialog::{AuthResult, Authenticate, AuthenticateReply};
use ultar_bus::{Call, Client, ClientOptions};

/// Patience for anything a service does.
pub const WAIT: Duration = Duration::from_secs(40);
/// The people of the device: (account, password). The first one is the administrator.
pub const PEOPLE: [(&str, &str); 2] = [("anas", "anas-sesame-1"), ("leila", "leila-sesame-2")];

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/launcher.toml");
const POLICY: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");
/// Who has a socket of their own here: the services, and whom the test speaks for.
const IDENTITIES: [&str; 11] = [
    "system.settingsd",
    "system.authd",
    "system.accountd",
    "system.sessiond",
    "system.launcher",
    "system.lock",
    "system.shell",
    "system.sysdialog",
    "system.admin",
    "system.camerad",
    "app.settings",
];
/// The services in the order they start.
const SERVICES: [&str; 6] = [
    "ultar-busd",
    "ultar-settingsd",
    "ultar-authd",
    "ultar-launcher",
    "ultar-accountd",
    "ultar-sessiond",
];
/// The apps of the device: the notes app is the system's, the other one is the Store's and
/// asks the person for the network.
const APPS: [(&str, bool, &str); 2] = [
    (
        "viewer",
        true,
        "[open]\nschemes = [\"trash\"]\n[permissions]\nfiles = [\"documents:rw\"]\n",
    ),
    ("store.net", false, "[permissions]\nnetwork = \"ask\"\n"),
];

pub fn root() -> bool {
    ultar_sys::euid() == 0
}

/// The programs of the services, built once (a test of another package cannot name them).
fn programs() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let packages = SERVICES.map(|s| if s == "ultar-authd" { "ultar-auth" } else { s });
        let status = Command::new(cargo)
            .args(["build", "-q", "--bins"])
            .args(packages.iter().flat_map(|p| ["-p", p]))
            .status()
            .unwrap();
        assert!(status.success(), "the services did not build");
        // target/debug/deps/<test> -> target/debug
        let exe = std::env::current_exe().unwrap();
        exe.parent().unwrap().parent().unwrap().to_path_buf()
    })
}

/// Polls `f` until it is true or [`WAIT`] passed.
pub fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !f() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub struct Device {
    pub dir: PathBuf,
    running: BTreeMap<&'static str, Child>,
    /// What the notes app said, a line for each time it looked.
    said: Arc<Mutex<Vec<String>>>,
    read: usize,
    pub lock: Lock,
    pub settings: Client,
    pub shell: Client,
    pub admin: Client,
}

/// A connection as `identity`: who can reach the socket is that identity, as on the device.
fn connect(dir: &Path, identity: &str) -> Client {
    let options = ClientOptions {
        connect_retry_for: WAIT,
        ..ClientOptions::named("personen-e2e")
    };
    Client::connect(&dir.join("run/bus").join(identity), options).unwrap()
}

/// The shipped launcher configuration, moved below `dir`.
fn launcher_config(dir: &Path) -> String {
    let bin = programs().display();
    let (accept, group) = if root() {
        ("\"groups\"", 836)
    } else {
        ("\"ids\", \"cell\", \"groups\", \"net\"", ultar_sys::gid())
    };
    let d = dir.display().to_string();
    let moved = SHIPPED
        .replace(
            "/run/ultar/bus/launcher.sock",
            &format!("{d}/run/bus/system.launcher"),
        )
        .replace("/run/ultar/", &format!("{d}/run/"))
        .replace("/data/ultar/", &format!("{d}/data/"))
        .replace("/etc/ultar/trusted-keys", &format!("{d}/keys"))
        .replace("/etc/ultar/bus-policy.toml", &format!("{d}/policy.toml"));
    let line = |line: &str| match line.split(" = ").next().unwrap_or_default() {
        "system_view" => {
            format!("system_view = [\"/usr\", \"/bin\", \"/lib\", \"/lib64\", \"{bin}\"]")
        }
        "shares" => "shares = []".to_owned(),
        "accept_missing" => format!("accept_missing = [{accept}]"),
        "areas_group" => format!("areas_group = {group}"),
        "stop_grace_ms" => "stop_grace_ms = 500".to_owned(),
        "group_root" => String::new(),
        _ => line.to_owned(),
    };
    moved.lines().map(line).collect::<Vec<_>>().join("\n")
}

fn private(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// The packages of [`APPS`], signed with keys this device trusts.
fn packages(dir: &Path) -> Vec<String> {
    let src = dir.join("src");
    std::fs::create_dir_all(dir.join("keys/system")).unwrap();
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("readme"), "notes").unwrap();
    let key = |file: &str| {
        let (private_key, public) = ultar_pkg::keygen();
        std::fs::write(dir.join("keys").join(file), public).unwrap();
        private_key
    };
    let (system, store) = (key("system/km.ed25519"), key("store.ed25519"));
    let program = programs().join("ultar-launcher-testapp");
    let package = |(id, own, extra): (&str, bool, &str)| {
        let text = format!(
            "id = \"{id}\"\nversion = \"1.0.0\"\nkind = \"native\"\nname = \"app.{id}.name\"\n\
             exec = \"{}\"\nargs = [\"notes\"]\n{extra}",
            program.display()
        );
        let manifest = dir.join(format!("{id}.toml"));
        std::fs::write(&manifest, text).unwrap();
        let out = dir.join(format!("{id}.uap"));
        let key = if own { &system } else { &store };
        ultar_pkg::pack_and_sign(&manifest, &src, &out, key).unwrap();
        out.display().to_string()
    };
    APPS.into_iter().map(package).collect()
}

/// Stands for the log service's output channel: keeps what the notes app says.
fn listen(socket: &Path, said: Arc<Mutex<Vec<String>>>) {
    let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let said = Arc::clone(&said);
            std::thread::spawn(move || {
                use std::io::Read;
                let mut len = [0u8; 2];
                while stream.read_exact(&mut len).is_ok() {
                    let mut body = vec![0u8; usize::from(u16::from_le_bytes(len))];
                    if stream.read_exact(&mut body).is_err() {
                        return;
                    }
                    let line = ultar_service::log::output::decode_body(&body).unwrap();
                    if line.text.starts_with("NOTES ") {
                        said.lock().unwrap().push(line.text);
                    }
                }
            });
        }
    });
}

/// The system dialog: the administrator before it says yes.
fn dialog(client: Client) {
    let endpoint = client.register("sysdialog").unwrap();
    std::thread::spawn(move || {
        let _stays_connected = client;
        while let Ok(request) = endpoint.recv_timeout(Duration::from_secs(600)) {
            let _ = request
                .respond::<Authenticate>(|_| Ok(AuthenticateReply::plain(AuthResult::Authorized)));
        }
    });
}

impl Device {
    /// A device as the installer left it: everybody of [`PEOPLE`] has a password, nobody signed
    /// in yet, two apps are installed.
    pub fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("personen-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["", "run", "home", "log", "data"] {
            private(&dir.join(sub));
        }
        for sub in ["bus", "session", "log", "launcher"] {
            private(&dir.join("run").join(sub));
        }
        for sub in [
            "auth", "settings", "accounts", "launcher", "appdata", "areas", "people",
        ] {
            private(&dir.join("data").join(sub));
        }
        // (apps get to their folders through these)
        for sub in ["", "run", "data"] {
            let open = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(dir.join(sub), open).unwrap();
        }
        std::fs::write(dir.join("policy.toml"), POLICY).unwrap();
        std::fs::write(dir.join("ids.toml"), "[users]\nroot = 0\nbusd = 801\n").unwrap();
        std::fs::write(dir.join("crypt"), "open\n").unwrap();
        let packages = packages(&dir);
        std::fs::write(dir.join("launcher.toml"), launcher_config(&dir)).unwrap();
        for (name, password) in PEOPLE {
            set_password(&dir, name, password);
        }
        let said = Arc::default();
        listen(&dir.join("run/log/launcher-out.sock"), Arc::clone(&said));
        let mut running = BTreeMap::new();
        running.insert(SERVICES[0], spawn(&dir, SERVICES[0]));
        dialog(connect(&dir, "system.sysdialog"));
        let device = Self {
            lock: Lock::new(connect(&dir, "system.lock")),
            settings: connect(&dir, "app.settings"),
            shell: connect(&dir, "system.shell"),
            admin: connect(&dir, "system.admin"),
            dir,
            running,
            said,
            read: 0,
        };
        device.up(packages)
    }

    fn up(mut self, packages: Vec<String>) -> Self {
        for service in &SERVICES[1..] {
            self.start(service);
        }
        self.launcher_up();
        for package in packages {
            self.admin.call(&Install { package }, WAIT).unwrap();
        }
        self.lock.know_people();
        self
    }

    pub fn start(&mut self, service: &'static str) {
        let child = spawn(&self.dir, service);
        assert!(
            self.running.insert(service, child).is_none(),
            "{service} runs"
        );
    }

    pub fn pid(&self, service: &str) -> u32 {
        self.running[service].id()
    }

    /// `kill -9`.
    pub fn kill(&mut self, service: &str) {
        let mut child = self.running.remove(service).unwrap();
        let _ = child.kill();
        child.wait().unwrap();
    }

    /// Waits until the launcher answers.
    pub fn launcher_up(&self) {
        until("the launcher answers", || {
            self.admin.call(&List {}, WAIT).is_ok()
        });
    }

    /// Whether an app runs, or has not ended yet.
    pub fn app_runs(&self) -> bool {
        let ended = [InstanceState::Stopped, InstanceState::Crashed];
        let apps = self.admin.call(&List {}, WAIT).unwrap().apps;
        let mut all = apps.iter().flat_map(|app| &app.instances);
        all.any(|i| !ended.contains(&i.state))
    }

    /// The person in front opens the notes app anew, which writes `note` when it is not empty
    /// and stays open; the notes it finds in its own data and – in a real cell – in the
    /// documents.
    pub fn notes(&mut self, note: &str) -> Vec<String> {
        if self.app_runs() {
            let (app, role) = ("viewer".to_owned(), Role::Ui);
            self.asks(&Stop { app, role });
            until("the notes app ended", || !self.app_runs());
        }
        self.open_notes(note).unwrap();
        let mut line = String::new();
        until("the notes app says what it sees", || {
            let said = self.said.lock().unwrap();
            line = said.get(self.read).cloned().unwrap_or_default();
            !line.is_empty()
        });
        self.read += 1;
        let part = |name: &str| {
            let rest = line.split_once(&format!("{name}=[")).unwrap().1;
            let names = rest.split_once(']').unwrap().0;
            let names = names.split(',').filter(|n| !n.is_empty());
            names.map(str::to_owned).collect::<Vec<_>>()
        };
        let own = part("data");
        if root() {
            assert_eq!(
                own,
                part("documents"),
                "its data and the documents: one person's"
            );
        }
        own
    }

    /// Starts the notes app and leaves it running.
    pub fn open_notes(&self, note: &str) -> Result<(), ultar_bus::BusError> {
        let start = Start {
            app: "viewer".into(),
            role: Role::Ui,
            activation_token: None,
            uri: (!note.is_empty()).then(|| format!("trash:///{note}")),
            new_window: false,
        };
        self.shell.call(&start, WAIT).map(|_| ())
    }

    /// The shell asks for what the person chose in the power menu.
    pub fn asks<C: Call>(&self, call: &C) -> C::Reply {
        self.shell.call(call, WAIT).unwrap()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        if std::thread::panicking() {
            for service in SERVICES {
                let log = self.dir.join("log").join(service);
                let text = std::fs::read_to_string(log).unwrap_or_default();
                let last: Vec<&str> = text.lines().rev().take(12).collect();
                eprintln!("--- {service}, newest first:\n{}", last.join("\n"));
            }
        }
        // the broker last: the services end with it anyway
        for service in SERVICES.iter().rev() {
            if let Some(mut child) = self.running.remove(service) {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `ultar-authd passwd`, as the installer and an administrator at the console use it.
fn set_password(dir: &Path, name: &str, password: &str) {
    use std::io::Write;
    let mut child = Command::new(programs().join("ultar-authd"))
        .arg("--dir")
        .arg(dir.join("data/auth"))
        .args(["passwd", name])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    write!(stdin, "{password}\n{password}\n").unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success(), "no password for {name}");
}

/// The arguments of `service` with the paths of the device.
fn args_of(dir: &Path, service: &str) -> Vec<String> {
    let at = |path: &str| dir.join(path).display().to_string();
    let bus = |name: &str| at(&format!("run/bus/{name}"));
    match service {
        "ultar-busd" => {
            let listen = IDENTITIES.iter().flat_map(|name| {
                let socket = format!("{}={name}", bus(name));
                [
                    "--listen",
                    &socket,
                    "--mode",
                    "0600",
                    "--max-connections",
                    "8",
                ]
                .map(str::to_owned)
            });
            let policy = ["--policy".to_owned(), at("policy.toml")];
            listen.chain(policy).collect()
        }
        "ultar-settingsd" => [
            ["--store", &at("data/settings")],
            ["--socket", &bus("system.settingsd")],
            ["--policy", &at("policy.toml")],
        ]
        .concat()
        .iter()
        .map(|&s| s.to_owned())
        .collect(),
        "ultar-authd" => vec![
            "--dir".into(),
            at("data/auth"),
            "--socket".into(),
            bus("system.authd"),
            "--policy".into(),
            at("policy.toml"),
        ],
        "ultar-launcher" => vec!["--config".into(), at("launcher.toml")],
        "ultar-accountd" => accountd_args(dir),
        _ => vec![
            "--bus".into(),
            bus("system.sessiond"),
            "--policy".into(),
            at("policy.toml"),
            "--state".into(),
            at("run/session"),
        ],
    }
}

/// Starts `service` with the paths of the device; it says what it says in `log/<service>`.
fn spawn(dir: &Path, service: &str) -> Child {
    let log = std::fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("log").join(service));
    let mut command = Command::new(programs().join(service));
    command
        .args(args_of(dir, service))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log.unwrap());
    if root() {
        command.arg("--allow-root");
    }
    command.spawn().unwrap()
}

/// As root the people get the ids 1000 and up; anybody else can give a home to nobody but
/// themselves, so their own id is the first.
fn accountd_args(dir: &Path) -> Vec<String> {
    let at = |path: &str| dir.join(path).display().to_string();
    let first = if root() { 1000 } else { ultar_sys::uid() };
    [
        ["--bus", &at("run/bus/system.accountd")],
        ["--dir", &at("data/accounts")],
        ["--homes", &at("home")],
        ["--ids", &at("ids.toml")],
        ["--policy", &at("policy.toml")],
        ["--uids", &format!("{first}-{}", first + 9)],
        // an address where nothing answers: the account link never leaves the machine
        ["--account-server", "127.0.0.1:9"],
        ["--crypt-state", &at("crypt")],
    ]
    .concat()
    .iter()
    .map(|&s| s.to_owned())
    .collect()
}
