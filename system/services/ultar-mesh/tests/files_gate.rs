//! Files between two devices when the mesh reaches no folder of the person
//! (`docs/OFFEN-PLAN.md` 6.1): on each device a real broker with the launcher's real
//! hand-over code behind it. The launcher opens the one file that is sent – the one the
//! person chose in the Files window, against a ticket – and makes the one that is
//! received; the mesh gets open descriptors over the bus and nothing else.
mod common;
mod gate_world;

use gate_world::*;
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
    let asked = w.take(1);
    let draft = |e: &Effect| matches!(e, Effect::Incoming(i) if i.draft);
    assert!(!asked.iter().any(draft), "a saved file is no draft");
    let offered = incoming(&asked);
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

/// What an app has not saved travels as well (OFFEN-PLAN 6.4): the question on the other device
/// says that it is a draft, nothing of it is stored there before the yes, then it opens at the
/// place. The file here stays as it was saved.
#[test]
fn what_an_app_has_not_saved_goes_as_a_draft() {
    let (phone, pc) = (launcher("draft-a", PASS), launcher("draft-b", PASS));
    let mut w = meshed_with("gate-draft", (&phone, &pc), &["editor"]);
    let saved = phone.write("documents/report.txt", b"as saved");
    let open = phone.picked("documents/report.txt");
    assert!(ultar_pick::offer(&phone.editor, &open).is_some());
    let draft = ultar_pick::offer_draft(&phone.editor, "report.txt", b"as changed");
    let mut activity = shown("report.txt", &draft.unwrap());
    activity.uri = Some("files:///#line=3".into());
    w.nodes[0].set_activity(Some(activity));
    phone.arm();
    let (_, effects) = w.nodes[0].send(None, w.now);
    w.run(0, effects);
    let asked = w.take(1);
    let said = |e: &Effect| matches!(e, Effect::Incoming(i) if i.draft && i.size == Some(10));
    assert!(asked.iter().any(said), "{asked:?}");
    assert!(pc.downloads().is_empty(), "nothing before the yes");
    let (_, effects) = w.nodes[1].answer(incoming(&asked), true, w.now);
    w.run(1, effects);
    let opened = w.take(1).into_iter().find_map(|e| match e {
        Effect::Open { uri, .. } => uri,
        _ => None,
    });
    let place = "files://downloads/report.txt#line=3";
    assert_eq!(opened.as_deref(), Some(place));
    let arrived = std::fs::read(pc.areas.join("downloads/report.txt"));
    assert_eq!(arrived.unwrap(), b"as changed");
    assert_eq!(std::fs::read(saved).unwrap(), b"as saved");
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
