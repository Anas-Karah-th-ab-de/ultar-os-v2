//! The helper's tool `send_file` against the launcher's real hand-over code (OFFEN-PLAN 5.12),
//! with the shipped bus policy (`rootfs/etc/ultar/bus-policy.toml`): the helper opens the Files
//! window, the card says that it waits for the person, the person chooses, and the mesh gets a
//! ticket for exactly that file – the helper never names or holds the file. A stand-in mesh
//! redeems the ticket at the launcher (`launcher.file_send`) and reads the file through the
//! descriptor it gets; like the real one it knows devices by their id alone.

use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_agentd::audit::Audit;
use ultar_agentd::toolbox::BusTools;
use ultar_agentd::tools::{Call, Limits, Toolbox};
use ultar_bus::messages::agent::{Card, CardState, Progress, StepOutcome};
use ultar_bus::messages::filepick::{split_request, Choice, Picked};
use ultar_bus::messages::launcher::FileSend;
use ultar_bus::messages::mesh::{
    DeviceKind, MeshState, Peer, SendFile, SendOutcome, Stage, Target,
};
use ultar_bus::messages::sysdialog::AuthResult;
use ultar_bus::Client;
use ultar_launcher::handover::Handover;
use ultar_svckit::testkit::{dialog_answer, dialog_asked, World};

const WAIT: Duration = Duration::from_secs(10);

fn policy() -> String {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../rootfs/etc/ultar/bus-policy.toml"
    );
    std::fs::read_to_string(file).unwrap()
}

/// What the stand-in mesh got: the device's id, the file's name and content.
type Got = Arc<Mutex<Vec<(String, String, Vec<u8>)>>>;

struct Scene {
    world: World,
    areas: PathBuf,
    helper: Client,
    /// Request URIs the Files window was started with.
    started: Arc<Mutex<Vec<String>>>,
    got: Got,
    progress: Arc<Mutex<Vec<Progress>>>,
    cards: Arc<Mutex<Vec<Card>>>,
}

/// The launcher: its real hand-over code; the Files window is started by the test (the URIs).
fn launcher(world: &World, areas: &std::path::Path) -> Arc<Mutex<Vec<String>>> {
    let handover = Arc::new(Handover::new(Some(areas.to_owned()), None));
    let launcher = world.client("system.launcher");
    let picks = launcher.subscribe::<Picked>().unwrap();
    let follower = Arc::clone(&handover);
    std::thread::spawn(move || {
        while let Ok(picked) = picks.recv() {
            follower.picked(&picked, &|_, _| None);
        }
    });
    let started: Arc<Mutex<Vec<String>>> = Arc::default();
    let endpoint = launcher.register("launcher").unwrap();
    let uris = Arc::clone(&started);
    std::thread::spawn(move || {
        let _keep = launcher;
        endpoint.run(|request| {
            handover.answer(request, &|uri, _| {
                uris.lock().unwrap().push(uri.to_owned());
                true
            })
        })
    });
    started
}

fn peer(id: &str, name: &str, reachable: bool) -> Peer {
    Peer {
        id: id.into(),
        name: name.into(),
        kind: DeviceKind::Phone,
        capabilities: Vec::new(),
        paired: true,
        reachable,
        rights: Vec::new(),
    }
}

/// The mesh: redeems the ticket at the launcher, reads the file, offers it to the device.
fn mesh(world: &World) -> Got {
    let got = Got::default();
    let mesh = world.client("system.mesh");
    let peers = vec![peer("phone-1", "Phone", true), peer("tab-1", "Tab", false)];
    let state = MeshState {
        enabled: true,
        peers,
        ..MeshState::default()
    };
    mesh.publish(&state).unwrap();
    let endpoint = mesh.register("mesh").unwrap();
    let (seen, redeemer) = (Arc::clone(&got), mesh.clone());
    std::thread::spawn(move || {
        let _keep = mesh;
        endpoint.run(|request| {
            let _ = request.respond::<SendFile>(|call| {
                if call.device != "phone-1" {
                    return Ok(SendOutcome::NoTarget);
                }
                let send = FileSend {
                    ticket: call.ticket,
                };
                let Ok((reply, mut fds)) = redeemer.call_with_fds(&send, &[], WAIT) else {
                    return Ok(SendOutcome::NoTarget);
                };
                let mut content = Vec::new();
                let mut file = std::fs::File::from(fds.remove(0));
                file.read_to_end(&mut content).unwrap();
                let to = call.device.clone();
                seen.lock().unwrap().push((to, reply.name, content));
                let target = Target {
                    device: call.device,
                    name: "Phone".into(),
                    kind: DeviceKind::Phone,
                    stage: Stage::File,
                };
                Ok(SendOutcome::Offered { offer: 1, target })
            });
        })
    });
    got
}

/// Everything of topic `T` the shell sees.
fn watch<T: ultar_bus::Topic + Send + 'static>(shell: &Client) -> Arc<Mutex<Vec<T>>> {
    let seen: Arc<Mutex<Vec<T>>> = Arc::default();
    let watched = shell.subscribe::<T>().unwrap();
    let (into, keep) = (Arc::clone(&seen), shell.clone());
    std::thread::spawn(move || {
        let _keep = keep;
        while let Ok(t) = watched.recv() {
            into.lock().unwrap().push(t);
        }
    });
    seen
}

fn scene(tag: &str) -> Scene {
    let identities = [
        "system.launcher",
        "system.agentd",
        "system.mesh",
        "system.shell",
        "system.sysdialog",
        "app.files",
    ];
    let world = World::new(tag, &policy(), &identities);
    let areas = world.subdir("areas");
    std::fs::create_dir_all(areas.join("documents")).unwrap();
    let started = launcher(&world, &areas);
    let got = mesh(&world);
    let shell = world.client("system.shell");
    let (progress, cards) = (watch::<Progress>(&shell), watch::<Card>(&shell));
    std::thread::sleep(Duration::from_millis(100));
    Scene {
        helper: world.client("system.agentd"),
        world,
        areas,
        started,
        got,
        progress,
        cards,
    }
}

/// The helper's tools use `call`.
fn run(helper: &Client, stop: Arc<AtomicBool>, call: &Call) -> (StepOutcome, String) {
    let tools = BusTools {
        client: helper,
        reach: String::new(),
        lately: String::new(),
        now: None,
        id: 7,
        shown: "send the photo to my phone".into(),
        limits: Limits::default(),
        flows: None,
        memory: None,
        stop,
        audit: Audit::missing(),
        undo: None,
        sofar: Default::default(),
    };
    tools.run(call)
}

impl Scene {
    /// Waits until the Files window was started and the card says that the helper waits for
    /// the person; the window's request URI.
    fn window_open(&self) -> String {
        let deadline = Instant::now() + WAIT;
        let uri = loop {
            if let Some(uri) = self.started.lock().unwrap().first().cloned() {
                break uri;
            }
            assert!(
                Instant::now() < deadline,
                "the Files window was not started"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        let waits = |cards: &Vec<Card>| {
            cards
                .iter()
                .any(|c| c.id == 7 && c.state == CardState::NeedsYou)
        };
        while !waits(&self.cards.lock().unwrap()) {
            assert!(Instant::now() < deadline, "no card waits for the person");
            std::thread::sleep(Duration::from_millis(5));
        }
        // (cards and progress reach this test through two threads)
        let waiting = Progress::Waiting("send_file".into());
        while !self.progress.lock().unwrap().contains(&waiting) {
            assert!(Instant::now() < deadline, "no progress says it waits");
            std::thread::sleep(Duration::from_millis(5));
        }
        uri
    }

    /// Runs `send_file` as the helper does (acting allowed); `choose` is the person in the
    /// Files window: it gets the window's ticket and says what was chosen (`None`: cancelled).
    /// `stop` is set before the person chooses.
    fn send(&self, choose: Option<PathBuf>, stop: bool) -> (StepOutcome, String) {
        self.send_to("phone-1", choose, stop)
    }

    /// The same for the device the model names.
    fn send_to(&self, device: &str, choose: Option<PathBuf>, stop: bool) -> (StepOutcome, String) {
        let stopped = Arc::new(AtomicBool::new(false));
        let helper = self.helper.clone();
        let flag = Arc::clone(&stopped);
        let call = Call::new("send_file", &[("device", device)]);
        let running = std::thread::spawn(move || run(&helper, flag, &call));
        let uri = self.window_open();
        if stop {
            stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        let (_, request) = split_request(&uri);
        let (_, ticket) = request.unwrap();
        let picked = Picked {
            ticket: ticket.to_owned(),
            choice: choose.map(|path| Choice {
                uri: String::new(),
                path: path.display().to_string(),
                name: "shown name".into(),
            }),
            replace: false,
        };
        self.world.client("app.files").publish(&picked).unwrap();
        running.join().unwrap()
    }
}

#[test]
fn the_mesh_gets_the_one_file_the_person_chose_and_the_card_waits_meanwhile() {
    let s = scene("send-file");
    let photo = s.areas.join("documents/photo.jpg");
    std::fs::write(&photo, b"picture").unwrap();
    let (outcome, said) = s.send(Some(photo), false);
    assert_eq!(outcome, StepOutcome::Done, "{said}");
    assert!(said.contains("offered to Phone"), "{said}");
    let got = s.got.lock().unwrap().clone();
    let photo = ("photo.jpg".to_owned(), b"picture".to_vec());
    assert_eq!(got, [("phone-1".to_owned(), photo.0, photo.1)]);
}

/// The person says "my phone", the model passes the name on: the mesh gets the id. (Two devices
/// in QEMU, 25.12.2026: the file was chosen, then nothing went, the mesh knew no "Wohnzimmer".)
#[test]
fn the_device_is_meant_by_its_name_too() {
    let s = scene("send-file-name");
    let photo = s.areas.join("documents/photo.jpg");
    std::fs::write(&photo, b"picture").unwrap();
    let (outcome, said) = s.send_to("phone", Some(photo), false);
    assert_eq!(outcome, StepOutcome::Done, "{said}");
    assert_eq!(s.got.lock().unwrap()[0].0, "phone-1");
}

/// A device nobody paired, or one that is not connected: no window opens, nobody chooses a file
/// in vain.
#[test]
fn no_window_opens_for_a_device_that_cannot_get_the_file() {
    let s = scene("send-file-nobody");
    for device in ["Kitchen", "Tab", "tab-1"] {
        let call = Call::new("send_file", &[("device", device)]);
        let (outcome, said) = run(&s.helper, Arc::default(), &call);
        assert_eq!(outcome, StepOutcome::Failed, "{device}: {said}");
        assert!(s.started.lock().unwrap().is_empty(), "{device}");
    }
}

/// What a question of the system dialog names, by key.
type Args = Vec<(String, String)>;

/// After the request read words of others the person is asked first: the system dialog names
/// the device, not its id.
#[test]
fn the_system_dialog_names_the_device() {
    let s = scene("send-file-dialog");
    let asked: Arc<Mutex<Vec<Args>>> = Arc::default();
    let seen = Arc::clone(&asked);
    s.world
        .serve("system.sysdialog", "sysdialog", move |request| {
            let ask = dialog_asked(&request).unwrap();
            let subject = ask.subject.clone().expect("what it is about");
            seen.lock().unwrap().push(subject.args);
            let _ = request.reply(&dialog_answer(&ask, AuthResult::Cancelled));
        });
    for device in ["phone-1", "PHONE"] {
        let mut call = Call::new("send_file", &[("device", device)]);
        call.tainted = true;
        let (outcome, said) = run(&s.helper, Arc::default(), &call);
        assert_eq!(outcome, StepOutcome::NotConfirmed, "{said}");
    }
    let name = vec![("device".to_owned(), "Phone".to_owned())];
    assert_eq!(*asked.lock().unwrap(), [name.clone(), name]);
    assert!(s.started.lock().unwrap().is_empty());
}

#[test]
fn nothing_goes_when_the_person_cancels_or_stopped_the_request_or_chose_no_file_of_theirs() {
    // cancelled in the Files window
    let s = scene("send-file-cancel");
    let (outcome, said) = s.send(None, false);
    assert_eq!(outcome, StepOutcome::Failed, "{said}");
    assert!(s.got.lock().unwrap().is_empty());
    // the person stopped the request while the window was open: the choice is not sent
    let s = scene("send-file-stop");
    let photo = s.areas.join("documents/photo.jpg");
    std::fs::write(&photo, b"picture").unwrap();
    let (outcome, said) = s.send(Some(photo), true);
    assert_eq!(outcome, StepOutcome::Failed, "{said}");
    assert!(s.got.lock().unwrap().is_empty());
    // a place outside the person's areas gives no ticket
    let s = scene("send-file-outside");
    let (outcome, said) = s.send(Some(PathBuf::from("/etc/passwd")), false);
    assert_eq!(outcome, StepOutcome::Failed, "{said}");
    assert!(s.got.lock().unwrap().is_empty());
}
