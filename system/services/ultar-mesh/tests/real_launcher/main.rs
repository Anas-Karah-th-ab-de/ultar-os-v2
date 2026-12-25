//! `ultar-launcher` and `ultar-mesh` together as the programs they are, two devices on one
//! machine, each with its own bus under the shipped policy (`docs/OFFEN-PLAN.md` 6.1c, 6.5b).
//! What the other tests stand in for – the launcher of `process.rs`, the mesh of the launcher's
//! tests, the cells of `job_cell.rs` – is the real program here.

#[path = "../common/mod.rs"]
mod common;
mod device;
mod jobs;

use device::{call, pair, Device, Setup};
use std::os::fd::AsFd;
use ultar_bus::messages::launcher::{FileOffer, FileOfferArm, FileTicket, Role, Start};
use ultar_bus::messages::mesh::{
    Activity, HandoffIncoming, HandoffProgress, HandoffSend, HandoffTargets, OfferState, SendFile,
    SendOutcome, SetActivity, Stage,
};
use ultar_svckit::testkit::{free_port, wait_until, WAIT};

const MESH: &str = "system.mesh";

/// Two paired devices. Their launchers know no app when the meshes start, as on a device: there
/// the image's apps are registered after the launcher, and the mesh starts with the bus.
fn two(tag: &str) -> (Device, Device, String) {
    let (port_a, port_b) = (free_port(), free_port());
    let b = Device::new(&format!("{tag}-b"), "Desk", port_b, &Setup::default());
    let to_b = Setup {
        peer: Some(port_b),
        ..Setup::default()
    };
    let a = Device::new(&format!("{tag}-a"), "Lap", port_a, &to_b);
    let id = pair(&a, &b, "Desk");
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
    b.opened("files", "files://downloads/bericht.pdf");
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

/// The editor of `a` shows the file at `path` (`uri`): it offers the open file and reports it.
fn shows(a: &Device, path: &std::path::Path, uri: &str) {
    let open = std::fs::File::open(path).unwrap();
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
            uri: Some(uri.to_owned()),
            file: Some(offered.unwrap().0.offer),
        }),
        window: Some(1),
    };
    assert!(call(&a.editor, &report).unwrap().ok);
}

/// The person of `a` opens the file in the editor.
fn open_in_editor(a: &Device, uri: &str) {
    let start = Start {
        app: "editor".into(),
        role: Role::Ui,
        activation_token: None,
        uri: Some(uri.to_owned()),
        new_window: false,
    };
    assert!(call(&a.shell, &start).unwrap().opened);
    a.opened("editor", uri);
}

#[test]
fn the_document_open_in_the_editor_goes_on_in_the_editor_of_the_other_device() {
    let (a, b, desk) = two("weiter");
    let letter = a.write("documents/brief.txt", b"Liebe Leserin,\nzweite Zeile\n");
    let uri = "files://documents/brief.txt#line=2";
    open_in_editor(&a, uri);
    shows(&a, &letter, uri);
    let incoming = b.shell.subscribe::<HandoffIncoming>().unwrap();
    let progress = a.shell.subscribe::<HandoffProgress>().unwrap();
    let over = HandoffSend {
        target: Some(desk.clone()),
    };
    // this device hears that the other one has the editor now, over the channel that stands
    assert!(wait_until(WAIT, || {
        let known = call(&a.shell, &HandoffTargets).unwrap().targets;
        known
            .iter()
            .any(|t| t.device == desk && t.stage == Stage::State)
    }));
    // without the person's gesture the launcher hands nothing over
    assert_eq!(call(&a.shell, &over).unwrap(), SendOutcome::NoActivity);
    // the second time the editor there runs already: the letter opens in a further window of it
    // and this device hears "opened" as well (before 2.7: "failed", although the file had arrived)
    let second = ("brief (2).txt", "brief%20%282%29.txt");
    for (name, in_uri) in [("brief.txt", "brief.txt"), second] {
        call(&a.shell, &FileOfferArm).unwrap();
        let SendOutcome::Offered { target, .. } = call(&a.shell, &over).unwrap() else {
            panic!("not offered");
        };
        assert_eq!((&target.device, target.stage), (&desk, Stage::State));
        let asked = b.accept(&incoming);
        assert_eq!(
            (asked.app.as_str(), asked.title.as_str()),
            ("editor", "brief.txt")
        );
        b.opened("editor", &format!("files://downloads/{in_uri}#line=2"));
        arrives(&b, name, b"Liebe Leserin,\nzweite Zeile\n");
        let mut end = None;
        assert!(wait_until(WAIT, || {
            let said = progress.try_recv().ok().flatten().map(|p| p.state);
            end = said.filter(|s| !matches!(s, OfferState::Asked | OfferState::Accepted));
            end.is_some()
        }));
        assert_eq!(end, Some(OfferState::Opened), "{name}");
    }
}
