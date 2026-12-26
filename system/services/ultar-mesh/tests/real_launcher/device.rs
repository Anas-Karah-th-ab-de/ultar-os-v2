//! One device of these tests: a broker with the **shipped** bus policy and one socket per identity
//! (as `ultar-busd` has them), and the programs `ultar-launcher` and `ultar-mesh` as processes.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::launcher::{AppStatus, Install, InstanceState, List, Role, Start};
use ultar_bus::messages::mesh::{
    HandoffAnswer, HandoffIncoming, MeshState, PairBegin, PairJoin, Peer, SetEnabled,
};
use ultar_bus::{Broker, BusError, Call, Client, ClientOptions, ErrorCode};
use ultar_bus::{FixedIdentity, Identity, Policy, TypedSubscription};
use ultar_svckit::testkit::{is_root, wait_until, Daemon, WAIT};

/// The bus policy of the image.
const SHIPPED: &str = include_str!("../../../../../rootfs/etc/ultar/bus-policy.toml");

const IDENTITIES: [&str; 7] = [
    "system.launcher",
    "system.mesh",
    "system.shell",
    "system.admin",
    "app.files",
    "app.editor",
    "app.browser",
];

pub struct Device {
    pub dir: PathBuf,
    pub shell: Client,
    pub files: Client,
    pub editor: Client,
    pub browser: Client,
    admin: Client,
    launcher: Option<Daemon>,
    mesh: Option<Daemon>,
    /// Its name, its port and that of the other device.
    listens: (String, u16, Option<u16>),
    broker: Option<Broker>,
}

/// The program `name`: next to this test's own programs, where the launcher is built first; on a
/// device, where nothing is built, in the folder `ULTAR_TEST_PROGRAMS` names – the programs of the
/// image (`tools/kern-test/geraet-verbund.sh`).
fn program(name: &str) -> PathBuf {
    if let Some(folder) = std::env::var_os("ULTAR_TEST_PROGRAMS") {
        return Path::new(&folder).join(name);
    }
    static BUILT: std::sync::Once = std::sync::Once::new();
    BUILT.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "-q", "-p", "ultar-launcher", "--bins"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "ultar-launcher builds");
    });
    Path::new(env!("CARGO_BIN_EXE_ultar-mesh")).with_file_name(name)
}

/// Calls as soon as the service is on the bus.
pub fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(10));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

/// What a test adds to a device.
#[derive(Default)]
pub struct Setup<'a> {
    pub peer: Option<u16>,
    /// The kernel's group tree for real cells (root); without it everything runs unconfined.
    pub groups: Option<&'a Path>,
}

fn launcher_config(dir: &Path, groups: Option<&Path>) -> String {
    let d = dir.display();
    let accept = match groups {
        Some(_) => "",
        None => "\"ids\", \"cell\", \"groups\", \"net\"",
    };
    let tree = groups.map_or(String::new(), |g| {
        format!("group_root = \"{}\"\n", g.display())
    });
    format!(
        "uid_first = 20000\nuid_last = 20063\nshares = []\nmax_running = 8\nstop_grace_ms = 500\n\
         system_view = [\"/usr\", \"/bin\", \"/lib\", \"/lib64\"]\naccept_missing = [{accept}]\n\
         [jobs]\nprograms = \"{d}/jobs\"\nuid_first = 50000\nseconds = 20\n\
         [paths]\nstate_dir = \"{d}/launcher\"\ndata_root = \"{d}/appdata\"\n\
         cell_root = \"{d}/cells\"\n{tree}system_keys = \"{d}/keys/system\"\n\
         store_keys = \"{d}/keys\"\nprograms_root = \"{d}/programs\"\nareas_root = \"{d}/areas\"\n\
         bus_socket = \"{d}/bus/system.launcher\"\npolicy = \"{d}/policy.toml\"\n\
         ident_secret = \"{d}/no-secret\"\n"
    )
}

fn folder(path: &Path, mode: u32) {
    std::fs::create_dir_all(path).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

impl Device {
    pub fn new(tag: &str, name: &str, port: u16, setup: &Setup) -> Self {
        let dir = std::env::temp_dir().join(format!("mesh-echt-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["bus", "keys/system", "areas/documents", "areas/downloads"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        folder(&dir, 0o755);
        folder(&dir.join("jobs"), 0o755);
        folder(&dir.join("cells"), 0o700);
        std::fs::write(dir.join("policy.toml"), SHIPPED).unwrap();
        let config = launcher_config(&dir, setup.groups);
        std::fs::write(dir.join("launcher.toml"), config).unwrap();
        let mut broker = Broker::builder(Policy::from_toml_str(SHIPPED).unwrap());
        for identity in IDENTITIES {
            let who = Arc::new(FixedIdentity::new(Identity::new(identity).unwrap()));
            broker = broker.listen(&dir.join("bus").join(identity), who);
        }
        let broker = broker.start().unwrap();
        let client = |identity: &str| {
            let options = ClientOptions::named(identity);
            Client::connect(&dir.join("bus").join(identity), options).unwrap()
        };
        let mut device = Self {
            shell: client("system.shell"),
            files: client("app.files"),
            editor: client("app.editor"),
            browser: client("app.browser"),
            admin: client("system.admin"),
            launcher: None,
            mesh: None,
            listens: (name.to_owned(), port, setup.peer),
            broker: Some(broker),
            dir,
        };
        device.start_mesh();
        device.start_launcher();
        device
    }

    /// Starts the mesh; one that runs is ended hard first.
    pub fn start_mesh(&mut self) {
        drop(self.mesh.take());
        let (name, port, peer) = &self.listens;
        self.mesh = Some(start_mesh(&self.dir, name, *port, *peer));
    }

    /// Ends the launcher hard.
    pub fn stop_launcher(&mut self) {
        drop(self.launcher.take());
    }

    /// Starts the launcher; one that runs is ended hard first, like a crash.
    pub fn start_launcher(&mut self) {
        self.stop_launcher();
        let mut command = Command::new(program("ultar-launcher"));
        command.arg("--config").arg(self.dir.join("launcher.toml"));
        if is_root() {
            command.arg("--allow-root");
        }
        self.launcher = Some(Daemon(command.stdin(Stdio::null()).spawn().unwrap()));
        // a call that still reached the one that crashed fails with it: ask again
        let mut last = None;
        let answers = || {
            last = call(&self.admin, &List {}).err();
            last.is_none()
        };
        assert!(
            wait_until(WAIT, answers),
            "the launcher does not answer: {last:?}"
        );
    }

    /// Installs `app`, which opens files in one window.
    pub fn install(&self, app: &str) {
        self.install_with(app, "schemes = [\"files\"]\n");
    }

    /// Installs `app`, a signed package whose window writes the address it opens to `opened` in
    /// its own folder: as root it runs in a real cell and reaches nothing else. `open`: what its
    /// manifest says about opening.
    pub fn install_with(&self, app: &str, open: &str) {
        let (private, public) = ultar_pkg::keygen();
        let key = self.dir.join(format!("keys/system/{app}.ed25519"));
        std::fs::write(key, public).unwrap();
        let run = format!(
            "printf %s \\\"${}\\\" > \\\"$HOME/opened\\\"; exec sleep 600",
            ultar_launcher::open::OPEN_ENV,
        );
        let text = format!(
            "id = \"{app}\"\nversion = \"1.0.0\"\nkind = \"native\"\nname = \"app.{app}.name\"\n\
             exec = \"/bin/sh\"\nargs = [\"-c\", \"{run}\"]\n[open]\n{open}"
        );
        let manifest = self.dir.join(format!("{app}.toml"));
        std::fs::write(&manifest, text).unwrap();
        let source = self.dir.join("payload");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("readme"), b"test app").unwrap();
        let package = self.dir.join(format!("{app}.uap"));
        ultar_pkg::pack_and_sign(&manifest, &source, &package, &private).unwrap();
        let package = package.display().to_string();
        call(&self.admin, &Install { package }).unwrap();
    }

    /// The person of this device starts `app`, which is to open `uri`.
    pub fn start(&self, app: &str, uri: Option<&str>) {
        let start = Start {
            app: app.to_owned(),
            role: Role::Ui,
            activation_token: None,
            uri: uri.map(str::to_owned),
            new_window: false,
        };
        let reply = call(&self.shell, &start).unwrap();
        assert_eq!(reply.opened, uri.is_some(), "{app}");
    }

    fn app(&self, app: &str) -> Option<AppStatus> {
        let list = call(&self.shell, &List {}).unwrap();
        list.apps.into_iter().find(|a| a.app == app)
    }

    /// The address `app` was opened with, once its window runs.
    pub fn opened(&self, app: &str) -> String {
        let path = self.dir.join("appdata").join(app).join("opened");
        let mut uri = String::new();
        assert!(
            wait_until(WAIT, || {
                uri = std::fs::read_to_string(&path).unwrap_or_default();
                !uri.is_empty()
            }),
            "{app} was not opened"
        );
        let runs = |i: &ultar_bus::messages::launcher::InstanceStatus| {
            i.state == InstanceState::Running && i.pid > 0
        };
        let mut status = None;
        assert!(
            wait_until(WAIT, || {
                status = self.app(app);
                status.iter().any(|s| s.instances.iter().any(runs))
            }),
            "{status:?}"
        );
        uri
    }

    pub fn write(&self, below_areas: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.join("areas").join(below_areas);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// What lies in the downloads, hidden part files too.
    pub fn downloads(&self) -> Vec<String> {
        let entries = std::fs::read_dir(self.dir.join("areas/downloads")).unwrap();
        let mut names: Vec<String> = entries
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    pub fn switch_on(&self) {
        let on = SetEnabled { enabled: true };
        assert!(call(&self.shell, &on).unwrap().ok);
    }

    /// The first peer for which `wanted` holds.
    pub fn peer(&self, wanted: impl Fn(&Peer) -> bool) -> Peer {
        let states = self.shell.subscribe::<MeshState>().unwrap();
        let mut found = None;
        assert!(
            wait_until(WAIT, || {
                while let Ok(Some(state)) = states.try_recv() {
                    found = state.peers.into_iter().find(|p| wanted(p));
                }
                found.is_some()
            }),
            "no such peer"
        );
        found.unwrap()
    }

    /// The person of this device says yes to the next offer; what was asked.
    pub fn accept(&self, incoming: &TypedSubscription<HandoffIncoming>) -> HandoffIncoming {
        let asked = incoming.recv_timeout(WAIT).unwrap();
        let yes = HandoffAnswer {
            offer: asked.offer,
            accept: true,
        };
        assert!(call(&self.shell, &yes).unwrap().ok);
        asked
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // the launcher ends its cells itself
        if let Some(mut launcher) = self.launcher.take() {
            launcher.terminate();
        }
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn start_mesh(dir: &Path, name: &str, port: u16, peer: Option<u16>) -> Daemon {
    for sub in ["mesh/state", "mesh/inbox"] {
        folder(&dir.join(sub), 0o700);
    }
    let mut command = Command::new(program("ultar-mesh"));
    // as in rootfs/etc/ultar/services/mesh.toml; `--jobs` as docs/archiv/integration/ultar-mesh.md
    // says it is switched on
    command
        .arg("--bus")
        .arg(dir.join("bus/system.mesh"))
        .arg("--state")
        .arg(dir.join("mesh/state"))
        .arg("--inbox")
        .arg(dir.join("mesh/inbox"))
        .args(["--files", "launcher", "--jobs"])
        .arg(dir.join("jobs"))
        .args(["--name", name, "--kind", "desktop", "--announce", "off"])
        .args(["--port", &port.to_string()]);
    if let Some(peer) = peer {
        command.args(["--peer", &format!("127.0.0.1:{peer}")]);
    }
    if is_root() {
        command.arg("--allow-root");
    }
    Daemon(command.stdin(Stdio::null()).spawn().unwrap())
}

/// Switches both on and pairs them with the code `b` shows; the id under which `a` sees `b`.
pub fn pair(a: &Device, b: &Device, b_name: &str) -> String {
    b.switch_on();
    a.switch_on();
    let device = a.peer(|p| p.name == b_name && p.reachable).id;
    let code = call(&b.shell, &PairBegin).unwrap().code;
    let join = PairJoin {
        device: device.clone(),
        code,
    };
    assert!(call(&a.shell, &join).unwrap().ok);
    a.peer(|p| p.id == device && p.paired && p.reachable);
    b.peer(|p| p.paired && p.reachable);
    device
}
