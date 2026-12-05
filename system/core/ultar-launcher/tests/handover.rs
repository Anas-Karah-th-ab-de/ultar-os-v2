//! Open files instead of paths, end to end through a real broker: the device mesh gets
//! exactly the one file the person chose to send (read-only, against a ticket that is
//! good once, for it alone, for a short time) or a new file in the downloads (write-only,
//! never replacing), an app gets exactly what the person chose in the picker – and
//! nobody gets anything without the bus right `pass_fd`, through a link, or of a folder.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::filepick::{split_request, Choice, Picked, Purpose};
use ultar_bus::messages::launcher::{
    Discarded, FileDiscard, FileKeep, FileOffer, FileOfferArm, FileReceive, FileSend, FileTicket,
    Offer, Pick, PickReply, PickTicket, SaveBegin, SaveEnd, Ticket, ERROR_INVALID, ERROR_LIMIT,
    ERROR_START_FAILED, MAX_FILE_BYTES, MAX_RECEIVING, MAX_TICKETS,
};
use ultar_bus::{
    Broker, BusError, Call, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::handover::{Handover, PART_PREFIX, SAVE_PREFIX};

const WAIT: Duration = Duration::from_secs(10);

const PASS: &str = "pass_fd   = [\"launcher.file_send\", \"launcher.file_receive\", \"launcher.pick\", \"launcher.save_begin\"]";

fn policy(pass: &str) -> String {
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
identity = "app.editor"
call     = ["launcher.pick", "launcher.pick_ticket", "launcher.file_offer", "launcher.file_discard", "launcher.save_begin", "launcher.save_end"]
pass_fd  = ["launcher.file_offer", "launcher.file_discard", "launcher.save_begin"]

[[rule]]
identity = "app.pdf"
call     = ["launcher.file_offer", "launcher.save_begin", "launcher.save_end", "launcher.file_discard"]
pass_fd  = ["launcher.file_offer", "launcher.file_discard", "launcher.save_begin"]

[[rule]]
identity = "system.shell"
call     = ["launcher.file_offer_arm"]

[[rule]]
identity = "app.files"
call     = ["launcher.file_ticket"]
publish  = ["files.picked"]
"#
    )
}

struct World {
    dir: PathBuf,
    areas: PathBuf,
    mesh: Client,
    editor: Client,
    /// Another app: nothing was chosen for it.
    pdf: Client,
    shell: Client,
    files: Client,
    /// The launcher's hand-over code itself (what `launcher.start` tells it).
    handover: Arc<Handover>,
    /// The request URIs the picker was started with.
    started: Arc<Mutex<Vec<String>>>,
    /// Whether the picker can be started.
    picker_starts: Arc<AtomicBool>,
    _service: Client,
    broker: Option<Broker>,
}

fn world(tag: &str, pass: &str) -> World {
    world_with(tag, pass, None)
}

/// A world whose tickets are good for `life` (`None`: as shipped).
fn world_with(tag: &str, pass: &str, life: Option<Duration>) -> World {
    let dir = std::env::temp_dir().join(format!("ultar-handover-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let areas = dir.join("areas");
    for area in ["documents", "downloads", "trash"] {
        std::fs::create_dir_all(areas.join(area)).unwrap();
    }
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::from_toml_str(&policy(pass)).unwrap())
        .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
        .listen(&dir.join("mesh.sock"), fixed("system.mesh"))
        .listen(&dir.join("editor.sock"), fixed("app.editor"))
        .listen(&dir.join("pdf.sock"), fixed("app.pdf"))
        .listen(&dir.join("shell.sock"), fixed("system.shell"))
        .listen(&dir.join("files.sock"), fixed("app.files"))
        .start()
        .unwrap();
    let connect = |socket: &str| {
        Client::connect(&dir.join(socket), ClientOptions::named("handover-test")).unwrap()
    };
    let handover = Handover::new(Some(areas.clone()), None);
    let handover = Arc::new(match life {
        Some(life) => handover.with_ticket_life(life),
        None => handover,
    });
    let service = connect("launcher.sock");
    let picks = service.subscribe::<Picked>().unwrap();
    let (follower, kept) = (Arc::clone(&handover), Arc::clone(&handover));
    std::thread::spawn(move || {
        while let Ok(picked) = picks.recv() {
            follower.picked(&picked);
        }
    });
    let started: Arc<Mutex<Vec<String>>> = Arc::default();
    let picker_starts = Arc::new(AtomicBool::new(true));
    let endpoint = service.register("launcher").unwrap();
    let (uris, starts) = (Arc::clone(&started), Arc::clone(&picker_starts));
    std::thread::spawn(move || {
        endpoint.run(|request| {
            handover.answer(request, &|uri| {
                uris.lock().unwrap().push(uri.to_owned());
                starts.load(Ordering::SeqCst)
            })
        })
    });
    World {
        mesh: connect("mesh.sock"),
        editor: connect("editor.sock"),
        pdf: connect("pdf.sock"),
        shell: connect("shell.sock"),
        files: connect("files.sock"),
        handover: kept,
        dir,
        areas,
        started,
        picker_starts,
        _service: service,
        broker: Some(broker),
    }
}

impl World {
    fn write(&self, below_areas: &str, content: &[u8]) -> PathBuf {
        let path = self.areas.join(below_areas);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }

    /// The Files window says: the person chose `place` to be sent by `service`.
    fn ticket(&self, place: &str, service: &str) -> Result<Ticket, BusError> {
        let call = FileTicket {
            place: place.to_owned(),
            service: service.to_owned(),
        };
        self.files.call(&call, WAIT)
    }

    /// The mesh redeems `ticket`.
    fn redeem(&self, ticket: &str) -> Result<(String, u64, Vec<OwnedFd>), BusError> {
        let call = FileSend {
            ticket: ticket.to_owned(),
        };
        let (reply, fds) = self.mesh.call_with_fds(&call, &[], WAIT)?;
        Ok((reply.name, reply.size, fds))
    }

    /// The whole way of a file the person chose in Files: ticket, then the mesh's call.
    fn send(&self, place: &str) -> Result<(String, u64, Vec<OwnedFd>), BusError> {
        let ticket = self.ticket(place, "system.mesh")?;
        self.redeem(&ticket.ticket)
    }

    fn receive(&self, name: &str, size: u64) -> Result<(u64, File), BusError> {
        let call = FileReceive {
            name: name.to_owned(),
            size,
        };
        let (reply, mut fds) = self.mesh.call_with_fds(&call, &[], WAIT)?;
        assert_eq!(fds.len(), 1);
        Ok((reply.ticket, File::from(fds.remove(0))))
    }

    fn keep(&self, ticket: u64, keep: bool) -> Result<Option<String>, BusError> {
        let reply = self.mesh.call(&FileKeep { ticket, keep }, WAIT)?;
        Ok(reply.uri)
    }

    /// The editor offers the file `fd` is open on for handing over by the mesh.
    fn offer(&self, fd: &impl std::os::fd::AsFd) -> Result<Offer, BusError> {
        let call = FileOffer {
            service: "system.mesh".into(),
        };
        let (offer, _) = self.editor.call_with_fds(&call, &[fd.as_fd()], WAIT)?;
        Ok(offer)
    }

    /// The person asks to hand over (the shell's gesture).
    fn arm(&self) {
        self.shell.call(&FileOfferArm, WAIT).unwrap();
    }

    /// The editor asks for the copy to save the file behind `fd` into.
    fn save_begin(&self, fd: &impl std::os::fd::AsFd) -> Result<(u64, File), BusError> {
        let (reply, mut fds) = self.editor.call_with_fds(&SaveBegin, &[fd.as_fd()], WAIT)?;
        assert_eq!(fds.len(), 1);
        Ok((reply.ticket, File::from(fds.remove(0))))
    }

    fn save_end(&self, ticket: u64, keep: bool) -> Result<bool, BusError> {
        let reply = self.editor.call(&SaveEnd { ticket, keep }, WAIT)?;
        Ok(reply.saved)
    }

    fn discard(&self, fd: &impl std::os::fd::AsFd) -> Result<Discarded, BusError> {
        let (reply, _) = self
            .editor
            .call_with_fds(&FileDiscard, &[fd.as_fd()], WAIT)?;
        Ok(reply)
    }

    /// The file the editor gets when the person chooses `path` to edit.
    fn edit(&self, path: &Path) -> File {
        let (_, mut fds) = self
            .pick(Purpose::Edit, "", |t| vec![World::chose(t, path)])
            .unwrap();
        File::from(fds.remove(0))
    }

    /// The hidden copies of saves under way in `folder` (below the areas).
    fn copies(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.areas.join(folder))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(SAVE_PREFIX))
            .collect();
        names.sort();
        names
    }

    fn downloads(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.areas.join("downloads"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The editor asks for a file; this test is the Files window and answers the
    /// request with what `choose` makes of its ticket.
    fn pick(
        &self,
        purpose: Purpose,
        start: &str,
        choose: impl FnOnce(&str) -> Vec<Picked>,
    ) -> Result<(PickReply, Vec<OwnedFd>), BusError> {
        let call = Pick {
            purpose,
            start: start.to_owned(),
        };
        self.ask(call, purpose, choose)
    }

    /// The editor makes `call` (`pick` or `pick_ticket`); this test is the Files window,
    /// which must have been asked for `purpose`.
    fn ask<C>(
        &self,
        call: C,
        purpose: Purpose,
        choose: impl FnOnce(&str) -> Vec<Picked>,
    ) -> Result<(C::Reply, Vec<OwnedFd>), BusError>
    where
        C: Call + Send + 'static,
        C::Reply: Send + 'static,
    {
        let before = self.started.lock().unwrap().len();
        let editor = self.editor.clone();
        let asking = std::thread::spawn(move || editor.call_with_fds(&call, &[], WAIT));
        let deadline = Instant::now() + WAIT;
        let uri = loop {
            if let Some(uri) = self.started.lock().unwrap().get(before) {
                break Some(uri.clone());
            }
            if asking.is_finished() || Instant::now() > deadline {
                break None;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        if let Some(uri) = uri.filter(|_| self.picker_starts.load(Ordering::SeqCst)) {
            let (_, request) = split_request(&uri);
            let (asked, ticket) = request.unwrap();
            assert_eq!(asked, purpose);
            for picked in choose(ticket) {
                self.files.publish(&picked).unwrap();
            }
        }
        asking.join().unwrap()
    }

    fn chose(ticket: &str, path: &Path) -> Picked {
        Picked {
            ticket: ticket.to_owned(),
            choice: Some(Choice {
                uri: String::new(),
                path: path.display().to_string(),
                name: "shown name".into(),
            }),
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        // the broker first: it ends through its socket files
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn refused<T: std::fmt::Debug>(outcome: Result<T, BusError>, code: u32) -> bool {
    matches!(outcome, Err(BusError::Remote(ErrorCode::Service(c))) if c == code)
}

fn denied<T: std::fmt::Debug>(outcome: Result<T, BusError>) -> bool {
    matches!(outcome, Err(BusError::Remote(ErrorCode::PermissionDenied)))
}

fn read(file: &mut File) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map(|_| bytes)
}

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
    std::os::unix::fs::symlink(&secret, documents.join("link.txt")).unwrap();
    std::os::unix::fs::symlink(&w.dir, documents.join("away")).unwrap();
    std::os::unix::fs::symlink(documents.join("sub"), documents.join("same")).unwrap();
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
            start: String::new()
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
    std::os::unix::fs::symlink(&secret, w.areas.join("downloads/x.txt")).unwrap();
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

#[test]
fn a_choice_that_is_no_file_of_the_areas_gives_nothing() {
    let w = world("pick-bad", PASS);
    let secret = w.dir.join("secret.txt");
    std::fs::write(&secret, b"s").unwrap();
    w.write("documents/sub/notes.txt", b"n");
    let documents = w.areas.join("documents");
    std::os::unix::fs::symlink(&secret, documents.join("link.txt")).unwrap();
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
    // no folder is ever handed over, and a start outside Files is no start
    let nothing = |_: &str| Vec::new();
    assert!(refused(w.pick(Purpose::Folder, "", nothing), ERROR_INVALID));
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
    let w = world_with("ticket-old", PASS, Some(Duration::from_millis(60)));
    w.write("documents/a.txt", b"chosen");
    let fresh = w.ticket("/areas/documents/a.txt", "system.mesh").unwrap();
    assert!(w.redeem(&fresh.ticket).is_ok());
    let old = w.ticket("/areas/documents/a.txt", "system.mesh").unwrap();
    std::thread::sleep(Duration::from_millis(150));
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
        }]
    };
    let (reply, _) = w.ask(call(), Purpose::File, cancelled).unwrap();
    assert_eq!(reply.chosen, None);
    let folder = w.areas.join("documents");
    let asked = w.ask(call(), Purpose::File, |t| vec![World::chose(t, &folder)]);
    assert!(refused(asked, ERROR_INVALID));
}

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
    std::os::unix::fs::symlink(&secret, &link).unwrap();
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

#[test]
fn an_app_offers_only_a_file_the_person_chose_for_it_and_it_goes_when_the_person_hands_over() {
    let w = world("offer", PASS);
    let chosen = w.write("documents/letter.txt", b"dear reader");
    let other = w.write("documents/other.txt", b"not chosen");
    let file = w.edit(&chosen);
    let offer = w.offer(&file).unwrap();
    assert_eq!(offer.name, "letter.txt");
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
    };
    let (elsewhere, _) = w
        .editor
        .call_with_fds(&call, &[std::os::fd::AsFd::as_fd(&file)], WAIT)
        .unwrap();
    w.arm();
    assert!(refused(w.redeem(&elsewhere.offer), ERROR_INVALID));
    assert!(refused(w.redeem(&offer.offer), ERROR_INVALID), "replaced");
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
