//! Open files for apps, end to end through a real broker: an app edits exactly the existing
//! file the person chose, offers only a file chosen for it (or that it was started to open), and
//! saves through the launcher – whole or not at all. Split off from `handover.rs`.

mod handover_world;

use handover_world::*;

#[test]
fn to_edit_an_app_gets_exactly_the_chosen_existing_file_for_reading_and_writing() {
    use std::io::{Seek, SeekFrom};
    let w = world("edit", PASS);
    let chosen = w.write("documents/sub/draft.txt", b"first text");
    let beside = w.write("documents/sub/other.txt", b"untouched");
    let (reply, mut fds) = w
        .pick(Purpose::Edit, "", |t| vec![World::chose(t, &chosen)])
        .unwrap();
    let uri = w.started.lock().unwrap()[0].clone();
    assert!(
        uri.starts_with("files://documents/?pick=edit&ticket="),
        "{uri}"
    );
    assert_eq!(reply.name.as_deref(), Some("draft.txt"));
    assert_eq!(fds.len(), 1);
    let fd = fds.remove(0);
    // the file and nothing else: not its folder, not its neighbour
    let flags = rustix::fs::OFlags::RDONLY;
    for name in ["..", ".", "other.txt", "../other.txt"] {
        let reached = rustix::fs::openat(&fd, name, flags, rustix::fs::Mode::empty());
        assert!(reached.is_err(), "{name}");
    }
    let mut file = File::from(fd);
    assert_eq!(read(&mut file).unwrap(), b"first text");
    file.set_len(0).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    file.write_all(b"second").unwrap();
    assert_eq!(std::fs::read(&chosen).unwrap(), b"second");
    assert_eq!(std::fs::read(&beside).unwrap(), b"untouched");
    // never a link, a folder, a place outside the areas - and nothing is made
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"secret").unwrap();
    let link = w.areas.join("documents/link.txt");
    handover_world::link(&secret, &link);
    let missing = w.areas.join("documents/missing.txt");
    let folder = w.areas.join("documents/sub");
    let gone = w.write("trash/gone.txt", b"g");
    for bad in [&link, &folder, &secret, &missing, &gone] {
        let asked = w.pick(Purpose::Edit, "", |t| vec![World::chose(t, bad)]);
        assert!(refused(asked, ERROR_INVALID), "{}", bad.display());
    }
    assert!(!missing.exists());
    assert_eq!(std::fs::read(&secret).unwrap(), b"secret");
}

/// Settings gets the place, by its answer alone: nothing is opened, a new file is never asked.
#[test]
fn a_setting_gets_the_chosen_place_and_no_descriptor() {
    use ultar_bus::messages::launcher::PickPlace;
    let w = world("place", PASS);
    let folder = w.areas.join("documents/sub");
    let ask = |purpose, choose: &dyn Fn(&str) -> Vec<Picked>| {
        let start = "files://home/".to_owned();
        w.ask(PickPlace { purpose, start }, purpose, |t| choose(t))
    };
    let (reply, fds) = ask(Purpose::Folder, &|t| vec![World::chose(t, &folder)]).unwrap();
    assert_eq!(reply.choice.unwrap().path, folder.display().to_string());
    assert!(fds.is_empty());
    let cancelled = |ticket: &str| {
        vec![Picked {
            ticket: ticket.to_owned(),
            choice: None,
            replace: false,
        }]
    };
    assert_eq!(ask(Purpose::File, &cancelled).unwrap().0.choice, None);
    for purpose in [Purpose::Save, Purpose::Edit] {
        assert!(refused(ask(purpose, &|_| Vec::new()), ERROR_INVALID));
    }
}

#[test]
fn a_file_that_cannot_be_written_is_handed_over_to_edit_for_reading_only() {
    use std::os::unix::fs::PermissionsExt;
    if ultar_sys::euid() == 0 {
        eprintln!("skipped: root writes every file");
        return;
    }
    let w = world("edit-read-only", PASS);
    let chosen = w.write("documents/fest.txt", b"fixed");
    std::fs::set_permissions(&chosen, std::fs::Permissions::from_mode(0o440)).unwrap();
    let (reply, mut fds) = w
        .pick(Purpose::Edit, "", |t| vec![World::chose(t, &chosen)])
        .unwrap();
    assert_eq!(reply.name.as_deref(), Some("fest.txt"));
    let kept = ultar_pick::Kept::from(File::from(fds.remove(0)));
    assert!(kept.read_only());
    assert!((&mut kept.file()).write_all(b"x").is_err());
    assert_eq!(std::fs::read(&chosen).unwrap(), b"fixed");
}

/// A world in which the person chose `letter.txt` for the editor and the editor offered it; also
/// `other.txt`, which nobody chose. Returns the world, both paths, the open file and the offer.
fn offered(tag: &str) -> (World, PathBuf, PathBuf, File, Offer) {
    let w = world(tag, PASS);
    let chosen = w.write("documents/letter.txt", b"dear reader");
    let other = w.write("documents/other.txt", b"not chosen");
    let file = w.edit(&chosen);
    let offer = w.offer(&file).unwrap();
    assert_eq!(offer.name, "letter.txt");
    (w, chosen, other, file, offer)
}

#[test]
fn an_app_offers_only_a_file_the_person_chose_for_it_and_it_goes_when_the_person_hands_over() {
    let (w, chosen, _, _, offer) = offered("offer");
    // the offer alone gives nothing: the person has not asked to hand over
    assert!(refused(w.redeem(&offer.offer), ERROR_INVALID));
    w.arm();
    let (name, size, mut fds) = w.redeem(&offer.offer).unwrap();
    assert_eq!((name.as_str(), size, fds.len()), ("letter.txt", 11, 1));
    let mut sent = File::from(fds.remove(0));
    assert_eq!(read(&mut sent).unwrap(), b"dear reader");
    assert!(sent.write_all(b"x").is_err(), "read-only");
    // once per asking
    assert!(refused(w.redeem(&offer.offer), ERROR_INVALID));
    // asked again: the file as it is saved now
    std::fs::write(&chosen, b"dear reader, again").unwrap();
    w.arm();
    let (_, size, _) = w.redeem(&offer.offer).unwrap();
    assert_eq!(size, 18);
    // an unknown offer does not use the asking up, and an app cannot redeem
    w.arm();
    assert!(refused(
        w.redeem("0123456789abcdef0123456789abcdef"),
        ERROR_INVALID
    ));
    let call = FileSend {
        ticket: offer.offer.clone(),
    };
    assert!(denied(w.editor.call_with_fds(&call, &[], WAIT)));
    assert!(w.redeem(&offer.offer).is_ok());
}

#[test]
fn nothing_but_the_chosen_file_can_be_offered_and_a_refusal_keeps_the_offer() {
    let (w, chosen, other, file, offer) = offered("offer-strangers");
    // what the person did not choose for this app cannot be offered, whatever is open
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"outside").unwrap();
    let (pipe, _writer) = std::io::pipe().unwrap();
    let strangers: Vec<(&str, OwnedFd)> = vec![
        (
            "a file of the areas nobody chose",
            File::open(&other).unwrap().into(),
        ),
        (
            "a file outside the areas",
            File::open(&secret).unwrap().into(),
        ),
        (
            "a folder",
            File::open(w.areas.join("documents")).unwrap().into(),
        ),
        ("a device", File::open("/dev/null").unwrap().into()),
        ("a pipe", pipe.into()),
    ];
    for (what, fd) in &strangers {
        assert!(refused(w.offer(fd), ERROR_INVALID), "{what}");
        assert!(refused(w.save_begin(fd), ERROR_INVALID), "{what}");
        assert!(refused(w.discard(fd), ERROR_INVALID), "{what}");
    }
    // no descriptor, or another app showing the editor's file: nothing
    let call = FileOffer {
        service: "system.mesh".into(),
        draft: None,
        place: None,
    };
    assert!(refused(w.editor.call(&call, WAIT), ERROR_INVALID));
    let theirs = File::open(&chosen).unwrap();
    let asked = w
        .pdf
        .call_with_fds(&call, &[std::os::fd::AsFd::as_fd(&theirs)], WAIT);
    assert!(refused(asked, ERROR_INVALID));
    // a refused offer left the standing one alone
    w.arm();
    assert!(w.redeem(&offer.offer).is_ok());
    // an offer made for another service is not the mesh's
    let call = FileOffer {
        service: "app.files".into(),
        draft: None,
        place: None,
    };
    let (elsewhere, _) = w
        .editor
        .call_with_fds(&call, &[std::os::fd::AsFd::as_fd(&file)], WAIT)
        .unwrap();
    w.arm();
    assert!(refused(w.redeem(&elsewhere.offer), ERROR_INVALID));
    assert!(refused(w.redeem(&offer.offer), ERROR_INVALID), "replaced");
}

/// An app that has an area itself offers a file there nobody chose one by one (the next song of
/// an album, the next film on a stick) by saying where it lies – only the very file it holds open.
#[test]
fn a_file_in_an_area_of_the_app_goes_by_its_place_and_its_descriptor() {
    let w = world("offer-own", PASS);
    let song = w.write("media-music/Album/b 2.mp3", b"song");
    let film = w.dir.join("drives/stick/film.mkv");
    std::fs::write(&film, b"film").unwrap();
    let open = |path: &std::path::Path| std::os::fd::OwnedFd::from(File::open(path).unwrap());
    let offer = |own: &[&str], place: &str, path: &std::path::Path| {
        let own: Vec<String> = own.iter().map(|area| (*area).to_owned()).collect();
        let call = FileOffer {
            service: "system.mesh".into(),
            draft: None,
            place: Some(place.to_owned()),
        };
        let who = ("app.media", own.as_slice());
        w.handover.offer(who, &call, Some(&open(path)))
    };
    let (address, music) = ("files://media-music/Album/b%202.mp3", ["media-music"]);
    let offered = offer(&music, address, &song).unwrap();
    assert_eq!(offered.name, "b 2.mp3");
    w.arm();
    let (name, size, _) = w.redeem(&offered.offer).unwrap();
    assert_eq!((name.as_str(), size), ("b 2.mp3", 4));
    let on_stick = "files://removable/stick/film.mkv";
    assert!(offer(&["removable"], on_stick, &film).is_ok());
    // not its area; another file than the one it holds open; a way out of the area
    let other = w.write("media-music/other.mp3", b"other");
    for (own, place, path) in [
        ("documents", address, &song),
        ("documents", on_stick, &film),
        ("media-music", address, &other),
        ("media-music", "files://media-music/../documents/x", &song),
        ("trash", "files://trash/x", &song),
    ] {
        assert!(offer(&[own], place, path).is_err(), "{own} {place}");
    }
}

#[test]
fn the_file_an_app_was_started_to_open_can_be_offered_by_that_app() {
    let w = world("offer-uri", PASS);
    let path = w.write("documents/sub/report 1.pdf", b"%PDF");
    // the app opens the file itself (it has the area); nothing says the person chose it
    let open = File::open(&path).unwrap();
    assert!(refused(w.offer(&open), ERROR_INVALID));
    // Files had the launcher start the app with it
    w.handover
        .opened_with("app.editor", "files://documents/sub/report%201.pdf#page=3");
    let offer = w.offer(&open).unwrap();
    assert_eq!(offer.name, "report 1.pdf");
    w.arm();
    assert!(w.redeem(&offer.offer).is_ok());
    // that says nothing for another app, and other addresses name no file
    let call = FileOffer {
        service: "system.mesh".into(),
        draft: None,
        place: None,
    };
    let asked = w
        .pdf
        .call_with_fds(&call, &[std::os::fd::AsFd::as_fd(&open)], WAIT);
    assert!(refused(asked, ERROR_INVALID));
    let outside = w.dir.join("secret.txt");
    std::fs::write(&outside, b"s").unwrap();
    for uri in ["file:///etc/passwd", "/etc/passwd", "settings://network"] {
        w.handover.opened_with("app.pdf", uri);
    }
    w.handover
        .opened_with("app.pdf", &outside.display().to_string());
    let theirs = File::open(&outside).unwrap();
    let asked = w
        .pdf
        .call_with_fds(&call, &[std::os::fd::AsFd::as_fd(&theirs)], WAIT);
    assert!(refused(asked, ERROR_INVALID));
}

#[test]
fn saving_into_a_file_handed_over_replaces_it_whole_or_not_at_all() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let w = world("save-whole", PASS);
    let path = w.write("documents/sub/draft.txt", b"first text");
    let beside = w.write("documents/sub/other.txt", b"untouched");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    let file = w.edit(&path);
    // the save breaks off in the middle of writing and is given up: nothing happened
    let (ticket, mut copy) = w.save_begin(&file).unwrap();
    copy.write_all(b"sec").unwrap();
    assert!(read(&mut copy).is_err(), "write-only");
    assert_eq!(std::fs::read(&path).unwrap(), b"first text");
    assert_eq!(w.copies("documents/sub").len(), 1);
    assert!(!w.save_end(ticket, false).unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), b"first text");
    assert!(w.copies("documents/sub").is_empty());
    assert!(refused(w.save_end(ticket, true), ERROR_INVALID), "ended");
    // the app dies in the middle of writing: the file is whole, and the next save of it
    // clears the half copy away
    let (dead, mut copy) = w.save_begin(&file).unwrap();
    copy.write_all(b"sec").unwrap();
    drop(copy);
    assert_eq!(std::fs::read(&path).unwrap(), b"first text");
    let (ticket, mut copy) = w.save_begin(&file).unwrap();
    assert_eq!(w.copies("documents/sub").len(), 1);
    assert!(refused(w.save_end(dead, true), ERROR_INVALID));
    // written whole: the file is replaced in one step, with its rights
    copy.write_all(b"second").unwrap();
    copy.sync_all().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"first text");
    assert!(w.save_end(ticket, true).unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), b"second");
    assert!(w.copies("documents/sub").is_empty());
    assert_eq!(std::fs::read(&beside).unwrap(), b"untouched");
    let saved = std::fs::metadata(&path).unwrap();
    assert_eq!(saved.mode() & 0o777, 0o640);
    // the copy's descriptor is now the file's; the old one is no file of the person
    assert_eq!(copy.metadata().unwrap().ino(), saved.ino());
    assert!(refused(w.save_begin(&file), ERROR_INVALID));
    let (ticket, mut again) = w.save_begin(&copy).unwrap();
    again.write_all(b"third").unwrap();
    assert!(w.save_end(ticket, true).unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), b"third");
    // another app cannot end the editor's save, nor save into a file it only opened
    let (ticket, _copy) = w.save_begin(&again).unwrap();
    let end = SaveEnd { ticket, keep: true };
    assert!(refused(w.pdf.call(&end, WAIT), ERROR_INVALID));
    let theirs = File::open(&path).unwrap();
    let asked = w
        .pdf
        .call_with_fds(&SaveBegin, &[std::os::fd::AsFd::as_fd(&theirs)], WAIT);
    assert!(refused(asked, ERROR_INVALID));
    assert_eq!(std::fs::read(&path).unwrap(), b"third");
}

#[test]
fn a_new_file_the_app_does_not_want_is_removed_while_it_is_empty() {
    let w = world("discard", PASS);
    let save = |name: &str| {
        let new = w.areas.join("documents").join(name);
        let start = format!("files://documents/{name}");
        let (_, mut fds) = w
            .pick(Purpose::Save, &start, |t| vec![World::chose(t, &new)])
            .unwrap();
        (new, File::from(fds.remove(0)))
    };
    // a name the app cannot write: the empty file does not stay
    let (wrong, file) = save("notes.xyz");
    assert!(wrong.exists());
    assert!(w.discard(&file).unwrap().removed);
    assert!(!wrong.exists());
    assert!(refused(w.discard(&file), ERROR_INVALID), "gone");
    // what was written stays
    let (kept, mut file) = save("kept.txt");
    file.write_all(b"saved").unwrap();
    assert!(!w.discard(&file).unwrap().removed);
    assert_eq!(std::fs::read(&kept).unwrap(), b"saved");
    // an existing file the person chose to edit is never removed, empty or not
    let empty = w.write("documents/empty.txt", b"");
    let file = w.edit(&empty);
    assert!(refused(w.discard(&file), ERROR_INVALID));
    assert!(empty.exists());
}

#[test]
fn an_app_saves_through_the_launcher_and_a_refused_save_leaves_the_file_whole() {
    use ultar_pick::Kept;
    let w = world("kept", PASS);
    let path = w.write("documents/draft.txt", b"a long first text");
    let mut kept = Kept::new(w.edit(&path), Some(w.editor.clone()));
    kept.save(b"second").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"second");
    kept.save(b"the third text").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"the third text");
    assert!(w.copies("documents").is_empty());
    // a file the person did not choose for the app: the launcher refuses, and the save
    // does not fall back to writing over it
    let other = w.write("documents/other.txt", b"not chosen");
    let open = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&other)
        .unwrap();
    let mut stranger = Kept::new(open, Some(w.editor.clone()));
    assert!(stranger.save(b"x").is_err());
    assert_eq!(std::fs::read(&other).unwrap(), b"not chosen");
    // the new file of "save as" the app does not want
    let new = w.areas.join("documents/notes.xyz");
    let (_, mut fds) = w
        .pick(Purpose::Save, "files://documents/notes.xyz", |t| {
            vec![World::chose(t, &new)]
        })
        .unwrap();
    let unwanted = Kept::new(File::from(fds.remove(0)), Some(w.editor.clone()));
    assert!(new.exists());
    unwanted.discard();
    assert!(!new.exists());
    // and the offer for handing over
    let offer = ultar_pick::offer(&w.editor, kept.file()).unwrap();
    w.arm();
    let (name, size, _) = w.redeem(&offer).unwrap();
    assert_eq!((name.as_str(), size), ("draft.txt", 14));
    assert!(ultar_pick::offer(&w.editor, stranger.file()).is_none());
}

#[test]
fn what_an_app_left_unfinished_is_cleared_when_it_ends() {
    let w = world("ended", PASS);
    // "save as" twice: one file the editor never writes, one it writes
    let never = w.areas.join("documents/never.txt");
    let written = w.areas.join("documents/written.txt");
    let (_, mut fds) = w
        .pick(Purpose::Save, "", |t| vec![World::chose(t, &never)])
        .unwrap();
    drop(fds.remove(0));
    let (_, mut fds) = w
        .pick(Purpose::Save, "", |t| vec![World::chose(t, &written)])
        .unwrap();
    File::from(fds.remove(0)).write_all(b"kept").unwrap();
    // an existing file it began to save into and never finished
    let letter = w.write("documents/letter.txt", b"old");
    let file = w.edit(&letter);
    let (_, copy) = w.save_begin(&file).unwrap();
    drop(copy);
    assert_eq!(w.copies("documents").len(), 1);
    // another app's empty file stays
    assert!(never.exists());
    assert_eq!(w.handover.app_ended("app.pdf"), 0);
    assert!(never.exists() && w.copies("documents").len() == 1);
    // the editor ended: the empty new file and the copy go, everything written stays
    assert_eq!(w.handover.app_ended("app.editor"), 2);
    assert!(!never.exists());
    assert_eq!(std::fs::read(&written).unwrap(), b"kept");
    assert_eq!(std::fs::read(&letter).unwrap(), b"old");
    assert!(w.copies("documents").is_empty());
    // and nothing chosen for it is left: its old descriptor saves nothing any more
    assert!(refused(w.save_begin(&file), ERROR_INVALID));
    assert_eq!(w.handover.app_ended("app.editor"), 0);
}
