//! One of two devices on a real network, for `tools/kern-test/verbund-zwei.sh` (OFFEN-PLAN 6.2): the
//! program `ultar-mesh` as its own user (833) on the Ultar kernel, with the image's firewall and bus
//! policy, found by its broadcasts – no address is given to either side.
//!
//! ```text
//! meshpaar zeigt          shows a pairing code (and what the QR code of it says), takes two files;
//!                         between them its mesh service is killed and started again (the pairing
//!                         holds, the channel comes back)
//! meshpaar nimmt <code>   finds the other device, pairs with the code, sends the two files
//! ```
//!
//! The launcher is a stand-in (`tests/real_launcher` has the real one). Then each says
//! `MESHPAAR: ALLES OK` or `MESHPAAR: FEHLER <what>`. The second one stays until its machine is
//! switched off, and the first one says when it noticed: `MESHPAAR WEG: nach <n> s` or
//! `MESHPAAR WEG: FEHLER <what>`.

use std::os::unix::fs::{chown, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{AppStatus, InstanceState, List, ListReply, Start, StartReply};
use ultar_bus::messages::mesh::{
    HandoffAnswer, HandoffIncoming, HandoffProgress, MeshState, OfferState, PairBegin, PairJoin,
    Peer, SendFile, SendOutcome, SetEnabled,
};
use ultar_bus::{Broker, Call, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_bus::{IncomingRequest, TypedSubscription};

const POLICY: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");
const FIREWALL: &str = include_str!("../../../../rootfs/etc/ultar/firewall");
/// The mesh's user (rootfs/etc/ultar/services/mesh.toml).
const USER: u32 = 833;
/// A step may take this long: a little less than a pairing code holds (300 s), so that a person at the
/// other device has the time for it.
const WAIT: Duration = Duration::from_secs(280);
/// What the files are made of: the network of the test looks for it (it must see none of it).
const MARK: &[u8] = b"NUR-FUER-DAS-ANDERE-GERAET-";

type Outcome<T> = Result<T, String>;

fn or<T, E: std::fmt::Debug>(result: Result<T, E>, what: &str) -> Outcome<T> {
    result.map_err(|e| format!("{what}: {e:?}"))
}

fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> Outcome<T> {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        if let Some(found) = look() {
            return Ok(found);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("{what}: not within {} s", WAIT.as_secs()))
}

fn content(size: usize) -> Vec<u8> {
    MARK.iter().copied().cycle().take(size).collect()
}

struct Device {
    dir: PathBuf,
    name: String,
    shell: Client,
    files: Client,
    opened: Receiver<Start>,
    mesh: Child,
    _broker: Broker,
}

fn answer(request: IncomingRequest, opened: &std::sync::mpsc::Sender<Start>) {
    if request.method() == List::METHOD {
        let app = |id: &str| AppStatus {
            app: id.to_owned(),
            uid: 0,
            profile: String::new(),
            version: String::new(),
            instances: Vec::new(),
            size_bytes: None,
        };
        let _ = request.reply(&ListReply {
            apps: vec![app("files")],
        });
    } else if let Ok(start) = request.decode::<Start>() {
        let _ = opened.send(start);
        let _ = request.reply(&StartReply {
            state: InstanceState::Running,
            pid: 1,
            already: false,
            opened: true,
        });
    }
}

fn start_mesh(dir: &Path, name: &str) -> Outcome<Child> {
    let mut command = Command::new("/bin/ultar-mesh");
    command
        .arg("--bus")
        .arg(dir.join("bus/system.mesh"))
        .arg("--state")
        .arg(dir.join("state"))
        .arg("--inbox")
        .arg(dir.join("inbox"))
        .arg("--share")
        .arg(dir.join("share"))
        .args(["--name", name, "--kind", "desktop"]);
    or(command.uid(USER).gid(USER).spawn(), "ultar-mesh")
}

impl Device {
    fn new(name: &str) -> Outcome<Device> {
        let dir = PathBuf::from("/tmp/meshpaar");
        for sub in ["bus", "state", "inbox", "share"] {
            or(std::fs::create_dir_all(dir.join(sub)), sub)?;
        }
        for sub in ["state", "inbox", "share"] {
            or(chown(dir.join(sub), Some(USER), Some(USER)), "chown")?;
        }
        for path in [dir.clone(), dir.join("bus")] {
            let open = std::fs::Permissions::from_mode(0o755);
            or(std::fs::set_permissions(path, open), "mode")?;
        }
        // the image's rules: the port is open for user 833 only
        let rules = Path::new("/").join("proc/ultar/firewall");
        or(std::fs::write(rules, FIREWALL), "firewall")?;
        let mut broker = Broker::builder(or(Policy::from_toml_str(POLICY), "policy")?);
        for who in [
            "system.mesh",
            "system.launcher",
            "system.shell",
            "app.files",
        ] {
            let identity = FixedIdentity::new(or(Identity::new(who), who)?);
            broker = broker.listen_with_mode(&dir.join("bus").join(who), Arc::new(identity), 0o666);
        }
        let broker = or(broker.start(), "broker")?;
        let client = |who: &str| {
            let options = ClientOptions::named(who);
            or(Client::connect(&dir.join("bus").join(who), options), who)
        };
        let launcher = client("system.launcher")?;
        let endpoint = or(launcher.register("launcher"), "register")?;
        let (tell, opened) = channel();
        std::thread::spawn(move || {
            let _launcher = launcher;
            endpoint.run(|request| answer(request, &tell))
        });
        Ok(Device {
            shell: client("system.shell")?,
            files: client("app.files")?,
            mesh: start_mesh(&dir, name)?,
            name: name.to_owned(),
            opened,
            dir,
            _broker: broker,
        })
    }

    fn call<C: Call>(&self, client: &Client, call: &C) -> Outcome<C::Reply> {
        until(C::METHOD, || {
            client.call(call, Duration::from_secs(10)).ok()
        })
    }

    fn switch_on(&self) -> Outcome<()> {
        let done = self.call(&self.shell, &SetEnabled { enabled: true })?;
        done.ok
            .then_some(())
            .ok_or("the mesh does not listen".into())
    }

    fn peer(&self, what: &str, wanted: impl Fn(&Peer) -> bool) -> Outcome<Peer> {
        let states = or(self.shell.subscribe::<MeshState>(), "mesh.state")?;
        until(what, || {
            let mut found = None;
            while let Ok(Some(state)) = states.try_recv() {
                found = state.peers.into_iter().find(|p| wanted(p));
            }
            found
        })
    }

    /// Takes the next file; its bytes must be the `size` bytes that were sent.
    fn take(&self, asked: &TypedSubscription<HandoffIncoming>, size: usize) -> Outcome<()> {
        let incoming = until("an offer", || asked.try_recv().ok().flatten())?;
        let yes = HandoffAnswer {
            offer: incoming.offer,
            accept: true,
        };
        self.call(&self.shell, &yes)?;
        let start = until("the file", || self.opened.try_recv().ok())?;
        let uri = start.uri.unwrap_or_default();
        let path = uri.strip_prefix("file://").unwrap_or(&uri);
        let bytes = or(std::fs::read(path), path)?;
        println!(
            "MESHPAAR von {}: {path} ({} Bytes)",
            incoming.from_name,
            bytes.len()
        );
        (bytes == content(size))
            .then_some(())
            .ok_or("the bytes differ".into())
    }

    fn send(&self, to: &str, name: &str, size: usize) -> Outcome<()> {
        let path = self.dir.join("share").join(name);
        or(std::fs::write(&path, content(size)), name)?;
        let progress = or(self.shell.subscribe::<HandoffProgress>(), "progress")?;
        let send = SendFile {
            device: to.to_owned(),
            ticket: path.display().to_string(),
        };
        let begun = Instant::now();
        until("offered", || {
            let outcome = self.files.call(&send, Duration::from_secs(10)).ok()?;
            matches!(outcome, SendOutcome::Offered { .. }).then_some(())
        })?;
        let last = until("opened there", || {
            let step = progress.try_recv().ok().flatten()?;
            let over = !matches!(step.state, OfferState::Asked | OfferState::Accepted);
            over.then_some(step.state)
        })?;
        println!(
            "MESHPAAR {name}: {last:?} nach {} ms",
            begun.elapsed().as_millis()
        );
        (last == OfferState::Opened)
            .then_some(())
            .ok_or(format!("{name}: {last:?}"))
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = self.mesh.kill();
        let _ = self.mesh.wait();
    }
}

const SIZES: [usize; 2] = [3_000_000, 40_000];

fn shows() -> Outcome<Device> {
    let mut device = Device::new("Tisch")?;
    device.switch_on()?;
    let asked = or(device.shell.subscribe::<HandoffIncoming>(), "incoming")?;
    let code = device.call(&device.shell, &PairBegin)?.code;
    println!("MESHPAAR CODE {code}");
    let states = or(device.shell.subscribe::<MeshState>(), "mesh.state")?;
    let own = || states.try_recv().ok().flatten().map(|state| state.id);
    let id = until("its own id", own)?;
    println!("MESHPAAR LINK {}", PairJoin { device: id, code }.link());
    let peer = device.peer("paired", |p| p.paired && p.reachable)?;
    println!("MESHPAAR gekoppelt mit {}", peer.name);
    device.take(&asked, SIZES[0])?;
    // the service dies and is started again, as init does it: no code is needed any more
    let _ = device.mesh.kill();
    let _ = device.mesh.wait();
    device.mesh = start_mesh(&device.dir, &device.name)?;
    device.switch_on()?;
    let back = device.peer("back", |p| p.paired && p.reachable)?;
    println!("MESHPAAR wieder verbunden mit {}", back.name);
    device.take(&asked, SIZES[1])?;
    Ok(device)
}

/// The machine of the other device loses its power now: nobody ends the connection to it.
fn misses(device: &Device) {
    let begun = Instant::now();
    match device.peer("noticed", |p| p.paired && !p.reachable) {
        Ok(_) => println!("MESHPAAR WEG: nach {} s", begun.elapsed().as_secs()),
        Err(what) => println!("MESHPAAR WEG: FEHLER {what}"),
    }
}

fn takes(code: &str) -> Outcome<Device> {
    let device = Device::new("Tasche")?;
    device.switch_on()?;
    let peer = device.peer("found by its broadcasts", |p| {
        p.name == "Tisch" && p.reachable
    })?;
    println!("MESHPAAR gefunden: {}", peer.name);
    let join = PairJoin {
        device: peer.id.clone(),
        code: code.to_owned(),
    };
    device.call(&device.shell, &join)?;
    device.peer("paired", |p| p.id == peer.id && p.paired && p.reachable)?;
    device.send(&peer.id, "erste.bin", SIZES[0])?;
    std::thread::sleep(Duration::from_secs(2));
    device.send(&peer.id, "zweite.bin", SIZES[1])?;
    Ok(device)
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        ["zeigt"] => shows(),
        ["nimmt", code] => takes(code),
        _ => Err("meshpaar zeigt | nimmt <code>".into()),
    };
    match done {
        Ok(device) => {
            println!("MESHPAAR: ALLES OK");
            if words.len() == 1 {
                misses(&device);
            } else {
                std::thread::sleep(3 * WAIT);
            }
        }
        Err(what) => {
            println!("MESHPAAR: FEHLER {what}");
            std::process::exit(1);
        }
    }
}
