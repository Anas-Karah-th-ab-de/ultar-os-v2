//! Two real `ultar-mesh` services, each on its own bus as on two devices: switched on by
//! the settings, paired with a code, an activity handed over by the shell, accepted on
//! the other device and opened there through the launcher.

use std::net::TcpStream;
use std::sync::mpsc;
use std::time::Duration;
use ultar_bus::messages::launcher::{
    AppStatus, InstanceState, List, ListReply, Resolve, ResolveReply, Start, StartReply,
};
use ultar_bus::messages::mesh::{
    Activity, Done, HandoffAnswer, HandoffIncoming, HandoffProgress, HandoffSend, HandoffTargets,
    MeshState, OfferState, PairBegin, PairJoin, SendOutcome, SetActivity, SetEnabled, Stage,
};
use ultar_bus::messages::mesh_dialog::{AskHandoff, HandoffDecision};
use ultar_bus::messages::mesh_received::FileReceived;
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_mesh::secure::{self, Keys};
use ultar_mesh::wire::{Frame, VERSION};
use ultar_svckit::testkit::{free_port, wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.mesh"
register = ["mesh"]
publish = ["mesh.state", "mesh.relay", "mesh.handoff_incoming", "mesh.handoff_progress", "mesh.clipboard", "mesh.received"]
call = ["launcher.list", "launcher.start", "launcher.resolve", "sysdialog.handoff", "llm.complete"]
subscribe = ["llm.state", "session.state", "account.removed", "settings.changed", "mesh.viewing"]

[[rule]]
identity = "system.llm"
register = ["llm"]
publish = ["llm.state"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.shell"
call = ["mesh.*"]
subscribe = ["mesh.*"]

[[rule]]
identity = "app.*"
call = ["mesh.set_activity"]
"#;

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(10));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

struct Device {
    world: World,
    daemon: Daemon,
    args: Vec<String>,
    shell: Client,
    started: mpsc::Receiver<Start>,
}

fn start(world: &World, args: &[String]) -> Daemon {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    world.spawn(env!("CARGO_BIN_EXE_ultar-mesh"), "system.mesh", &args)
}

impl Device {
    /// The service is ended like by a fault and started again, as the service manager does it.
    fn start_again(&mut self) {
        self.daemon.crash();
        // the bus notices it a moment later; until then a call still goes to the one that is gone
        let gone = |e| matches!(e, BusError::Remote(ErrorCode::UnknownService));
        let ask = || self.shell.call(&HandoffTargets, WAIT).is_err_and(gone);
        assert!(wait_until(WAIT, ask), "the bus still knows it");
        self.daemon = start(&self.world, &self.args);
    }
}

fn launcher(world: &World) -> mpsc::Receiver<Start> {
    let (tx, started) = mpsc::channel();
    world.serve("system.launcher", "launcher", move |request| {
        if request.method() == List::METHOD {
            let apps = ["editor", "browser", "files"]
                .iter()
                .map(|app| AppStatus {
                    app: (*app).to_owned(),
                    uid: 0,
                    profile: String::new(),
                    version: String::new(),
                    instances: Vec::new(),
                    size_bytes: None,
                })
                .collect();
            let _ = request.reply(&ListReply { apps });
        } else if let Ok(asked) = request.decode::<Resolve>() {
            // the app for such files here, as on a computer with Ultar Office
            let letter = asked.uri.ends_with(".docx");
            let app = letter.then(|| "office-suite".to_owned());
            let _ = request.reply(&ResolveReply { app });
        } else if let Ok(start) = request.decode::<Start>() {
            let _ = tx.send(start);
            let _ = request.reply(&StartReply {
                state: InstanceState::Running,
                pid: 1,
                already: false,
                opened: true,
            });
        }
    });
    started
}

fn device(tag: &str, name: &str, port: u16, peer: Option<u16>) -> Device {
    let identities = [
        "system.mesh",
        "system.launcher",
        "system.sysdialog",
        "system.llm",
        "system.shell",
        "app.editor",
        "app.doc",
        "app.browser",
    ];
    let world = World::new(tag, POLICY, &identities);
    let started = launcher(&world);
    let state = world.subdir("state");
    let inbox = world.subdir("inbox");
    let port = port.to_string();
    let peer = peer.map(|p| format!("127.0.0.1:{p}"));
    let home = world.subdir("home");
    let mut args = vec!["--state", state.to_str().unwrap()];
    args.extend(["--share", home.to_str().unwrap()]);
    args.extend(["--inbox", inbox.to_str().unwrap(), "--name", name]);
    args.extend(["--kind", "desktop", "--port", &port, "--announce", "off"]);
    if let Some(peer) = &peer {
        args.extend(["--peer", peer]);
    }
    let args: Vec<String> = args.into_iter().map(str::to_owned).collect();
    let daemon = start(&world, &args);
    let shell = world.client("system.shell");
    Device {
        world,
        daemon,
        args,
        shell,
        started,
    }
}

/// Switches both on; the id under which `a` sees `b`.
fn switch_on(a: &Device, b: &Device) -> String {
    let state_a = a.shell.subscribe::<MeshState>().unwrap();
    // Off after start: nothing listens, nobody is seen.
    let first = state_a.recv_timeout(WAIT).unwrap();
    assert!(!first.enabled && first.peers.is_empty());
    let on = SetEnabled { enabled: true };
    assert_eq!(call(&b.shell, &on).unwrap(), Done { ok: true });
    assert_eq!(call(&a.shell, &on).unwrap(), Done { ok: true });
    let mut peer = None;
    assert!(wait_until(WAIT, || {
        while let Ok(Some(state)) = state_a.try_recv() {
            let desk = state.peers.iter().find(|p| p.name == "Desk");
            peer = desk.map(|p| p.id.clone());
        }
        peer.is_some()
    }));
    peer.unwrap()
}

/// The editor of `a` reports a document; what an app may not do is checked on the way.
fn report_document(a: &Device) -> std::path::PathBuf {
    let app = a.world.client("app.editor");
    let source = a.world.subdir("home").join("letter.txt");
    std::fs::write(&source, vec![b'x'; 300_000]).unwrap();
    let set = SetActivity {
        activity: Some(Activity {
            app: "editor".into(),
            title: "letter.txt".into(),
            uri: Some(format!("file://{}#line=3", source.display())),
            file: Some(source.to_str().unwrap().to_owned()),
        }),
        window: Some(1),
    };
    assert_eq!(call(&app, &set).unwrap(), Done { ok: true });
    // An app cannot speak for another app, nor send anything itself.
    let other = a.world.client("app.browser");
    assert_eq!(call(&other, &set).unwrap(), Done { ok: false });
    assert!(call(&app, &HandoffSend { target: None }).is_err());
    source
}

fn pair_and_send(a: &Device, b: &Device, peer: &str) {
    // Not paired yet: nowhere to hand it to.
    let send = HandoffSend { target: None };
    assert_eq!(call(&a.shell, &send).unwrap(), SendOutcome::NoTarget);
    let code = call(&b.shell, &PairBegin).unwrap().code;
    let join = PairJoin {
        device: peer.to_owned(),
        code,
    };
    assert_eq!(call(&a.shell, &join).unwrap(), Done { ok: true });
    let mut outcome = SendOutcome::NoTarget;
    assert!(wait_until(WAIT, || {
        outcome = call(&a.shell, &send).unwrap();
        matches!(outcome, SendOutcome::Offered { .. })
    }));
    let SendOutcome::Offered { target, .. } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!((target.device.as_str(), target.stage), (peer, Stage::State));
}

#[test]
fn two_services_pair_and_hand_a_document_over() {
    let (port_a, port_b) = (free_port(), free_port());
    let b = device("mesh-b", "Desk", port_b, None);
    let a = device("mesh-a", "Phone", port_a, Some(port_b));
    let incoming_b = b.shell.subscribe::<HandoffIncoming>().unwrap();
    let progress_a = a.shell.subscribe::<HandoffProgress>().unwrap();
    let peer = switch_on(&a, &b);
    report_document(&a);
    pair_and_send(&a, &b, &peer);

    // The other device asks its person; nothing was opened, nothing was written.
    let asked = incoming_b.recv_timeout(WAIT).unwrap();
    assert_eq!(asked.from_name, "Phone");
    assert_eq!(asked.title, "letter.txt");
    assert!(b.started.try_recv().is_err());
    let inbox = b.world.subdir("inbox");
    assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 0);
    let answer = HandoffAnswer {
        offer: asked.offer,
        accept: true,
    };
    assert_eq!(call(&b.shell, &answer).unwrap(), Done { ok: true });

    // Accepted: the launcher of the other device opens the same app at the same place.
    let start = b.started.recv_timeout(WAIT).unwrap();
    let arrived = inbox.join("letter.txt");
    assert_eq!(start.app, "editor");
    let place = format!("file://{}#line=3", arrived.display());
    assert_eq!(start.uri.unwrap(), place);
    assert_eq!(std::fs::read(&arrived).unwrap().len(), 300_000);
    let mut seen = Vec::new();
    assert!(wait_until(WAIT, || {
        while let Ok(Some(p)) = progress_a.try_recv() {
            seen.push(p.state);
        }
        seen.contains(&OfferState::Opened)
    }));
    let all = [OfferState::Asked, OfferState::Accepted, OfferState::Opened];
    assert_eq!(seen, all);
}

/// The mesh is as the person left it when its service starts again: switched on, the paired device
/// is back without a word from anybody (before, it was off after every start of the device and
/// after every fault); switched off, nothing listens.
#[test]
fn the_switch_and_the_pairing_stand_after_a_restart() {
    let (port_a, port_b) = (free_port(), free_port());
    let mut b = device("meshr-b", "Desk", port_b, None);
    let a = device("meshr-a", "Phone", port_a, Some(port_b));
    let peer = switch_on(&a, &b);
    report_document(&a);
    pair_and_send(&a, &b, &peer);
    let states = a.shell.subscribe::<MeshState>().unwrap();
    b.start_again();
    let (mut gone, mut back) = (false, false);
    assert!(
        wait_until(WAIT, || {
            while let Ok(Some(state)) = states.try_recv() {
                let desk = state.peers.iter().find(|p| p.id == peer);
                gone |= desk.is_some_and(|p| !p.reachable);
                back = gone && desk.is_some_and(|p| p.reachable && p.paired);
            }
            back
        }),
        "gone: {gone}"
    );
    let off = SetEnabled { enabled: false };
    assert_eq!(call(&b.shell, &off).unwrap(), Done { ok: true });
    b.start_again();
    let targets = call(&b.shell, &HandoffTargets);
    assert_eq!(targets.unwrap().targets, []);
    let port = std::net::TcpStream::connect(("127.0.0.1", port_b));
    assert!(port.is_err(), "it was switched off");
}

/// The system dialog of a device: answers every question with `accept` and records it.
fn system_dialog(d: &Device, accept: bool) -> mpsc::Receiver<AskHandoff> {
    let (tx, asked) = mpsc::channel();
    d.world
        .serve("system.sysdialog", "sysdialog", move |request| {
            if let Ok(question) = request.decode::<AskHandoff>() {
                let _ = tx.send(question);
                let decision = HandoffDecision {
                    activation_token: accept.then_some(77),
                    ..HandoffDecision::plain(accept)
                };
                let _ = request.reply(&decision);
            }
        });
    asked
}

#[test]
fn the_system_dialog_asks_and_its_answer_decides() {
    let (port_a, port_b) = (free_port(), free_port());
    let b = device("meshd-b", "Desk", port_b, None);
    let a = device("meshd-a", "Phone", port_a, Some(port_b));
    let asked = system_dialog(&b, true);
    let progress_a = a.shell.subscribe::<HandoffProgress>().unwrap();
    let peer = switch_on(&a, &b);
    report_document(&a);
    pair_and_send(&a, &b, &peer);
    // The person is asked in the trusted dialog with everything it shows.
    let question = asked.recv_timeout(WAIT).unwrap();
    assert_eq!(question.from_name, "Phone");
    assert_eq!(question.title, "letter.txt");
    assert_eq!(question.app, "editor");
    assert_eq!(question.size, Some(300_000));
    assert_eq!(question.stage, Stage::State);
    // Accepted there: the launcher opens it, the sender learns it.
    let start = b.started.recv_timeout(WAIT).unwrap();
    assert_eq!(start.app, "editor");
    let token = start.activation_token;
    // it takes the keyboard with the press on Accept
    assert_eq!(token, Some(77));
    let mut seen = Vec::new();
    assert!(wait_until(WAIT, || {
        while let Ok(Some(p)) = progress_a.try_recv() {
            seen.push(p.state);
        }
        seen.contains(&OfferState::Opened)
    }));
}

/// A letter of the phone's word processor goes on in the app that opens letters on this device,
/// which has no such word processor (a computer with Ultar Office) – not in the window of Files,
/// and nobody is told that some file came.
#[test]
fn a_document_of_an_app_that_is_not_here_opens_in_the_app_for_such_files() {
    let (port_a, port_b) = (free_port(), free_port());
    let b = device("mesho-b", "Desk", port_b, None);
    let a = device("mesho-a", "Phone", port_a, Some(port_b));
    let _asked = system_dialog(&b, true);
    let peer = switch_on(&a, &b);
    report_document(&a);
    pair_and_send(&a, &b, &peer);
    assert_eq!(b.started.recv_timeout(WAIT).unwrap().app, "editor");
    let came = b.shell.subscribe::<FileReceived>().unwrap();
    for (app, name, opens) in [
        ("doc", "letter.docx", "office-suite"),
        ("doc", "letter.odd", "files"),
    ] {
        let file = a.world.subdir("home").join(name);
        std::fs::write(&file, b"letter").unwrap();
        let set = SetActivity {
            activity: Some(Activity {
                app: app.into(),
                title: name.into(),
                uri: None,
                file: Some(file.to_str().unwrap().to_owned()),
            }),
            window: Some(1),
        };
        let word_processor = a.world.client("app.doc");
        assert_eq!(call(&word_processor, &set).unwrap(), Done { ok: true });
        let front = Activity {
            app: app.into(),
            title: name.into(),
            uri: None,
            file: None,
        };
        let front = SetActivity {
            activity: Some(front),
            window: None,
        };
        call(&a.shell, &front).unwrap();
        let sent = call(&a.shell, &HandoffSend { target: None }).unwrap();
        let SendOutcome::Offered { target, .. } = sent else {
            panic!("{sent:?}");
        };
        assert_eq!(target.stage, Stage::File, "the app is not there");
        let start = b.started.recv_timeout(WAIT).unwrap();
        assert_eq!(start.app, opens);
        assert!(start.uri.unwrap().ends_with(name));
        // only what no app here opens is announced as a file that came
        let said = came.recv_timeout(Duration::from_millis(500));
        assert_eq!(said.is_ok(), opens == "files", "{name}");
    }
}

#[test]
fn a_no_in_the_system_dialog_keeps_everything_out() {
    let (port_a, port_b) = (free_port(), free_port());
    let b = device("meshn-b", "Desk", port_b, None);
    let a = device("meshn-a", "Phone", port_a, Some(port_b));
    let asked = system_dialog(&b, false);
    let progress_a = a.shell.subscribe::<HandoffProgress>().unwrap();
    let peer = switch_on(&a, &b);
    report_document(&a);
    pair_and_send(&a, &b, &peer);
    asked.recv_timeout(WAIT).unwrap();
    let mut seen = Vec::new();
    assert!(wait_until(WAIT, || {
        while let Ok(Some(p)) = progress_a.try_recv() {
            seen.push(p.state);
        }
        seen.contains(&OfferState::Declined)
    }));
    assert!(b.started.try_recv().is_err(), "nothing was opened");
    let inbox = b.world.subdir("inbox");
    assert_eq!(
        std::fs::read_dir(inbox).unwrap().count(),
        0,
        "nothing was stored"
    );
}

/// The model of a device: announces itself and answers with the prompt turned around; `hang` it
/// never answers (it is still loading).
fn model(d: &Device) -> Client {
    use ultar_bus::messages::llm::{Complete, Completion, LlmState, ModelClass};
    let mut loading = Vec::new();
    d.world.serve("system.llm", "llm", move |request| {
        if let Ok(ask) = request.decode::<Complete>() {
            if ask.prompt == "hang" {
                loading.push(request);
                return;
            }
            let text = ask.prompt.chars().rev().collect();
            let _ = request.reply(&Completion::of(Ok(text)));
        }
    });
    let llm = d.world.client("system.llm");
    let state = LlmState {
        ready: true,
        model: "test".into(),
        class: ModelClass::Medium,
        loading: false,
    };
    llm.publish(&state).unwrap();
    llm
}

/// A phone and a paired desk that announced its model (and has not lent it yet); the desk's id.
fn beside_a_model(tag: &str) -> (Device, Device, Client, String) {
    use ultar_bus::messages::mesh_model::Models;
    let (port_a, port_b) = (free_port(), free_port());
    let b = device(&format!("{tag}-b"), "Desk", port_b, None);
    let a = device(&format!("{tag}-a"), "Phone", port_a, Some(port_b));
    let llm = model(&b);
    let peer = switch_on(&a, &b);
    report_document(&a);
    pair_and_send(&a, &b, &peer);
    // The phone sees that the desk has a model…
    let mut lenders = Vec::new();
    assert!(wait_until(WAIT, || {
        lenders = call(&a.shell, &Models).unwrap().lenders;
        !lenders.is_empty()
    }));
    assert_eq!(lenders[0].name, "Desk");
    (a, b, llm, peer)
}

/// The desk lends its model to the phone.
fn lend(b: &Device) {
    use ultar_bus::messages::mesh::{Right, SetRights};
    let state_b = b.shell.subscribe::<MeshState>().unwrap();
    let phone = state_b.recv_timeout(WAIT).unwrap().peers[0].id.clone();
    let rights = vec![Right::Handoff, Right::Files, Right::Clipboard, Right::Model];
    let grant = SetRights {
        device: phone,
        rights,
    };
    assert_eq!(call(&b.shell, &grant).unwrap(), Done { ok: true });
}

fn think(prompt: &str) -> ultar_bus::messages::mesh_model::Think {
    ultar_bus::messages::mesh_model::Think {
        device: None,
        system: "rules".into(),
        prompt: prompt.into(),
        max_tokens: 16,
    }
}

#[test]
fn a_device_without_a_model_lets_a_paired_device_think_once_it_may() {
    let (a, b, _llm, peer) = beside_a_model("meshm");
    // …but may not use it before the desk allows it.
    assert!(!call(&a.shell, &think("abc")).unwrap().ok);
    lend(&b);
    let thought = call(&a.shell, &think("abc")).unwrap();
    assert!(thought.ok);
    assert_eq!((thought.text.as_str(), thought.by), ("cba", peer));
}

/// A model that loads there is waited for (`mesh_model::answer_time`), a device that is gone is
/// not: the answer is "no" soon after.
#[test]
fn a_lender_that_goes_away_while_it_loads_is_not_waited_for() {
    let (a, mut b, _llm, _) = beside_a_model("meshg");
    lend(&b);
    let begun = std::time::Instant::now();
    let shell = &a.shell;
    let (thought, waited) = std::thread::scope(|scope| {
        let wait = Duration::from_secs(120);
        let asked = scope.spawn(move || (shell.call(&think("hang"), wait), begun.elapsed()));
        // still loading: nothing is said
        std::thread::sleep(Duration::from_secs(4));
        assert!(!asked.is_finished());
        b.daemon.crash();
        asked.join().unwrap()
    });
    assert!(!thought.unwrap().ok);
    assert!(waited < Duration::from_secs(45), "waited {waited:?}");
}

/// A device in the local network that changes its name all the time keeps the mesh busy, not the
/// bus and the shell.
#[test]
fn a_neighbour_with_ever_new_names_does_not_flood_the_bus() {
    let port = free_port();
    let a = device("mesh-names", "Laptop", port, None);
    let states = a.shell.subscribe::<MeshState>().unwrap();
    let on = SetEnabled { enabled: true };
    assert_eq!(call(&a.shell, &on).unwrap(), Done { ok: true });
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let neighbour = secure::open(stream, &Keys::generate().unwrap(), true).unwrap();
    for n in 0..50 {
        assert!(neighbour.sender.send(&Frame::Hello {
            version: VERSION,
            name: format!("name{n}"),
            kind: "desktop".to_owned(),
            caps: Vec::new(),
            apps: Vec::new(),
            paired: None,
        }));
    }
    let (mut seen, mut last) = (0, String::new());
    assert!(wait_until(WAIT, || {
        while let Ok(Some(state)) = states.try_recv() {
            seen += 1;
            last = state.peers.first().map_or(last.clone(), |p| p.name.clone());
        }
        last == "name49"
    }));
    assert!(seen < 15, "{seen} states for 50 names");
}
