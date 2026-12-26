//! `ultar-launcher` and `ultar-mesh` together as the programs they are, two devices on one
//! machine, each with its own bus under the shipped policy (`docs/OFFEN-PLAN.md` 6.1c, 6.5b).
//! What the other tests stand in for – the launcher of `process.rs`, the mesh of the launcher's
//! tests, the cells of `job_cell.rs` – is the real program here.

#[path = "../common/mod.rs"]
mod common;
mod device;
mod jobs;
mod parting;

use device::{call, pair, Device, Setup};
use std::os::fd::AsFd;
use ultar_bus::messages::launcher::{
    FileOffer, FileOfferArm, FileTicket, OpeningWaits, ShareAdd, TakeOpening,
};
use ultar_bus::messages::mesh::{
    Activity, HandoffIncoming, HandoffProgress, HandoffSend, HandoffTargets, OfferState, SendFile,
    SendOutcome, SetActivity, Stage,
};
use ultar_bus::messages::mesh_browse::{PeerBrowse, PeerFetch};
use ultar_bus::messages::mesh_received::FileReceived;
use ultar_bus::TypedSubscription;
use ultar_svckit::testkit::{free_port, wait_until, WAIT};

const MESH: &str = "system.mesh";

/// Two paired devices on which nothing is installed yet.
fn met(tag: &str) -> (Device, Device, String) {
    let (port_a, port_b) = (free_port(), free_port());
    let b = Device::new(&format!("{tag}-b"), "Desk", port_b, &Setup::default());
    let to_b = Setup {
        peer: Some(port_b),
        ..Setup::default()
    };
    let a = Device::new(&format!("{tag}-a"), "Lap", port_a, &to_b);
    let id = pair(&a, &b, "Desk");
    (a, b, id)
}

/// Two paired devices. Their launchers know no app when the meshes start, as on a device: there
/// the image's apps are registered after the launcher, and the mesh starts with the bus.
fn two(tag: &str) -> (Device, Device, String) {
    let (a, b, id) = met(tag);
    for device in [&a, &b] {
        device.install("editor");
        device.install("files");
    }
    (a, b, id)
}

/// The person chooses `place` in the Files window of `a` and sends it to `to`.
fn send(a: &Device, place: &str, to: &str) -> SendOutcome {
    let choose = FileTicket {
        place: place.to_owned(),
        service: MESH.to_owned(),
    };
    let ticket = call(&a.files, &choose).unwrap().ticket;
    let send = SendFile {
        device: to.to_owned(),
        ticket,
    };
    call(&a.files, &send).unwrap()
}

fn arrives(b: &Device, name: &str, bytes: &[u8]) {
    let path = b.dir.join("areas/downloads").join(name);
    let whole = || std::fs::read(&path).is_ok_and(|got| got == bytes);
    assert!(wait_until(WAIT, whole), "{name}: {:?}", b.downloads());
}

#[test]
fn a_file_chosen_in_files_arrives_through_both_launchers_also_after_one_crashed() {
    let (a, mut b, desk) = two("datei");
    let bytes: Vec<u8> = (0..700_000u32).map(|n| (n % 251) as u8).collect();
    a.write("documents/bericht.pdf", &bytes);
    let incoming = b.shell.subscribe::<HandoffIncoming>().unwrap();
    let place = "files://documents/bericht.pdf";
    assert!(matches!(
        send(&a, place, &desk),
        SendOutcome::Offered { .. }
    ));
    // nothing lies there before the person said yes
    let asked = incoming.recv_timeout(WAIT).unwrap();
    assert_eq!(
        (asked.title.as_str(), asked.size),
        ("bericht.pdf", Some(700_000))
    );
    assert_eq!(b.downloads(), Vec::<String>::new());
    let yes = ultar_bus::messages::mesh::HandoffAnswer {
        offer: asked.offer,
        accept: true,
    };
    assert!(call(&b.shell, &yes).unwrap().ok);
    arrives(&b, "bericht.pdf", &bytes);
    assert_eq!(b.opened("files"), "files://downloads/bericht.pdf");
    assert_eq!(b.downloads(), ["bericht.pdf"], "no part file is left");

    // the launcher there ends hard and starts again: the next file arrives as well, beside the
    // first, and the mesh was not started anew
    b.start_launcher();
    a.write("documents/bericht.pdf", b"zweite Fassung");
    assert!(matches!(
        send(&a, place, &desk),
        SendOutcome::Offered { .. }
    ));
    b.accept(&incoming);
    arrives(&b, "bericht (2).pdf", b"zweite Fassung");
    arrives(&b, "bericht.pdf", &bytes);
}

/// The other device `desk` can be offered what is open here.
fn offers(a: &Device, desk: &str) -> HandoffSend {
    // this device hears that the other one has the app now, over the channel that stands
    assert!(wait_until(WAIT, || {
        let known = call(&a.shell, &HandoffTargets).unwrap().targets;
        known
            .iter()
            .any(|t| t.device == desk && t.stage == Stage::State)
    }));
    HandoffSend {
        target: Some(desk.to_owned()),
    }
}

/// The person of `a` writes a letter in the editor and goes on with it on `desk`, where the
/// person says yes; the address the letter has here.
fn goes_on(a: &Device, b: &Device, desk: &str) -> String {
    let letter = a.write("documents/brief.txt", b"Liebe Leserin,\nzweite Zeile\n");
    let uri = "files://documents/brief.txt#line=2".to_owned();
    a.start("editor", Some(&uri));
    assert_eq!(a.opened("editor"), uri);
    // the editor shows it: offers the open file and reports it
    let open = std::fs::File::open(&letter).unwrap();
    let offer = FileOffer {
        service: MESH.to_owned(),
        draft: None,
        place: None,
    };
    let offered = a.editor.call_with_fds(&offer, &[open.as_fd()], WAIT);
    let report = SetActivity {
        activity: Some(Activity {
            app: "editor".into(),
            title: "brief.txt".into(),
            uri: Some(uri.clone()),
            file: Some(offered.unwrap().0.offer),
        }),
        window: Some(1),
    };
    assert!(call(&a.editor, &report).unwrap().ok);
    let incoming = b.shell.subscribe::<HandoffIncoming>().unwrap();
    let over = offers(a, desk);
    // without the person's gesture the launcher hands nothing over
    assert_eq!(call(&a.shell, &over).unwrap(), SendOutcome::NoActivity);
    call(&a.shell, &FileOfferArm).unwrap();
    let SendOutcome::Offered { target, .. } = call(&a.shell, &over).unwrap() else {
        panic!("not offered");
    };
    assert_eq!((target.device.as_str(), target.stage), (desk, Stage::State));
    let asked = b.accept(&incoming);
    assert_eq!(
        (asked.app.as_str(), asked.title.as_str()),
        ("editor", "brief.txt")
    );
    uri
}

/// What this device hears of a hand-over in the end.
fn ends(progress: &TypedSubscription<HandoffProgress>) -> OfferState {
    loop {
        let state = progress.recv_timeout(WAIT).unwrap().state;
        if matches!(state, OfferState::Opened | OfferState::Failed) {
            return state;
        }
    }
}

#[test]
fn the_document_open_in_the_editor_goes_on_in_the_editor_of_the_other_device() {
    let (a, b, desk) = two("weiter");
    let progress = a.shell.subscribe::<HandoffProgress>().unwrap();
    goes_on(&a, &b, &desk);
    assert_eq!(b.opened("editor"), "files://downloads/brief.txt#line=2");
    arrives(&b, "brief.txt", b"Liebe Leserin,\nzweite Zeile\n");
    assert_eq!(ends(&progress), OfferState::Opened);
}

/// OFFEN-PLAN 2.7: until 2026-12-24 a hand-over to an app that runs there ended as "failed" here.
#[test]
fn what_is_handed_over_opens_also_in_an_app_that_runs_there_already() {
    let (a, b, desk) = met("laeuft");
    // as the editor's and the browser's manifests say it
    let window = "schemes = [\"files\"]\nmulti_window = true\nextra_process = true\n";
    let tab = "schemes = [\"https\"]\nmulti_window = true\nrunning = true\n";
    for device in [&a, &b] {
        device.install_with("editor", window);
        device.install_with("browser", tab);
    }
    let progress = a.shell.subscribe::<HandoffProgress>().unwrap();
    b.start("editor", None);
    b.start("browser", None);
    // the editor there gets another window
    goes_on(&a, &b, &desk);
    assert_eq!(b.opened("editor"), "files://downloads/brief.txt#line=2");
    assert_eq!(ends(&progress), OfferState::Opened);
    // the browser there keeps its one process and fetches the page
    let page = "https://example.org/seite?a=1";
    let shows = |uri: Option<&str>| SetActivity {
        activity: Some(Activity {
            app: "browser".into(),
            title: "Seite".into(),
            uri: uri.map(str::to_owned),
            file: None,
        }),
        window: Some(1),
    };
    assert!(call(&a.browser, &shows(Some(page))).unwrap().ok);
    // the person has it in front now
    assert!(call(&a.shell, &shows(None)).unwrap().ok);
    let waits = b.browser.subscribe::<OpeningWaits>().unwrap();
    let incoming = b.shell.subscribe::<HandoffIncoming>().unwrap();
    let sent = call(&a.shell, &offers(&a, &desk)).unwrap();
    assert!(matches!(sent, SendOutcome::Offered { .. }), "{sent:?}");
    assert_eq!(b.accept(&incoming).app, "browser");
    assert_eq!(waits.recv_timeout(WAIT).unwrap().app, "browser");
    let taken = call(&b.browser, &TakeOpening {}).unwrap();
    assert_eq!(taken.uri.as_deref(), Some(page));
    assert_eq!(ends(&progress), OfferState::Opened);
}

/// A file of the other device, double-clicked in Files: it is fetched and opens in its app, and
/// what no app opens is shown in Files. Before, a second window of Files came up behind the first
/// one for every file (two installed devices, 25.12.2026).
#[test]
fn a_file_of_the_other_device_opens_in_its_app() {
    let (a, b, desk) = two("holen");
    std::fs::create_dir(b.dir.join("areas/documents/Reise")).unwrap();
    b.write("documents/Reise/plan.txt", b"Zug um 7 Uhr\n");
    b.write("documents/Reise/karte.bin", b"\x00\x01");
    let lap = b.peer(|p| p.paired).id;
    let share = ShareAdd {
        place: "files://documents/Reise".into(),
        target: format!("mesh:{lap}"),
    };
    call(&b.files, &share).unwrap();
    let came = a.shell.subscribe::<FileReceived>().unwrap();
    for (name, bytes, app) in [
        ("plan.txt", &b"Zug um 7 Uhr\n"[..], "editor"),
        ("karte.bin", &b"\x00\x01"[..], "files"),
    ] {
        let ask = PeerFetch {
            device: desk.clone(),
            path: vec!["Reise".into(), name.into()],
            activation_token: None,
        };
        assert!(call(&a.files, &ask).unwrap().asked);
        assert_eq!(a.opened(app), format!("files://downloads/{name}"));
        arrives(&a, name, bytes);
        // the notice with "Open" only for what no app opened
        let said = came.recv_timeout(std::time::Duration::from_millis(500));
        assert_eq!(said.is_ok(), app == "files", "{name}");
    }
    let look = PeerBrowse {
        device: desk,
        path: vec!["Reise".into()],
    };
    let shown = call(&a.files, &look).unwrap();
    assert!(shown.ok && shown.listing.items.len() == 2, "{shown:?}");
}
