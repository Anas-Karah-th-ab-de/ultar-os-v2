//! Open files instead of paths, end to end through a real broker: the device mesh gets
//! exactly the one file the person chose to send (read-only, against a ticket that is
//! good once, for it alone, for a short time) or a new file in the downloads (write-only,
//! never replacing), an app gets exactly what the person chose in the picker – and
//! nobody gets anything without the bus right `pass_fd`, through a link, or of a folder.

mod handover_world;

use handover_world::*;
use ultar_bus::messages::launcher::{
    PickTicket, ERROR_LIMIT, ERROR_START_FAILED, FILE_KEEP_ALL, MAX_FILE_BYTES, MAX_RECEIVING,
    MAX_TICKETS,
};
use ultar_launcher::handover::PART_PREFIX;

#[test]
fn the_mesh_gets_the_one_file_the_person_chose_for_reading_only() {
    let w = world("send", PASS);
    let content: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
    let host = w.write("documents/sub/notes.txt", &content);
    for place in [
        "/areas/documents/sub/notes.txt".to_owned(),
        "files://documents/sub/notes.txt".to_owned(),
        host.display().to_string(),
    ] {
        let (name, size, mut fds) = w.send(&place).unwrap();
        assert_eq!((name.as_str(), size), ("notes.txt", 70_000), "{place}");
        assert_eq!(fds.len(), 1);
        let fd = fds.remove(0);
        // not a folder: nothing else can be reached through it
        let flags = rustix::fs::OFlags::RDONLY;
        let beside = rustix::fs::openat(&fd, "..", flags, rustix::fs::Mode::empty());
        assert!(beside.is_err());
        let mut file = File::from(fd);
        assert_eq!(read(&mut file).unwrap(), content);
        assert!(file.write_all(b"changed").is_err(), "read-only");
    }
    assert_eq!(std::fs::read(host).unwrap(), content);
}

#[test]
fn links_folders_and_places_outside_the_areas_are_refused() {
    let w = world("refuse", PASS);
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"not the person's area").unwrap();
    w.write("documents/sub/notes.txt", b"n");
    w.write("trash/gone.txt", b"g");
    let documents = w.areas.join("documents");
    link(&secret, &documents.join("link.txt"));
    link(&w.dir, &documents.join("away"));
    link(&documents.join("sub"), &documents.join("same"));
    for place in [
        "/areas/documents/link.txt",
        "/areas/documents/away/secret.txt",
        "/areas/documents/same/notes.txt",
        "/areas/documents/sub",
        "/areas/documents/sub/",
        "/areas/documents",
        "/areas/documents/../../secret.txt",
        "/areas/documents/missing.txt",
        "/areas/trash/gone.txt",
        "/areas/secret/x",
        "/etc/passwd",
        "files://documents/%2E%2E/%2E%2E/secret.txt",
        &secret.display().to_string(),
    ] {
        assert!(refused(w.send(place), ERROR_INVALID), "{place}");
    }
    for (name, size) in [
        ("../x", 1),
        (".hidden", 1),
        ("a/b", 1),
        ("", 1),
        ("big.bin", MAX_FILE_BYTES + 1),
    ] {
        assert!(refused(w.receive(name, size), ERROR_INVALID), "{name:?}");
    }
    assert!(w.downloads().is_empty());
}

#[test]
fn without_the_bus_right_no_file_is_handed_over() {
    // the launcher's rule lacks `pass_fd`: the broker drops its answers
    let w = world("no-pass", "");
    w.write("documents/a.txt", b"a");
    assert!(denied(w.send("/areas/documents/a.txt")));
    assert!(denied(w.receive("a.txt", 1)));
    let a = w.areas.join("documents/a.txt");
    assert!(denied(
        w.pick(Purpose::File, "", |t| vec![World::chose(t, &a)])
    ));
    // with it, an app still cannot redeem a ticket (that is the mesh's call), and neither
    // an app nor the mesh can make one (that is the Files window's)
    let w = world("no-call", PASS);
    w.write("documents/a.txt", b"a");
    let made = w.ticket("/areas/documents/a.txt", "system.mesh").unwrap();
    let call = FileSend {
        ticket: made.ticket,
    };
    assert!(denied(w.editor.call_with_fds(&call, &[], WAIT)));
    let call = FileTicket {
        place: "/areas/documents/a.txt".into(),
        service: "system.mesh".into(),
    };
    assert!(denied(w.editor.call(&call, WAIT)));
    assert!(denied(w.mesh.call(&call, WAIT)));
    assert!(denied(w.mesh.call_with_fds(
        &Pick {
            purpose: Purpose::File,
            start: String::new(),
            by_path: false,
        },
        &[],
        WAIT
    )));
}

#[test]
fn a_received_file_shows_whole_under_a_free_name_and_replaces_nothing() {
    let w = world("receive", PASS);
    let old = w.write("downloads/photo.jpg", b"old");
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"secret").unwrap();
    let (ticket, mut file) = w.receive("photo.jpg", 5).unwrap();
    file.write_all(b"hello").unwrap();
    assert!(read(&mut file).is_err(), "write-only");
    // until it is whole it has no name of its own
    let hidden = format!("{PART_PREFIX}{ticket}");
    assert_eq!(w.downloads(), vec![hidden, "photo.jpg".to_owned()]);
    let uri = w.keep(ticket, true).unwrap();
    assert_eq!(
        uri.as_deref(),
        Some("files://downloads/photo%20%282%29.jpg")
    );
    assert_eq!(w.downloads(), vec!["photo (2).jpg", "photo.jpg"]);
    assert_eq!(std::fs::read(&old).unwrap(), b"old");
    let arrived = w.areas.join("downloads/photo (2).jpg");
    assert_eq!(std::fs::read(&arrived).unwrap(), b"hello");
    assert!(refused(w.keep(ticket, true), ERROR_INVALID), "once");
    // a link under the wanted name is not followed and not replaced
    link(&secret, &w.areas.join("downloads/x.txt"));
    let (ticket, mut file) = w.receive("x.txt", 3).unwrap();
    file.write_all(b"new").unwrap();
    let uri = w.keep(ticket, true).unwrap();
    assert_eq!(uri.as_deref(), Some("files://downloads/x%20%282%29.txt"));
    assert_eq!(std::fs::read(&secret).unwrap(), b"secret");
    // not whole, given up, unknown: nothing stays
    let before = w.downloads();
    let (ticket, mut file) = w.receive("short.bin", 10).unwrap();
    file.write_all(b"12345").unwrap();
    assert!(refused(w.keep(ticket, true), ERROR_INVALID));
    let (ticket, _file) = w.receive("dropped.bin", 10).unwrap();
    assert_eq!(w.keep(ticket, false).unwrap(), None);
    assert!(refused(w.keep(999, true), ERROR_INVALID));
    assert_eq!(w.downloads(), before);
    // a bounded number at once
    let open: Vec<_> = (0..MAX_RECEIVING)
        .map(|n| w.receive(&format!("f{n}"), 1).unwrap())
        .collect();
    assert!(refused(w.receive("one-more", 1), ERROR_LIMIT));
    for (ticket, _) in open {
        assert_eq!(w.keep(ticket, false).unwrap(), None);
    }
    assert_eq!(w.downloads(), before);
}

/// A mesh that ended while receiving leaves hidden part files; when it starts again it
/// removes them at once with `file_keep { ticket: FILE_KEEP_ALL, keep: false }` instead of
/// leaving them until the launcher restarts or 24 hours pass (`OFFEN-PLAN.md` 6.11).
#[test]
fn a_restarted_mesh_removes_the_part_files_it_left() {
    let w = world("receive-left", PASS);
    let old = w.write("downloads/kept.txt", b"kept");
    let (first, mut file) = w.receive("a.bin", 10).unwrap();
    file.write_all(b"12345").unwrap();
    let (second, _file) = w.receive("b.bin", 10).unwrap();
    assert_eq!(w.downloads().len(), 3);
    assert!(
        refused(w.keep(FILE_KEEP_ALL, true), ERROR_INVALID),
        "all at once only to remove"
    );
    assert_eq!(w.keep(FILE_KEEP_ALL, false).unwrap(), None);
    assert_eq!(w.downloads(), vec!["kept.txt"]);
    assert_eq!(std::fs::read(&old).unwrap(), b"kept");
    // the tickets are gone with them
    assert!(refused(w.keep(first, true), ERROR_INVALID));
    assert!(refused(w.keep(second, false), ERROR_INVALID));
    // nothing open: nothing happens
    assert_eq!(w.keep(FILE_KEEP_ALL, false).unwrap(), None);
}

/// The folder the person chose for received files (`mesh.set_inbox`): the part file stays
/// in the downloads, the whole file gets its name there; a folder that is gone since sends it
/// to the downloads; a place that is no folder of the person's areas is refused at once.
#[test]
fn a_received_file_lies_in_the_folder_the_person_chose() {
    let w = world("receive-into", PASS);
    std::fs::create_dir_all(w.areas.join("documents/Vom Telefon")).unwrap();
    w.write("documents/Vom Telefon/scan.pdf", b"old");
    let into = "files://documents/Vom%20Telefon/";
    let (ticket, mut file) = w.receive_into("scan.pdf", 3, into).unwrap();
    file.write_all(b"new").unwrap();
    assert_eq!(w.downloads(), vec![format!("{PART_PREFIX}{ticket}")]);
    let uri = w.keep(ticket, true).unwrap();
    assert_eq!(
        uri.as_deref(),
        Some("files://documents/Vom%20Telefon/scan%20%282%29.pdf")
    );
    let arrived = w.areas.join("documents/Vom Telefon/scan (2).pdf");
    assert_eq!(std::fs::read(arrived).unwrap(), b"new");
    assert!(w.downloads().is_empty(), "nothing left in the downloads");
    // the folder is gone (or a link stands in its place): into the downloads
    std::fs::remove_dir_all(w.areas.join("documents/Vom Telefon")).unwrap();
    let outside = w.dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    link(&outside, &w.areas.join("documents/Vom Telefon"));
    let (ticket, mut file) = w.receive_into("b.txt", 1, into).unwrap();
    file.write_all(b"b").unwrap();
    let uri = w.keep(ticket, true).unwrap();
    assert_eq!(uri.as_deref(), Some("files://downloads/b.txt"));
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    for bad in [
        "files://trash/",
        "files://documents/%2E%2E/",
        "/data/ultar/areas/documents",
        "files://removable/stick/",
    ] {
        assert!(
            refused(w.receive_into("c.txt", 1, bad), ERROR_INVALID),
            "{bad}"
        );
    }
}

#[test]
fn an_app_gets_what_the_person_chose_for_reading_only() {
    let w = world("pick", PASS);
    let chosen = w.write("documents/letter.txt", b"dear reader");
    let other = w.write("documents/other.txt", b"not chosen");
    let (reply, mut fds) = w
        .pick(Purpose::File, "", |ticket| {
            vec![
                // an answer with another ticket is not this app's answer
                World::chose("00000000000000000000000000000000", &other),
                World::chose(ticket, &chosen),
            ]
        })
        .unwrap();
    let uri = w.started.lock().unwrap()[0].clone();
    assert!(
        uri.starts_with("files://documents/?pick=file&ticket="),
        "{uri}"
    );
    assert_eq!(reply.name.as_deref(), Some("letter.txt"));
    assert_eq!(fds.len(), 1);
    let mut file = File::from(fds.remove(0));
    assert_eq!(read(&mut file).unwrap(), b"dear reader");
    assert!(file.write_all(b"x").is_err(), "read-only");
    // cancelled: no file
    let cancelled = |ticket: &str| {
        vec![Picked {
            ticket: ticket.to_owned(),
            choice: None,
            replace: false,
        }]
    };
    let (reply, fds) = w.pick(Purpose::File, "", cancelled).unwrap();
    assert_eq!((reply.name, fds.len()), (None, 0));
}

#[test]
fn save_as_hands_over_a_new_file_and_never_an_existing_one() {
    let w = world("save", PASS);
    let existing = w.write("documents/old.txt", b"keep me");
    let new = w.areas.join("documents/report.txt");
    let start = "files://documents/report.txt";
    let (reply, mut fds) = w
        .pick(Purpose::Save, start, |t| vec![World::chose(t, &new)])
        .unwrap();
    let uri = w.started.lock().unwrap()[0].clone();
    assert!(uri.starts_with("files://documents/report.txt?pick=save&ticket="));
    assert_eq!(reply.name.as_deref(), Some("report.txt"));
    let mut file = File::from(fds.remove(0));
    file.write_all(b"saved").unwrap();
    assert!(read(&mut file).is_err(), "write-only");
    assert_eq!(std::fs::read(&new).unwrap(), b"saved");
    let taken = w.pick(Purpose::Save, start, |t| vec![World::chose(t, &existing)]);
    assert!(refused(taken, ERROR_INVALID));
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep me");
}

/// "Replace" in the Files window (OFFEN-PLAN 9.2e): the file that is there is handed over for
/// writing, whole until the app has saved whole; a folder or a link is never replaced, and an
/// app that gives up does not remove the file.
#[test]
fn save_as_replaces_a_file_only_after_the_person_said_so() {
    let w = world("replace", PASS);
    let existing = w.write("documents/old.txt", b"keep me");
    let start = "files://documents/old.txt";
    let replacing = |t: &str, path: &std::path::Path| {
        vec![Picked {
            replace: true,
            ..World::chose(t, path)
        }]
    };
    let (reply, mut fds) = w
        .pick(Purpose::Save, start, |t| replacing(t, &existing))
        .unwrap();
    assert_eq!(reply.name.as_deref(), Some("old.txt"));
    let mut file = File::from(fds.remove(0));
    assert!(read(&mut file).is_err(), "write-only");
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep me");
    let folder = w.areas.join("documents/sub");
    std::fs::create_dir_all(&folder).unwrap();
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"s").unwrap();
    let planted = w.areas.join("documents/link.txt");
    link(&secret, &planted);
    for bad in [&folder, &planted] {
        let asked = w.pick(Purpose::Save, start, |t| replacing(t, bad));
        assert!(refused(asked, ERROR_INVALID), "{}", bad.display());
    }
    assert_eq!(std::fs::read(&secret).unwrap(), b"s");
}

#[test]
fn a_choice_that_is_no_file_of_the_areas_gives_nothing() {
    let w = world("pick-bad", PASS);
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"s").unwrap();
    w.write("documents/sub/notes.txt", b"n");
    let documents = w.areas.join("documents");
    link(&secret, &documents.join("link.txt"));
    for bad in [
        secret.clone(),
        documents.join("link.txt"),
        documents.join("sub"),
        PathBuf::from("/etc/passwd"),
    ] {
        let got = w.pick(Purpose::File, "", |t| vec![World::chose(t, &bad)]);
        assert!(refused(got, ERROR_INVALID), "{}", bad.display());
        let got = w.pick(Purpose::Save, "", |t| vec![World::chose(t, &bad)]);
        assert!(refused(got, ERROR_INVALID), "{}", bad.display());
    }
    assert_eq!(std::fs::read(&secret).unwrap(), b"s");
    // no folder is ever handed over, an answer on the bus carries one file (several only go to a
    // cell, one after the other), and a start outside Files is no start
    let nothing = |_: &str| Vec::new();
    for purpose in [Purpose::Folder, Purpose::Several] {
        let got = w.pick(purpose, "", nothing);
        assert!(refused(got, ERROR_INVALID), "{purpose:?}");
    }
    let outside = w.pick(Purpose::File, "file:///etc", nothing);
    assert!(refused(outside, ERROR_INVALID));
    // no Files window: the app is told at once
    w.picker_starts.store(false, Ordering::SeqCst);
    let unstarted = w.pick(Purpose::File, "", nothing);
    assert!(refused(unstarted, ERROR_START_FAILED));
}

#[test]
fn a_file_is_sent_only_against_the_ticket_of_the_persons_choice() {
    let w = world("ticket", PASS);
    let a = w.write("documents/a.txt", b"chosen");
    w.write("documents/b.txt", b"not chosen");
    // without a ticket nothing: no place can be named any more
    for no_ticket in [
        "",
        "0123456789abcdef0123456789abcdef",
        "/areas/documents/b.txt",
        "files://documents/b.txt",
        &a.display().to_string(),
    ] {
        assert!(refused(w.redeem(no_ticket), ERROR_INVALID), "{no_ticket}");
    }
    // a ticket made for another service is not the mesh's
    let other = w.ticket("/areas/documents/a.txt", "app.editor").unwrap();
    assert!(refused(w.redeem(&other.ticket), ERROR_INVALID));
    // the ticket is bound to the file that was chosen, not to its name: what is put
    // under the name afterwards is not sent
    let made = w.ticket("/areas/documents/a.txt", "system.mesh").unwrap();
    assert_eq!(made.name, "a.txt");
    assert!(ultar_bus::messages::filepick::is_ticket(&made.ticket));
    std::fs::rename(w.areas.join("documents/b.txt"), &a).unwrap();
    let (name, size, mut fds) = w.redeem(&made.ticket).unwrap();
    assert_eq!((name.as_str(), size, fds.len()), ("a.txt", 6, 1));
    let mut file = File::from(fds.remove(0));
    assert_eq!(read(&mut file).unwrap(), b"chosen");
    assert!(file.write_all(b"x").is_err(), "read-only");
    // once
    assert!(refused(w.redeem(&made.ticket), ERROR_INVALID));
    // what is no file of the person gets no ticket
    for place in ["/areas/documents", "/areas/trash/a.txt", "/etc/passwd"] {
        assert!(refused(w.ticket(place, "system.mesh"), ERROR_INVALID));
    }
    // a bounded number waits at once (one, made for the editor, still does)
    let waiting: Vec<_> = (1..MAX_TICKETS)
        .map(|_| w.ticket("/areas/documents/a.txt", "system.mesh").unwrap())
        .collect();
    assert!(refused(
        w.ticket("/areas/documents/a.txt", "system.mesh"),
        ERROR_LIMIT
    ));
    assert!(w.redeem(&waiting[0].ticket).is_ok());
    assert!(w.ticket("/areas/documents/a.txt", "system.mesh").is_ok());
}

#[test]
fn a_ticket_whose_time_is_over_gives_nothing() {
    // long enough that a slow device redeems the fresh one in time
    let life = Duration::from_millis(1500);
    let w = world_with("ticket-old", PASS, Some(life));
    w.write("documents/a.txt", b"chosen");
    let fresh = w.ticket("/areas/documents/a.txt", "system.mesh").unwrap();
    assert!(w.redeem(&fresh.ticket).is_ok());
    let old = w.ticket("/areas/documents/a.txt", "system.mesh").unwrap();
    std::thread::sleep(life + Duration::from_millis(200));
    assert!(refused(w.redeem(&old.ticket), ERROR_INVALID));
}

#[test]
fn a_choice_in_the_picker_gives_a_ticket_for_the_sender_and_no_file_to_the_asker() {
    let w = world("pick-ticket", PASS);
    let chosen = w.write("documents/photo.jpg", b"picture");
    let call = || PickTicket {
        service: "system.mesh".into(),
        start: String::new(),
    };
    let (reply, fds) = w
        .ask(call(), Purpose::File, |t| vec![World::chose(t, &chosen)])
        .unwrap();
    assert!(fds.is_empty(), "the asker holds no file");
    let ticket = reply.chosen.unwrap();
    assert_eq!(ticket.name, "photo.jpg");
    let (name, _, mut fds) = w.redeem(&ticket.ticket).unwrap();
    assert_eq!(name, "photo.jpg");
    let mut file = File::from(fds.remove(0));
    assert_eq!(read(&mut file).unwrap(), b"picture");
    assert!(refused(w.redeem(&ticket.ticket), ERROR_INVALID), "once");
    // cancelled, or not a file of the person: no ticket
    let cancelled = |ticket: &str| {
        vec![Picked {
            ticket: ticket.to_owned(),
            choice: None,
            replace: false,
        }]
    };
    let (reply, _) = w.ask(call(), Purpose::File, cancelled).unwrap();
    assert_eq!(reply.chosen, None);
    let folder = w.areas.join("documents");
    let asked = w.ask(call(), Purpose::File, |t| vec![World::chose(t, &folder)]);
    assert!(refused(asked, ERROR_INVALID));
}

#[test]
fn a_file_on_a_drive_is_handed_over_for_reading_only() {
    let w = world("drive", PASS);
    let on_stick = w.dir.join("drives/stick/فيلم.txt");
    std::fs::write(&on_stick, b"from the stick").unwrap();
    let (reply, mut fds) = w
        .pick(Purpose::File, "", |t| vec![World::chose(t, &on_stick)])
        .unwrap();
    assert_eq!(reply.name.as_deref(), Some("فيلم.txt"));
    let mut file = File::from(fds.remove(0));
    assert_eq!(read(&mut file).unwrap(), b"from the stick");
    assert!(file.write_all(b"x").is_err(), "read-only");
    // chosen to edit: for reading only too; no "save as", no save through a copy beside it
    let edit = w.pick(Purpose::Edit, "", |t| vec![World::chose(t, &on_stick)]);
    let mut to_edit = File::from(edit.unwrap().1.remove(0));
    assert_eq!(read(&mut to_edit).unwrap(), b"from the stick");
    assert!(to_edit.write_all(b"x").is_err(), "read-only");
    let new = w.dir.join("drives/stick/new.txt");
    let save = w.pick(Purpose::Save, "", |t| vec![World::chose(t, &new)]);
    assert!(refused(save, ERROR_INVALID));
    assert!(!new.exists());
    assert!(w.save_begin(&file).is_err());
    assert_eq!(std::fs::read(&on_stick).unwrap(), b"from the stick");
    // the drive itself, a folder on it, a link on it and a place beside the drives root: nothing
    let outside = w.dir.join("outside.txt");
    std::fs::write(&outside, b"no").unwrap();
    link(&outside, &w.dir.join("drives/stick/link.txt"));
    std::fs::create_dir_all(w.dir.join("drives/stick/sub")).unwrap();
    for bad in [
        w.dir.join("drives/stick"),
        w.dir.join("drives/stick/sub"),
        w.dir.join("drives/stick/link.txt"),
        w.dir.join("drives/stick/missing.txt"),
        outside.clone(),
    ] {
        let got = w.pick(Purpose::File, "", |t| vec![World::chose(t, &bad)]);
        assert!(refused(got, ERROR_INVALID), "{}", bad.display());
    }
}
