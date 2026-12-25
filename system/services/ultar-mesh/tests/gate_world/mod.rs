//! The launcher's side of a device for the file tests of the mesh (`files_gate.rs`,
//! `files_gate_ends.rs`): a real broker with the launcher's real hand-over code behind it.
#![allow(dead_code, unused_imports)]

pub use super::common::World;
pub use std::fs::File;
pub use std::path::PathBuf;
pub use std::sync::{Arc, Mutex};
pub use std::time::{Duration, Instant};
pub use ultar_bus::messages::filepick::{split_request, Choice, Picked, Purpose};
pub use ultar_bus::messages::launcher::{FileOfferArm, FileTicket, Pick};
pub use ultar_bus::messages::mesh::{
    Activity, DeviceKind, HandoffProgress, OfferState, SendOutcome,
};
pub use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
pub use ultar_launcher::handover::{Handover, PART_PREFIX};
pub use ultar_mesh::file_gate::{FileGate, LauncherGate};
pub use ultar_mesh::inbox::ChosenFolder;
pub use ultar_mesh::node::Effect;

pub const PHONE: (DeviceKind, &[&str]) = (DeviceKind::Phone, &[]);
pub const PC: (DeviceKind, &[&str]) = (DeviceKind::Desktop, &[]);
pub const PASS: &str =
    "pass_fd  = [\"launcher.file_send\", \"launcher.file_receive\", \"launcher.pick\"]";

/// Makes the link `at` → `target` for a test that checks links are refused. Where the
/// file system forbids links (the device's volatile tree gives `EPERM`), the test does
/// not pass silently: it stops with „NICHT GEPRÜFT“ and says how to run it on a tree
/// that allows links (`TMPDIR` on the data disk; `docs/OFFEN-PLAN.md` 6.1b).
pub fn link(target: &std::path::Path, at: &std::path::Path) {
    if let Err(e) = std::os::unix::fs::symlink(target, at) {
        panic!(
            "NICHT GEPRÜFT: kein Verweis in {} ({e}) – die Ablehnung von Verweisen ist so nicht \
             belegt; den Test mit TMPDIR auf der Datenplatte wiederholen (z. B. TMPDIR=/data/tmp)",
            at.parent()
                .map_or_else(String::new, |p| p.display().to_string())
        );
    }
}

/// The launcher's side of one device: the person's areas, the broker, and the mesh's
/// way to the launcher.
pub struct Launcher {
    pub dir: PathBuf,
    pub areas: PathBuf,
    pub gate: Arc<dyn FileGate>,
    /// The folder the person chose for received files (Settings › Mesh).
    pub inbox: Arc<ChosenFolder>,
    /// The Files window: the one that says what the person chose.
    pub files: Client,
    /// An app without a file area, and the shell.
    pub editor: Client,
    pub shell: Client,
    /// The requests the picker was started with.
    pub started: Arc<Mutex<Vec<String>>>,
    pub _service: Client,
    pub broker: Option<Broker>,
}

/// The bus policy of the gate tests: the launcher (with `pass` for its descriptor rights), the
/// mesh, the Files window, the editor and the shell.
pub fn gate_policy(pass: &str) -> String {
    format!(
        r#"
[[rule]]
identity  = "system.launcher"
register  = ["launcher"]
subscribe = ["files.picked"]
{pass}

[[rule]]
identity = "system.mesh"
call     = ["launcher.file_send", "launcher.file_receive", "launcher.file_keep"]

[[rule]]
identity = "app.files"
call     = ["launcher.file_ticket"]
publish  = ["files.picked"]

[[rule]]
identity = "app.editor"
call     = ["launcher.pick", "launcher.file_offer"]
pass_fd  = ["launcher.file_offer"]

[[rule]]
identity = "system.shell"
call     = ["launcher.file_offer_arm"]
"#
    )
}

pub fn launcher(tag: &str, pass: &str) -> Launcher {
    let dir = std::env::temp_dir().join(format!("mesh-gate-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let areas = dir.join("areas");
    for area in ["documents", "downloads"] {
        std::fs::create_dir_all(areas.join(area)).unwrap();
    }
    let policy = gate_policy(pass);
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(&policy).unwrap())
        .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
        .listen(&dir.join("mesh.sock"), fixed("system.mesh"))
        .listen(&dir.join("files.sock"), fixed("app.files"))
        .listen(&dir.join("editor.sock"), fixed("app.editor"))
        .listen(&dir.join("shell.sock"), fixed("system.shell"))
        .start()
        .unwrap();
    let connect =
        |socket: &str| Client::connect(&dir.join(socket), ClientOptions::named("gate")).unwrap();
    let service = connect("launcher.sock");
    let endpoint = service.register("launcher").unwrap();
    let handover = Arc::new(Handover::new(Some(areas.clone()), None));
    if let Ok(picks) = service.subscribe::<Picked>() {
        let follower = Arc::clone(&handover);
        std::thread::spawn(move || {
            while let Ok(picked) = picks.recv() {
                follower.picked(&picked, &|_, _| None);
            }
        });
    }
    let started: Arc<Mutex<Vec<String>>> = Arc::default();
    let requests = Arc::clone(&started);
    std::thread::spawn(move || {
        endpoint.run(|request| {
            handover.answer(request, &|uri, _| {
                requests.lock().unwrap().push(uri.to_owned());
                true
            })
        })
    });
    let inbox = Arc::new(ChosenFolder::default());
    let gate = LauncherGate::new(connect("mesh.sock")).with_folder(Arc::clone(&inbox));
    Launcher {
        gate: Arc::new(gate),
        inbox,
        files: connect("files.sock"),
        editor: connect("editor.sock"),
        shell: connect("shell.sock"),
        started,
        dir,
        areas,
        _service: service,
        broker: Some(broker),
    }
}

impl Launcher {
    pub fn write(&self, below_areas: &str, content: &[u8]) -> PathBuf {
        let path = self.areas.join(below_areas);
        std::fs::write(&path, content).unwrap();
        path
    }

    /// The person chose `place` in the Files window to be sent by `service`: the ticket,
    /// or nothing when the launcher refuses.
    pub fn chosen(&self, place: &str, service: &str) -> Option<String> {
        let call = FileTicket {
            place: place.to_owned(),
            service: service.to_owned(),
        };
        let wait = std::time::Duration::from_secs(5);
        self.files.call(&call, wait).ok().map(|t| t.ticket)
    }

    /// The editor asks for a file and the person chooses `below_areas` in the picker (this
    /// test is the Files window): the open file the editor gets.
    pub fn picked(&self, below_areas: &str) -> File {
        let wait = Duration::from_secs(10);
        let before = self.started.lock().unwrap().len();
        let (editor, call) = (
            self.editor.clone(),
            Pick {
                purpose: Purpose::File,
                start: String::new(),
                by_path: false,
            },
        );
        let asking = std::thread::spawn(move || editor.call_with_fds(&call, &[], wait));
        let deadline = Instant::now() + wait;
        let uri = loop {
            if let Some(uri) = self.started.lock().unwrap().get(before) {
                break uri.clone();
            }
            assert!(Instant::now() < deadline, "the picker was not started");
            std::thread::sleep(Duration::from_millis(5));
        };
        let (_, request) = split_request(&uri);
        let choice = Choice {
            uri: String::new(),
            path: self.areas.join(below_areas).display().to_string(),
            name: String::new(),
        };
        let answer = Picked {
            ticket: request.unwrap().1.to_owned(),
            choice: Some(choice),
            replace: false,
        };
        self.files.publish(&answer).unwrap();
        let (_, mut fds) = asking.join().unwrap().unwrap();
        File::from(fds.remove(0))
    }

    /// The person asks to hand over what is in front (the shell's gesture).
    pub fn arm(&self) {
        let wait = Duration::from_secs(5);
        self.shell.call(&FileOfferArm, wait).unwrap();
    }

    pub fn downloads(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.areas.join("downloads"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Launcher {
    fn drop(&mut self) {
        // the broker first: it ends through its socket files
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A phone and a desktop, paired, each with its launcher as the only way to files.
pub fn meshed(tag: &str, phone: &Launcher, pc: &Launcher) -> World {
    meshed_with(tag, (phone, pc), &[])
}

/// The same with the apps `there` on the computer.
pub fn meshed_with(tag: &str, (phone, pc): (&Launcher, &Launcher), there: &[&str]) -> World {
    let mut w = World::new(tag, &[PHONE, (PC.0, there)]);
    w.link(0, 1);
    w.pair(0, 1, None);
    w.take(0);
    w.take(1);
    w.nodes[0].set_file_gate(Some(Arc::clone(&phone.gate)));
    w.nodes[1].set_file_gate(Some(Arc::clone(&pc.gate)));
    w
}

/// The mesh of device 0 sends what `file` names (a ticket – or anything else).
pub fn sent(w: &mut World, file: &str) -> bool {
    let peer = w.id(1);
    let (outcome, effects) = w.nodes[0].send_file(&peer, file, w.now);
    w.run(0, effects);
    matches!(outcome, SendOutcome::Offered { .. })
}

/// The person chooses `place` in the Files window of `phone`, and it is sent.
pub fn offered(w: &mut World, phone: &Launcher, place: &str) -> bool {
    let ticket = phone.chosen(place, "system.mesh");
    ticket.is_some_and(|ticket| sent(w, &ticket))
}

pub fn incoming(effects: &[Effect]) -> u64 {
    let offer = effects.iter().find_map(|e| match e {
        Effect::Incoming(i) => Some(i.offer),
        _ => None,
    });
    offer.unwrap()
}

pub fn states(effects: &[Effect]) -> Vec<OfferState> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Progress(HandoffProgress { state, .. }) => Some(*state),
            _ => None,
        })
        .collect()
}

/// What an app reports while it shows `title`, with `file` as the activity's file.
pub fn shown(title: &str, file: &str) -> Activity {
    Activity {
        app: "editor".into(),
        title: title.into(),
        uri: None,
        file: Some(file.into()),
    }
}
