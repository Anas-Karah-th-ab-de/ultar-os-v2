//! Files between two devices when the mesh reaches no folder of the person
//! (`docs/OFFEN-PLAN.md` 6.1): on each device a real broker with the launcher's real
//! hand-over code behind it. The launcher opens the one file that is sent – the one the
//! person chose in the Files window, against a ticket – and makes the one that is
//! received; the mesh gets open descriptors over the bus and nothing else.
mod common;

use common::World;
use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::filepick::{split_request, Choice, Picked, Purpose};
use ultar_bus::messages::launcher::{FileOfferArm, FileTicket, Pick};
use ultar_bus::messages::mesh::{Activity, DeviceKind, HandoffProgress, OfferState, SendOutcome};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_launcher::handover::{Handover, PART_PREFIX};
use ultar_mesh::file_gate::{FileGate, LauncherGate};
use ultar_mesh::inbox::ChosenFolder;
use ultar_mesh::node::Effect;

const PHONE: (DeviceKind, &[&str]) = (DeviceKind::Phone, &[]);
const PC: (DeviceKind, &[&str]) = (DeviceKind::Desktop, &[]);
const PASS: &str =
    "pass_fd  = [\"launcher.file_send\", \"launcher.file_receive\", \"launcher.pick\"]";

/// Makes the link `at` → `target` for a test that checks links are refused. Where the
/// file system forbids links (the device's volatile tree gives `EPERM`), the test does
/// not pass silently: it stops with „NICHT GEPRÜFT“ and says how to run it on a tree
/// that allows links (`TMPDIR` on the data disk; `docs/OFFEN-PLAN.md` 6.1b).
fn link(target: &std::path::Path, at: &std::path::Path) {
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
struct Launcher {
    dir: PathBuf,
    areas: PathBuf,
    gate: Arc<dyn FileGate>,
    /// The folder the person chose for received files (Settings › Mesh).
    inbox: Arc<ChosenFolder>,
    /// The Files window: the one that says what the person chose.
    files: Client,
    /// An app without a file area, and the shell.
    editor: Client,
    shell: Client,
    /// The requests the picker was started with.
    started: Arc<Mutex<Vec<String>>>,
    _service: Client,
    broker: Option<Broker>,
}

/// The bus policy of the gate tests: the launcher (with `pass` for its descriptor rights), the
/// mesh, the Files window, the editor and the shell.
fn gate_policy(pass: &str) -> String {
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

fn launcher(tag: &str, pass: &str) -> Launcher {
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
                follower.picked(&picked);
            }
        });
    }
    let started: Arc<Mutex<Vec<String>>> = Arc::default();
    let requests = Arc::clone(&started);
    std::thread::spawn(move || {
        endpoint.run(|request| {
            handover.answer(request, &|uri| {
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

    /// The editor asks for a file and the person chooses `below_areas` in the picker (this
    /// test is the Files window): the open file the editor gets.
    fn picked(&self, below_areas: &str) -> File {
        let wait = Duration::from_secs(10);
        let before = self.started.lock().unwrap().len();
        let (editor, call) = (
            self.editor.clone(),
            Pick {
                purpose: Purpose::File,
                start: String::new(),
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
        };
        self.files.publish(&answer).unwrap();
        let (_, mut fds) = asking.join().unwrap().unwrap();
        File::from(fds.remove(0))
    }

    /// The person asks to hand over what is in front (the shell's gesture).
    fn arm(&self) {
        let wait = Duration::from_secs(5);
        self.shell.call(&FileOfferArm, wait).unwrap();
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
fn a_received_file_lies_in_the_folder_the_person_chose() {
    let (phone, pc) = (launcher("in-a", PASS), launcher("in-b", PASS));
    let mut w = meshed("gate-in", &phone, &pc);
    phone.write("documents/plan.txt", b"plan");
    std::fs::create_dir(pc.areas.join("documents/Vom Telefon")).unwrap();
    assert!(pc.inbox.set("files://documents/Vom%20Telefon/"));
    assert!(offered(&mut w, &phone, "/areas/documents/plan.txt"));
    let offer = incoming(&w.take(1));
    let (ok, effects) = w.nodes[1].answer(offer, true, w.now);
    assert!(ok);
    w.run(1, effects);
    let uri = w.take(1).into_iter().find_map(|e| match e {
        Effect::Open { uri, .. } => uri,
        _ => None,
    });
    assert_eq!(
        uri.as_deref(),
        Some("files://documents/Vom%20Telefon/plan.txt")
    );
    let arrived = pc.areas.join("documents/Vom Telefon/plan.txt");
    assert_eq!(std::fs::read(arrived).unwrap(), b"plan");
    // nothing in the downloads, no part file left there
    assert!(pc.downloads().is_empty());
}

#[test]
fn what_is_no_file_of_the_persons_areas_is_not_sent() {
    let (phone, pc) = (launcher("no-a", PASS), launcher("no-b", PASS));
    let mut w = meshed("gate-no", &phone, &pc);
    phone.write("documents/notes.txt", b"n");
    // inside the mesh's own shared folder – which no longer counts
    let outside = w.file("secret.txt", b"secret");
    let documents = phone.areas.join("documents");
    link(std::path::Path::new(&outside), &documents.join("link.txt"));
    link(&w.dir, &documents.join("away"));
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

/// What an app reports while it shows `title`, with `file` as the activity's file.
fn shown(title: &str, file: &str) -> Activity {
    Activity {
        app: "editor".into(),
        title: title.into(),
        uri: None,
        file: Some(file.into()),
    }
}

#[test]
fn the_file_open_in_an_app_goes_with_its_activity_when_the_person_hands_over() {
    let (phone, pc) = (launcher("hand-a", PASS), launcher("hand-b", PASS));
    let mut w = meshed("gate-hand", &phone, &pc);
    let content: Vec<u8> = (0..60_000u32).map(|i| (i % 241) as u8).collect();
    phone.write("documents/report.txt", &content);
    phone.write("documents/other.txt", b"not chosen");
    // the editor on the phone has the file the person chose in the picker, and offers
    // exactly that file: by its descriptor, it names no place
    let open = phone.picked("documents/report.txt");
    let offer = ultar_pick::offer(&phone.editor, &open).unwrap();
    w.nodes[0].set_activity(Some(shown("report.txt", &offer)));
    // the person has not asked to hand over: the mesh gets nothing
    let (outcome, _) = w.nodes[0].send(None, w.now);
    assert_eq!(outcome, SendOutcome::NoActivity);
    assert!(w.take(1).is_empty());
    // the gesture: the activity goes, with the file
    phone.arm();
    let (outcome, effects) = w.nodes[0].send(None, w.now);
    assert!(
        matches!(outcome, SendOutcome::Offered { .. }),
        "{outcome:?}"
    );
    w.run(0, effects);
    let offered = incoming(&w.take(1));
    assert!(pc.downloads().is_empty(), "nothing before the yes");
    let (ok, effects) = w.nodes[1].answer(offered, true, w.now);
    assert!(ok);
    w.run(1, effects);
    let opened = w.take(1).into_iter().find_map(|e| match e {
        Effect::Open { uri, .. } => Some(uri),
        _ => None,
    });
    assert_eq!(
        opened.unwrap().as_deref(),
        Some("files://downloads/report.txt")
    );
    let arrived = pc.areas.join("downloads/report.txt");
    assert_eq!(std::fs::read(arrived).unwrap(), content);
    // one gesture, one file: the mesh cannot fetch it again by itself
    let (outcome, _) = w.nodes[0].send(None, w.now);
    assert_eq!(outcome, SendOutcome::NoActivity);
}

#[test]
fn an_app_gets_no_offer_for_a_file_it_was_not_handed() {
    let (phone, pc) = (launcher("stray-a", PASS), launcher("stray-b", PASS));
    let mut w = meshed("gate-stray", &phone, &pc);
    phone.write("documents/report.txt", b"chosen");
    let other = phone.write("documents/other.txt", b"not chosen");
    let outside = w.file("secret.txt", b"secret");
    let _open = phone.picked("documents/report.txt");
    // whatever else the app has open – a file of the areas nobody chose for it, a file
    // outside, a folder, a device – is no offer
    for stranger in [
        other.to_str().unwrap(),
        outside.as_str(),
        phone.areas.join("documents").to_str().unwrap(),
        "/dev/null",
    ] {
        let open = File::open(stranger).unwrap();
        assert!(
            ultar_pick::offer(&phone.editor, &open).is_none(),
            "{stranger}"
        );
    }
    // and naming a place, or making an id up, sends nothing even when the person asks
    for file in [
        "/areas/documents/other.txt",
        "files://documents/report.txt",
        "0123456789abcdef0123456789abcdef",
    ] {
        w.nodes[0].set_activity(Some(shown("x", file)));
        phone.arm();
        let (outcome, _) = w.nodes[0].send(None, w.now);
        assert_eq!(outcome, SendOutcome::NoActivity, "{file}");
    }
    assert!(w.take(1).is_empty(), "nothing was offered");
}

/// The place in the file (`#line=…`) goes with a file the launcher keeps: the same app on
/// the other device opens the received copy at that line (`OFFEN-PLAN.md` 6.11).
#[test]
fn a_handed_over_file_opens_at_the_same_line_on_the_other_device() {
    let (phone, pc) = (launcher("line-a", PASS), launcher("line-b", PASS));
    let mut w = World::new("gate-line", &[PHONE, (DeviceKind::Desktop, &["editor"])]);
    w.link(0, 1);
    w.pair(0, 1, None);
    w.take(0);
    w.take(1);
    w.nodes[0].set_file_gate(Some(Arc::clone(&phone.gate)));
    w.nodes[1].set_file_gate(Some(Arc::clone(&pc.gate)));
    phone.write("documents/report.txt", b"one\ntwo\nthree\n");
    let open = phone.picked("documents/report.txt");
    let offer = ultar_pick::offer(&phone.editor, &open).unwrap();
    let mut activity = shown("report.txt", &offer);
    activity.uri = Some("files://documents/report.txt#line=3".into());
    w.nodes[0].set_activity(Some(activity));
    phone.arm();
    let (outcome, effects) = w.nodes[0].send(None, w.now);
    assert!(
        matches!(outcome, SendOutcome::Offered { .. }),
        "{outcome:?}"
    );
    w.run(0, effects);
    let offered = incoming(&w.take(1));
    let (_, effects) = w.nodes[1].answer(offered, true, w.now);
    w.run(1, effects);
    let opened = w.take(1).into_iter().find_map(|e| match e {
        Effect::Open { app, uri, .. } => Some((app, uri)),
        _ => None,
    });
    let (app, uri) = opened.unwrap();
    assert_eq!(app, "editor");
    assert_eq!(uri.as_deref(), Some("files://downloads/report.txt#line=3"));
}

/// A mesh that ends while receiving leaves the hidden part file in the downloads; the
/// next start of the mesh removes it at once (`OFFEN-PLAN.md` 6.11).
#[test]
fn a_part_file_left_by_a_mesh_that_ended_goes_when_it_starts_again() {
    let (phone, pc) = (launcher("left-a", PASS), launcher("left-b", PASS));
    let mut w = meshed("gate-left", &phone, &pc);
    phone.write("documents/notes.txt", &[7u8; 200_000]);
    assert!(offered(&mut w, &phone, "/areas/documents/notes.txt"));
    let offer = incoming(&w.take(1));
    w.cut = Some((0, 1));
    let (_, effects) = w.nodes[1].answer(offer, true, w.now);
    w.run(1, effects);
    let downloads = pc.downloads();
    assert_eq!(downloads.len(), 1);
    assert!(downloads[0].starts_with(PART_PREFIX));
    // the receiving mesh dies: nothing tells the launcher
    std::mem::forget(w.nodes.remove(1));
    assert_eq!(pc.downloads().len(), 1, "left behind");
    // started again, the mesh asks the launcher to drop what it left
    assert!(pc.gate.abandon_all());
    assert!(pc.downloads().is_empty());
}

/// A large file is hashed in a thread, not in the service loop: the offer leaves once
/// the hash is known (the regular tick), and the file arrives whole (`OFFEN-PLAN.md` 6.11).
#[test]
fn a_large_file_is_hashed_off_the_service_loop() {
    let (phone, pc) = (launcher("hash-a", PASS), launcher("hash-b", PASS));
    let mut w = meshed("gate-hash", &phone, &pc);
    let content: Vec<u8> = (0..3_000_000u32).map(|i| (i % 253) as u8).collect();
    phone.write("documents/big.bin", &content);
    w.nodes[0].set_hash_at_once(64 * 1024);
    let ticket = phone
        .chosen("/areas/documents/big.bin", "system.mesh")
        .unwrap();
    let peer = w.id(1);
    let (outcome, effects) = w.nodes[0].send_file(&peer, &ticket, w.now);
    assert!(
        matches!(outcome, SendOutcome::Offered { .. }),
        "{outcome:?}"
    );
    // nothing goes out yet: the hash is not known
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::Send(..))),
        "{effects:?}"
    );
    w.run(0, effects);
    assert!(w.take(1).is_empty());
    let deadline = Instant::now() + Duration::from_secs(30);
    let offer = loop {
        let effects = w.nodes[0].tick(w.now);
        w.run(0, effects);
        let got = w.take(1);
        if let Some(offer) = got.iter().find_map(|e| match e {
            Effect::Incoming(i) => Some(i.offer),
            _ => None,
        }) {
            break offer;
        }
        assert!(Instant::now() < deadline, "never offered");
        std::thread::sleep(Duration::from_millis(10));
    };
    let (_, effects) = w.nodes[1].answer(offer, true, w.now);
    w.run(1, effects);
    assert_eq!(pc.downloads(), vec!["big.bin"]);
    let arrived = pc.areas.join("downloads/big.bin");
    assert_eq!(std::fs::read(arrived).unwrap(), content);
    // taken back while hashing: the thread stops and nothing is ever offered
    let ticket = phone
        .chosen("/areas/documents/big.bin", "system.mesh")
        .unwrap();
    let (outcome, _) = w.nodes[0].send_file(&peer, &ticket, w.now);
    let SendOutcome::Offered { offer, .. } = outcome else {
        panic!("{outcome:?}");
    };
    let effects = w.nodes[0].cancel_outgoing(offer);
    w.run(0, effects);
    std::thread::sleep(Duration::from_millis(200));
    let effects = w.nodes[0].tick(w.now);
    w.run(0, effects);
    assert!(
        !w.take(1).iter().any(|e| matches!(e, Effect::Incoming(_))),
        "a cancelled offer is not sent"
    );
}
