//! Files between two devices when the mesh reaches no folder of the person
//! (`docs/OFFEN-PLAN.md` 6.1): on each device a real broker with the launcher's real
//! hand-over code behind it. The launcher opens the one file that is sent – the one the
//! person chose in the Files window, against a ticket – and makes the one that is
//! received; the mesh gets open descriptors over the bus and nothing else.
mod common;

use common::World;
use std::path::PathBuf;
use std::sync::Arc;
use ultar_bus::messages::launcher::FileTicket;
use ultar_bus::messages::mesh::{Activity, DeviceKind, HandoffProgress, OfferState, SendOutcome};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_launcher::handover::{Handover, PART_PREFIX};
use ultar_mesh::file_gate::{FileGate, LauncherGate};
use ultar_mesh::node::Effect;

const PHONE: (DeviceKind, &[&str]) = (DeviceKind::Phone, &[]);
const PC: (DeviceKind, &[&str]) = (DeviceKind::Desktop, &[]);
const PASS: &str = "pass_fd  = [\"launcher.file_send\", \"launcher.file_receive\"]";

/// The launcher's side of one device: the person's areas, the broker, and the mesh's
/// way to the launcher.
struct Launcher {
    dir: PathBuf,
    areas: PathBuf,
    gate: Arc<dyn FileGate>,
    /// The Files window: the one that says what the person chose to send.
    files: Client,
    _service: Client,
    broker: Option<Broker>,
}

fn launcher(tag: &str, pass: &str) -> Launcher {
    let dir = std::env::temp_dir().join(format!("mesh-gate-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let areas = dir.join("areas");
    for area in ["documents", "downloads"] {
        std::fs::create_dir_all(areas.join(area)).unwrap();
    }
    let policy = format!(
        r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
{pass}

[[rule]]
identity = "system.mesh"
call     = ["launcher.file_send", "launcher.file_receive", "launcher.file_keep"]

[[rule]]
identity = "app.files"
call     = ["launcher.file_ticket"]
"#
    );
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(&policy).unwrap())
        .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
        .listen(&dir.join("mesh.sock"), fixed("system.mesh"))
        .listen(&dir.join("files.sock"), fixed("app.files"))
        .start()
        .unwrap();
    let connect =
        |socket: &str| Client::connect(&dir.join(socket), ClientOptions::named("gate")).unwrap();
    let service = connect("launcher.sock");
    let endpoint = service.register("launcher").unwrap();
    let handover = Handover::new(Some(areas.clone()), None);
    std::thread::spawn(move || endpoint.run(|request| handover.answer(request, &|_| false)));
    Launcher {
        gate: Arc::new(LauncherGate::new(connect("mesh.sock"))),
        files: connect("files.sock"),
        dir,
        areas,
        _service: service,
        broker: Some(broker),
    }
}

impl Launcher {
    fn write(&self, below_areas: &str, content: &[u8]) -> PathBuf {
        let path = self.areas.join(below_areas);
        std::fs::write(&path, content).unwrap();
        path
    }

    /// The person chose `place` in the Files window to be sent by `service`: the ticket,
    /// or nothing when the launcher refuses.
    fn chosen(&self, place: &str, service: &str) -> Option<String> {
        let call = FileTicket {
            place: place.to_owned(),
            service: service.to_owned(),
        };
        let wait = std::time::Duration::from_secs(5);
        self.files.call(&call, wait).ok().map(|t| t.ticket)
    }

    fn downloads(&self) -> Vec<String> {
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
fn meshed(tag: &str, phone: &Launcher, pc: &Launcher) -> World {
    let mut w = World::new(tag, &[PHONE, PC]);
    w.link(0, 1);
    w.pair(0, 1, None);
    w.take(0);
    w.take(1);
    w.nodes[0].set_file_gate(Some(Arc::clone(&phone.gate)));
    w.nodes[1].set_file_gate(Some(Arc::clone(&pc.gate)));
    w
}

/// The mesh of device 0 sends what `file` names (a ticket – or anything else).
fn sent(w: &mut World, file: &str) -> bool {
    let peer = w.id(1);
    let (outcome, effects) = w.nodes[0].send_file(&peer, file, w.now);
    w.run(0, effects);
    matches!(outcome, SendOutcome::Offered { .. })
}

/// The person chooses `place` in the Files window of `phone`, and it is sent.
fn offered(w: &mut World, phone: &Launcher, place: &str) -> bool {
    let ticket = phone.chosen(place, "system.mesh");
    ticket.is_some_and(|ticket| sent(w, &ticket))
}

fn incoming(effects: &[Effect]) -> u64 {
    let offer = effects.iter().find_map(|e| match e {
        Effect::Incoming(i) => Some(i.offer),
        _ => None,
    });
    offer.unwrap()
}

fn states(effects: &[Effect]) -> Vec<OfferState> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Progress(HandoffProgress { state, .. }) => Some(*state),
            _ => None,
        })
        .collect()
}

#[test]
fn a_file_goes_from_one_persons_areas_into_the_others_downloads() {
    let (phone, pc) = (launcher("ok-a", PASS), launcher("ok-b", PASS));
    let mut w = meshed("gate-ok", &phone, &pc);
    let content: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    let source = phone.write("documents/notes.txt", &content);
    let older = pc.write("downloads/notes.txt", b"older");
    assert!(offered(&mut w, &phone, "/areas/documents/notes.txt"));
    // asked on the receiver; before the answer nothing is made
    let offer = incoming(&w.take(1));
    assert_eq!(pc.downloads(), vec!["notes.txt"]);
    let (ok, effects) = w.nodes[1].answer(offer, true, w.now);
    assert!(ok);
    w.run(1, effects);
    let opened = w.take(1).into_iter().find_map(|e| match e {
        Effect::Open { offer, app, uri } => Some((offer, app, uri)),
        _ => None,
    });
    let (offer, app, uri) = opened.unwrap();
    assert_eq!(app, "");
    assert_eq!(
        uri.as_deref(),
        Some("files://downloads/notes%20%282%29.txt")
    );
    // whole, under a free name, nothing replaced, no part file left
    assert_eq!(pc.downloads(), vec!["notes (2).txt", "notes.txt"]);
    let arrived = pc.areas.join("downloads/notes (2).txt");
    assert_eq!(std::fs::read(arrived).unwrap(), content);
    assert_eq!(std::fs::read(older).unwrap(), b"older");
    assert_eq!(std::fs::read(source).unwrap(), content);
    // the mesh itself wrote nowhere
    assert!(!w.dir.join("inbox1").exists());
    let effects = w.nodes[1].opened(offer, true);
    w.run(1, effects);
    assert!(states(&w.take(0)).contains(&OfferState::Opened));
}

#[test]
fn what_is_no_file_of_the_persons_areas_is_not_sent() {
    let (phone, pc) = (launcher("no-a", PASS), launcher("no-b", PASS));
    let mut w = meshed("gate-no", &phone, &pc);
    phone.write("documents/notes.txt", b"n");
    // inside the mesh's own shared folder – which no longer counts
    let outside = w.file("secret.txt", b"secret");
    let documents = phone.areas.join("documents");
    std::os::unix::fs::symlink(&outside, documents.join("link.txt")).unwrap();
    std::os::unix::fs::symlink(&w.dir, documents.join("away")).unwrap();
    for place in [
        outside.as_str(),
        "/areas/documents/link.txt",
        "/areas/documents/away/secret.txt",
        "/areas/documents",
        "/areas/documents/../../secret.txt",
        "/etc/passwd",
    ] {
        assert!(!offered(&mut w, &phone, place), "{place}");
    }
    assert!(w.take(1).is_empty(), "nothing was offered");
    assert!(offered(&mut w, &phone, "files://documents/notes.txt"));
}

#[test]
fn the_mesh_sends_nothing_the_person_did_not_choose() {
    let (phone, pc) = (launcher("choice-a", PASS), launcher("choice-b", PASS));
    let mut w = meshed("gate-choice", &phone, &pc);
    let host = phone.write("documents/notes.txt", b"n");
    // the mesh names a place itself: no place is a ticket
    for place in [
        "/areas/documents/notes.txt",
        "files://documents/notes.txt",
        host.to_str().unwrap(),
        "",
        "0123456789abcdef0123456789abcdef",
    ] {
        assert!(!sent(&mut w, place), "{place}");
    }
    // an app reports a file as its activity: handing the activity over sends no file
    let activity = Activity {
        app: "files".into(),
        title: "notes".into(),
        uri: Some("files://documents/notes.txt".into()),
        file: Some("/areas/documents/notes.txt".into()),
    };
    w.nodes[0].set_activity(Some(activity));
    let (outcome, _) = w.nodes[0].send(None, w.now);
    assert_eq!(outcome, SendOutcome::NoActivity);
    // a ticket made for another service is not the mesh's
    let other = phone
        .chosen("/areas/documents/notes.txt", "app.files")
        .unwrap();
    assert!(!sent(&mut w, &other));
    assert!(w.take(1).is_empty(), "nothing was offered");
    // the person's choice is sent - once
    let ticket = phone
        .chosen("/areas/documents/notes.txt", "system.mesh")
        .unwrap();
    assert!(sent(&mut w, &ticket));
    assert_eq!(w.take(1).len(), 1);
    assert!(!sent(&mut w, &ticket), "a ticket is good once");
}

#[test]
fn without_the_bus_right_nothing_is_sent_and_nothing_arrives() {
    // the sender's launcher may not hand descriptors over
    let (phone, pc) = (launcher("deny-a", ""), launcher("deny-b", PASS));
    let mut w = meshed("gate-deny-send", &phone, &pc);
    phone.write("documents/notes.txt", b"n");
    assert!(!offered(&mut w, &phone, "/areas/documents/notes.txt"));
    // the receiver's launcher may not: the accepted offer fails, no file shows
    let (phone, pc) = (launcher("deny-c", PASS), launcher("deny-d", ""));
    let mut w = meshed("gate-deny-receive", &phone, &pc);
    phone.write("documents/notes.txt", b"n");
    assert!(offered(&mut w, &phone, "/areas/documents/notes.txt"));
    let offer = incoming(&w.take(1));
    let (_, effects) = w.nodes[1].answer(offer, true, w.now);
    w.run(1, effects);
    assert!(states(&w.take(1)).contains(&OfferState::Failed));
    let visible = |name: &String| !name.starts_with(PART_PREFIX);
    assert_eq!(pc.downloads().iter().filter(|n| visible(n)).count(), 0);
}

#[test]
fn a_declined_or_broken_transfer_leaves_nothing_in_the_downloads() {
    let (phone, pc) = (launcher("end-a", PASS), launcher("end-b", PASS));
    let mut w = meshed("gate-end", &phone, &pc);
    phone.write("documents/notes.txt", &[7u8; 200_000]);
    assert!(offered(&mut w, &phone, "/areas/documents/notes.txt"));
    let offer = incoming(&w.take(1));
    let (_, effects) = w.nodes[1].answer(offer, false, w.now);
    w.run(1, effects);
    assert!(pc.downloads().is_empty(), "declined");
    // accepted, then the sender is gone before a piece arrived
    assert!(offered(&mut w, &phone, "/areas/documents/notes.txt"));
    let offer = incoming(&w.take(1));
    w.cut = Some((0, 1));
    let (_, effects) = w.nodes[1].answer(offer, true, w.now);
    w.run(1, effects);
    assert_eq!(pc.downloads().len(), 1, "the hidden part file");
    let gone = w.id(0);
    let effects = w.nodes[1].link_down(&gone);
    w.run(1, effects);
    assert!(pc.downloads().is_empty(), "broken");
}
