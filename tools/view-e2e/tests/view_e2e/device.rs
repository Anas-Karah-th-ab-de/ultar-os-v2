//! One device of the test: its bus with the shipped rules, the real mesh and screen services as
//! processes, the real system dialog in a thread, its screen; and pairing two of them.

use crate::display::{Display, DOWN, ENTER, ESCAPE, SHIFT, TAB};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;
use ultar_bus::messages::mesh::{
    Done, MeshState, PairBegin, PairJoin, Peer, Right, SetEnabled, SetRights,
};
use ultar_bus::messages::mesh_view::ViewState;
use ultar_bus::messages::notify::PostReply;
use ultar_bus::{BusError, Call, Client, ClientOptions, ErrorCode};
use ultar_compositor::keymap::Layout;
use ultar_desktop::app::{sysdialog, Options};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};
use ultar_ui::Lang;

/// The rules of a device, as shipped.
const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");
/// The viewer app on the bus.
pub const VIEWER: &str = "app.remote";
const DIALOG: &str = "system.sysdialog";

/// A program of the workspace, built if needed (a test of another package has no
/// `CARGO_BIN_EXE_` for it).
fn program(name: &str) -> PathBuf {
    static BUILT: Once = Once::new();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    BUILT.call_once(|| {
        let packages = ["ultar-mesh", "ultar-screend", "ultar-remote"];
        let status = Command::new(&cargo)
            .args(["build", "-q"])
            .args(packages.map(|p| ["-p", p]).concat())
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the programs build");
    });
    let exe = std::env::current_exe().unwrap();
    let debug = exe.parent().and_then(Path::parent).unwrap();
    debug.join(name)
}

pub fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(30));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

pub struct Device {
    pub display: Display,
    pub shell: Client,
    pub world: World,
    _services: Vec<Daemon>,
    stop: Arc<AtomicBool>,
}

impl Device {
    /// `port`: its own (it also tells the tests apart); `peer`: the device it connects to.
    pub fn new(name: &str, (port, peer): (u16, Option<u16>), layout: Layout) -> Device {
        let tokens = [
            "system.mesh",
            "system.screend",
            "system.shell",
            "system.notifyd",
        ];
        let tag = format!("view-e2e-{name}-{port}");
        let world = World::with_programs(&tag, SHIPPED, &tokens, &[DIALOG, VIEWER]);
        world.serve("system.notifyd", "notify", |request| {
            let _ = request.reply(&PostReply { id: 1 });
        });
        let socket = world.dir.join("compositor.sock");
        let display = Display::start(&socket, layout);
        let (state, inbox) = (world.subdir("state"), world.subdir("inbox"));
        let port = port.to_string();
        let peer = peer.map(|p| format!("127.0.0.1:{p}"));
        let mut mesh = vec![
            ["--state", state.to_str().unwrap()],
            ["--inbox", inbox.to_str().unwrap()],
            ["--name", name],
            ["--kind", "desktop"],
            ["--port", &port],
            ["--announce", "off"],
        ];
        mesh.extend(peer.iter().map(|p| ["--peer", p.as_str()]));
        let screen = ["--compositor", socket.to_str().unwrap()];
        let start = |bin: &str, who: &str, args: &[&str]| {
            world.spawn(program(bin).to_str().unwrap(), who, args)
        };
        let services = vec![
            start("ultar-mesh", "system.mesh", &mesh.concat()),
            start("ultar-screend", "system.screend", &screen),
        ];
        let stop = Arc::new(AtomicBool::new(false));
        dialogs(&world, &socket, stop.clone());
        Device {
            shell: world.client("system.shell"),
            display,
            world,
            _services: services,
            stop,
        }
    }

    /// The person answers the question of the system with the keyboard: No has the focus at
    /// first, what may be seen is the stop before it, Yes the one after it. `down`: how many
    /// steps down in the list (0: the whole screen, 1: the front window).
    pub fn allows(&self, down: usize) {
        assert!(wait_until(WAIT, || self.display.is_asked()), "a question");
        if down > 0 {
            self.display.press(&[SHIFT], TAB);
            (0..down).for_each(|_| self.display.press(&[], DOWN));
            self.display.press(&[], TAB);
        }
        self.display.press(&[], TAB);
        self.display.press(&[], ENTER);
    }

    /// The person says no.
    pub fn refuses(&self) {
        assert!(wait_until(WAIT, || self.display.is_asked()), "a question");
        self.display.press(&[], ESCAPE);
    }

    /// Who sees whom now (`mesh.view_state`, what the shell shows its pill from).
    pub fn view_state(&self) -> ViewState {
        let states = self.shell.subscribe::<ViewState>().unwrap();
        states.recv_timeout(WAIT).unwrap_or_default()
    }

    /// The viewer app of this device, as the person starts it for `device`.
    pub fn viewer(&self, device: &str) -> Daemon {
        let child = Command::new(program("ultar-remote"))
            .arg("--compositor")
            .arg(&self.display.socket)
            .arg("--bus")
            .arg(self.world.socket_of(VIEWER))
            .args(["--device", device, "--lang", "ar"])
            .stdin(Stdio::null())
            .spawn();
        Daemon(child.unwrap())
    }

    /// A second look at what the viewer app gets (same identity on the bus).
    pub fn viewer_bus(&self) -> Client {
        let options = ClientOptions::named("look");
        Client::connect(&self.world.socket_of(VIEWER), options).unwrap()
    }

    fn peer(&self, name: &str, fits: impl Fn(&Peer) -> bool) -> String {
        let mut id = None;
        assert!(wait_until(WAIT, || {
            let states = self.shell.subscribe::<MeshState>().unwrap();
            let peers = states.recv_timeout(WAIT).map(|s| s.peers);
            let peers = peers.unwrap_or_default();
            let found = peers.iter().find(|p| p.name == name && fits(p));
            id = found.map(|p| p.id.clone());
            id.is_some()
        }));
        id.unwrap()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// The system dialog program on `world`'s bus and the compositor at `socket`.
fn dialogs(world: &World, socket: &Path, stop: Arc<AtomicBool>) {
    let options = Options {
        compositor: socket.to_owned(),
        bus: Some(world.socket_of(DIALOG)),
        lang: Lang::En,
        light: false,
        bar: None,
        state: None,
        desk_folder: None,
        areas: None,
    };
    std::thread::spawn(move || {
        let _ = sysdialog::run(&options, &|| stop.load(Ordering::SeqCst));
    });
}

/// Both on and paired; `source` lets `viewer` see and operate it. The id of `source`.
pub fn pair(viewer: &Device, source: &Device, names: (&str, &str)) -> String {
    let on = SetEnabled { enabled: true };
    for device in [source, viewer] {
        assert_eq!(call(&device.shell, &on).unwrap(), Done { ok: true });
    }
    let source_id = viewer.peer(names.1, |p| !p.paired);
    let code = call(&source.shell, &PairBegin).unwrap().code;
    let join = PairJoin {
        device: source_id.clone(),
        code,
    };
    assert_eq!(call(&viewer.shell, &join).unwrap(), Done { ok: true });
    let viewer_id = source.peer(names.0, |p| p.paired);
    let set = SetRights::of(&viewer_id, vec![Right::Handoff, Right::Control]);
    assert_eq!(call(&source.shell, &set).unwrap(), Done { ok: true });
    viewer.peer(names.1, |p| p.paired && p.reachable);
    source_id
}
