//! Devices as runtimes with real sockets and the real encrypted channel.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{DeviceKind, HandoffProgress, OfferState};
use ultar_mesh::device::default_capabilities;
use ultar_mesh::job_cell::{JobCell, NoCell, Ran};
use ultar_mesh::net::{Net, NetEvent};
use ultar_mesh::node::{Config, Effect, Node};
use ultar_mesh::runtime::Runtime;
use ultar_mesh::secure::Keys;
use ultar_mesh::trust::Trust;

pub struct Dev {
    pub rt: Runtime,
    pub rx: mpsc::Receiver<NetEvent>,
    pub net: Net,
    pub host: Vec<Effect>,
    pub keys: Keys,
    pub tx: mpsc::Sender<NetEvent>,
    pub cell: Arc<TestCell>,
}

/// Stands in for the launcher's cells in the tests of the mesh: runs the program of the
/// jobs folder itself – no cell at all; the cell is tested with the launcher
/// (`ultar-launcher/tests/jobs.rs`) –, counts, and can be a launcher without cells.
pub struct TestCell {
    jobs: PathBuf,
    /// Jobs that ran.
    pub ran: AtomicUsize,
    /// No cell can be built: every job is answered with [`NoCell`].
    pub broken: AtomicBool,
    /// Jobs answered with [`NoCell`].
    pub unrun: AtomicUsize,
    /// The jobs `wait` that run and the jobs that were stopped (tokens).
    state: Mutex<(Vec<u64>, Vec<u64>)>,
    woke: Condvar,
}

impl TestCell {
    pub fn new(jobs: PathBuf) -> Self {
        Self {
            jobs,
            ran: AtomicUsize::new(0),
            broken: AtomicBool::new(false),
            unrun: AtomicUsize::new(0),
            state: Mutex::default(),
            woke: Condvar::new(),
        }
    }

    /// The tokens of the jobs `wait` that were started.
    pub fn waiting(&self) -> Vec<u64> {
        self.state.lock().unwrap().0.clone()
    }

    /// The tokens whose cells were asked to end.
    pub fn stopped(&self) -> Vec<u64> {
        self.state.lock().unwrap().1.clone()
    }
}

impl JobCell for TestCell {
    fn run(&self, token: u64, program: &str, args: &[String]) -> Result<Ran, NoCell> {
        if self.broken.load(Ordering::SeqCst) {
            self.unrun.fetch_add(1, Ordering::SeqCst);
            return Err(NoCell);
        }
        if program == "wait" {
            // runs until its cell is ended
            let mut state = self.state.lock().unwrap();
            state.0.push(token);
            while !state.1.contains(&token) {
                state = self.woke.wait(state).unwrap();
            }
            return Ok((None, String::new()));
        }
        self.ran.fetch_add(1, Ordering::SeqCst);
        let out = std::process::Command::new(self.jobs.join(program))
            .args(args)
            .output()
            .map_err(|_| NoCell)?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        Ok((out.status.code(), text))
    }

    fn stop(&self, token: u64) {
        self.state.lock().unwrap().1.push(token);
        self.woke.notify_all();
    }
}

pub fn dev(dir: &Path, name: &str, kind: DeviceKind, keys: Option<Keys>) -> Dev {
    let keys = keys.unwrap_or_else(|| Keys::generate().unwrap());
    let config = Config {
        name: name.to_owned(),
        kind,
        capabilities: default_capabilities(kind),
        apps: vec!["editor".to_owned()],
        inbox: dir.join(format!("inbox-{name}")),
        share: vec![dir.to_owned()],
        remote_view: false,
    };
    let trust = Trust::open(&dir.join(format!("trust-{name}")));
    let node = Node::new(config, &keys.public, trust);
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    let bind: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let net = Net::start(keys.clone(), bind, None, tx.clone()).unwrap();
    let mut rt = Runtime::new(node, tx);
    rt.set_jobs(Some(jobs_dir(dir)));
    let cell = Arc::new(TestCell::new(jobs_dir(dir)));
    rt.set_job_cell(Some(cell.clone()));
    Dev {
        cell,
        rt,
        rx,
        net,
        host: Vec::new(),
        keys,
        tx: tx2,
    }
}

/// The programs this device lends its power to (`wait`: only its name is looked at).
pub fn jobs_dir(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let jobs = dir.join("jobs");
    std::fs::create_dir_all(&jobs).unwrap();
    let waits = jobs.join("wait");
    if !waits.exists() {
        std::fs::write(&waits, "#!/bin/sh\nsleep 600\n").unwrap();
        std::fs::set_permissions(&waits, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let script = jobs.join("square");
    if !script.exists() {
        std::fs::write(&script, "#!/bin/sh\necho $(($1 * $1))\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    jobs
}

pub fn addr(d: &Dev) -> SocketAddr {
    format!("127.0.0.1:{}", d.net.port()).parse().unwrap()
}

/// Lets the devices work until `done` holds (at most 20 s).
pub fn until(devs: &mut [&mut Dev], what: &str, done: impl Fn(&[&mut Dev]) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        for d in devs.iter_mut() {
            let now = Instant::now();
            while let Ok(event) = d.rx.try_recv() {
                let left = d.rt.handle(event, now);
                d.host.extend(left);
            }
            let left = d.rt.tick(now);
            d.host.extend(left);
        }
        if done(devs) {
            return;
        }
        assert!(Instant::now() < end, "timeout: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn paired(d: &Dev, other: &Dev) -> bool {
    let id = other.rt.node.id().to_owned();
    d.rt.node
        .state()
        .peers
        .iter()
        .any(|p| p.id == id && p.paired && p.reachable)
}

pub fn linked(d: &Dev, other: &Dev) -> bool {
    let id = other.rt.node.id().to_owned();
    d.rt.node
        .state()
        .peers
        .iter()
        .any(|p| p.id == id && p.reachable && !p.name.is_empty())
}

pub fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mesh-net-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub fn has(d: &Dev, state: OfferState) -> bool {
    d.host
        .iter()
        .any(|e| matches!(e, Effect::Progress(HandoffProgress { state: s, .. }) if *s == state))
}

pub fn pair(phone: &mut Dev, pc: &mut Dev) {
    phone.net.connect(addr(pc));
    until(&mut [phone, pc], "link", |d| {
        linked(d[0], d[1]) && linked(d[1], d[0])
    });
    let code = pc.rt.node.pair_begin(Instant::now()).code;
    let pc_id = pc.rt.node.id().to_owned();
    let (ok, effects) = phone.rt.node.pair_join(&pc_id, &code);
    assert!(ok);
    phone.rt.apply(effects);
    until(&mut [phone, pc], "pairing", |d| {
        paired(d[0], d[1]) && paired(d[1], d[0])
    });
}
