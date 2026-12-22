//! Files between two devices that end differently (`docs/OFFEN-PLAN.md` 6.11): a received
//! file opens at the sender's place, a part file left by a mesh that ended goes at its next
//! start, a large file is hashed off the service loop.
mod common;
mod gate_world;

use gate_world::*;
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
