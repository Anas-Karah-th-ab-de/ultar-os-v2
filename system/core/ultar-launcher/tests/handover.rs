//! Open files instead of paths, end to end through a real broker: the device mesh gets
//! exactly the one file it named (read-only) or a new file in the downloads (write-only,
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
    FileKeep, FileReceive, FileSend, Pick, PickReply, ERROR_INVALID, ERROR_LIMIT,
    ERROR_START_FAILED, MAX_FILE_BYTES, MAX_RECEIVING,
};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_launcher::handover::{Handover, PART_PREFIX};

const WAIT: Duration = Duration::from_secs(10);

const PASS: &str =
    "pass_fd   = [\"launcher.file_send\", \"launcher.file_receive\", \"launcher.pick\"]";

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
call     = ["launcher.pick"]

[[rule]]
identity = "app.files"
publish  = ["files.picked"]
"#
    )
}

struct World {
    dir: PathBuf,
    areas: PathBuf,
    mesh: Client,
    editor: Client,
    files: Client,
    /// The request URIs the picker was started with.
    started: Arc<Mutex<Vec<String>>>,
    /// Whether the picker can be started.
    picker_starts: Arc<AtomicBool>,
    _service: Client,
    broker: Option<Broker>,
}

fn world(tag: &str, pass: &str) -> World {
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
        .listen(&dir.join("files.sock"), fixed("app.files"))
        .start()
        .unwrap();
    let connect = |socket: &str| {
        Client::connect(&dir.join(socket), ClientOptions::named("handover-test")).unwrap()
    };
    let handover = Arc::new(Handover::new(Some(areas.clone()), None));
    let service = connect("launcher.sock");
    let picks = service.subscribe::<Picked>().unwrap();
    let follower = Arc::clone(&handover);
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
        files: connect("files.sock"),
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

    fn send(&self, place: &str) -> Result<(String, u64, Vec<OwnedFd>), BusError> {
        let call = FileSend {
            place: place.to_owned(),
        };
        let (reply, fds) = self.mesh.call_with_fds(&call, &[], WAIT)?;
        Ok((reply.name, reply.size, fds))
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
        let before = self.started.lock().unwrap().len();
        let (editor, call) = (
            self.editor.clone(),
            Pick {
                purpose,
                start: start.to_owned(),
            },
        );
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
fn the_mesh_gets_the_one_file_it_named_for_reading_only() {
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
    // with it, an app still cannot ask for a file by its place: that is the mesh's call
    let w = world("no-call", PASS);
    w.write("documents/a.txt", b"a");
    let call = FileSend {
        place: "/areas/documents/a.txt".into(),
    };
    assert!(denied(w.editor.call_with_fds(&call, &[], WAIT)));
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
