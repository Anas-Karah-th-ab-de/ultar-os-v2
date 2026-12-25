//! The world of the hand-over tests (`handover.rs`, `handover_apps.rs`): a real broker with the
//! shipped kind of policy, the launcher's hand-over code behind it, the mesh, apps, the shell and
//! the Files window as clients, and a scratch tree of file areas.
#![allow(dead_code, unused_imports)]

pub use std::fs::File;
pub use std::io::{Read, Write};
pub use std::os::fd::OwnedFd;
pub use std::path::{Path, PathBuf};
pub use std::sync::atomic::{AtomicBool, Ordering};
pub use std::sync::{Arc, Mutex};
pub use std::time::{Duration, Instant};
pub use ultar_bus::messages::filepick::{split_request, Choice, Picked, Purpose};
pub use ultar_bus::messages::launcher::{
    Discarded, FileDiscard, FileKeep, FileOffer, FileOfferArm, FileReceive, FileSend, FileTicket,
    Offer, Pick, PickReply, SaveBegin, SaveEnd, Ticket, ERROR_INVALID,
};
pub use ultar_bus::{
    Broker, BusError, Call, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
pub use ultar_launcher::handover::{Handover, SAVE_PREFIX};

pub const WAIT: Duration = Duration::from_secs(10);

pub const PASS: &str = "pass_fd   = [\"launcher.file_send\", \"launcher.file_receive\", \"launcher.pick\", \"launcher.save_begin\"]";

pub fn policy(pass: &str) -> String {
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
call     = ["launcher.pick", "launcher.pick_ticket", "launcher.pick_place", "launcher.file_offer", "launcher.file_discard", "launcher.save_begin", "launcher.save_end"]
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

pub struct World {
    pub dir: PathBuf,
    pub areas: PathBuf,
    pub mesh: Client,
    pub editor: Client,
    /// Another app: nothing was chosen for it.
    pub pdf: Client,
    pub shell: Client,
    pub files: Client,
    /// The launcher's hand-over code itself (what `launcher.start` tells it).
    pub handover: Arc<Handover>,
    /// The request URIs the picker was started with.
    pub started: Arc<Mutex<Vec<String>>>,
    /// Whether the picker can be started.
    pub picker_starts: Arc<AtomicBool>,
    pub _service: Client,
    pub broker: Option<Broker>,
}

/// Makes the link `at` → `target` for a test that checks links are refused. Where the
/// file system forbids links (the device's volatile tree gives `EPERM`), the test does
/// not pass silently: it stops with „NICHT GEPRÜFT“ and says how to run it on a tree
/// that allows links (`TMPDIR` on the data disk; `docs/OFFEN-PLAN.md` 6.1b).
pub fn link(target: &std::path::Path, at: &std::path::Path) {
    if let Err(e) = std::os::unix::fs::symlink(target, at) {
        panic!(
            "NICHT GEPRÜFT: kein Verweis in {} ({e}) – die Ablehnung von Verweisen ist so nicht \
             belegt; den Test mit TMPDIR auf der Datenplatte wiederholen (z. B. TMPDIR=/data/tmp)",
            at.parent()
                .map_or_else(String::new, |p| p.display().to_string())
        );
    }
}

pub fn world(tag: &str, pass: &str) -> World {
    world_with(tag, pass, None)
}

/// The drives root below `dir`, with a stick mounted in it (OFFEN 9.2f).
fn drives(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir.join("drives/stick")).unwrap();
    dir.join("drives")
}

/// A world whose tickets are good for `life` (`None`: as shipped).
pub fn world_with(tag: &str, pass: &str, life: Option<Duration>) -> World {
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
    let handover = Handover::new(Some(areas.clone()), None).with_drives(Some(drives(&dir)));
    let handover = Arc::new(match life {
        Some(life) => handover.with_ticket_life(life),
        None => handover,
    });
    let service = connect("launcher.sock");
    let picks = service.subscribe::<Picked>().unwrap();
    let (follower, kept) = (Arc::clone(&handover), Arc::clone(&handover));
    std::thread::spawn(move || {
        while let Ok(picked) = picks.recv() {
            follower.picked(&picked, &|_, _| None);
        }
    });
    let started: Arc<Mutex<Vec<String>>> = Arc::default();
    let picker_starts = Arc::new(AtomicBool::new(true));
    let endpoint = service.register("launcher").unwrap();
    let (uris, starts) = (Arc::clone(&started), Arc::clone(&picker_starts));
    std::thread::spawn(move || {
        endpoint.run(|request| {
            handover.answer(request, &|uri, _| {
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
    pub fn write(&self, below_areas: &str, content: &[u8]) -> PathBuf {
        let path = self.areas.join(below_areas);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }

    /// The Files window says: the person chose `place` to be sent by `service`.
    pub fn ticket(&self, place: &str, service: &str) -> Result<Ticket, BusError> {
        let call = FileTicket {
            place: place.to_owned(),
            service: service.to_owned(),
        };
        self.files.call(&call, WAIT)
    }

    /// The mesh redeems `ticket`.
    pub fn redeem(&self, ticket: &str) -> Result<(String, u64, Vec<OwnedFd>), BusError> {
        let call = FileSend {
            ticket: ticket.to_owned(),
        };
        let (reply, fds) = self.mesh.call_with_fds(&call, &[], WAIT)?;
        Ok((reply.name, reply.size, fds))
    }

    /// The whole way of a file the person chose in Files: ticket, then the mesh's call.
    pub fn send(&self, place: &str) -> Result<(String, u64, Vec<OwnedFd>), BusError> {
        let ticket = self.ticket(place, "system.mesh")?;
        self.redeem(&ticket.ticket)
    }

    pub fn receive(&self, name: &str, size: u64) -> Result<(u64, File), BusError> {
        self.receive_into(name, size, "")
    }

    /// A file that shall lie in `folder` (a `files://` place) when it is whole.
    pub fn receive_into(
        &self,
        name: &str,
        size: u64,
        folder: &str,
    ) -> Result<(u64, File), BusError> {
        let call = FileReceive {
            name: name.to_owned(),
            size,
            folder: folder.to_owned(),
        };
        let (reply, mut fds) = self.mesh.call_with_fds(&call, &[], WAIT)?;
        assert_eq!(fds.len(), 1);
        Ok((reply.ticket, File::from(fds.remove(0))))
    }

    pub fn keep(&self, ticket: u64, keep: bool) -> Result<Option<String>, BusError> {
        let reply = self.mesh.call(&FileKeep { ticket, keep }, WAIT)?;
        Ok(reply.uri)
    }

    /// The editor offers the file `fd` is open on for handing over by the mesh.
    pub fn offer(&self, fd: &impl std::os::fd::AsFd) -> Result<Offer, BusError> {
        let call = FileOffer {
            service: "system.mesh".into(),
            draft: None,
            place: None,
        };
        let (offer, _) = self.editor.call_with_fds(&call, &[fd.as_fd()], WAIT)?;
        Ok(offer)
    }

    /// The person asks to hand over (the shell's gesture).
    pub fn arm(&self) {
        self.shell.call(&FileOfferArm, WAIT).unwrap();
    }

    /// The editor asks for the copy to save the file behind `fd` into.
    pub fn save_begin(&self, fd: &impl std::os::fd::AsFd) -> Result<(u64, File), BusError> {
        let (reply, mut fds) = self.editor.call_with_fds(&SaveBegin, &[fd.as_fd()], WAIT)?;
        assert_eq!(fds.len(), 1);
        Ok((reply.ticket, File::from(fds.remove(0))))
    }

    pub fn save_end(&self, ticket: u64, keep: bool) -> Result<bool, BusError> {
        let reply = self.editor.call(&SaveEnd { ticket, keep }, WAIT)?;
        Ok(reply.saved)
    }

    pub fn discard(&self, fd: &impl std::os::fd::AsFd) -> Result<Discarded, BusError> {
        let (reply, _) = self
            .editor
            .call_with_fds(&FileDiscard, &[fd.as_fd()], WAIT)?;
        Ok(reply)
    }

    /// The file the editor gets when the person chooses `path` to edit.
    pub fn edit(&self, path: &Path) -> File {
        let (_, mut fds) = self
            .pick(Purpose::Edit, "", |t| vec![World::chose(t, path)])
            .unwrap();
        File::from(fds.remove(0))
    }

    /// The hidden copies of saves under way in `folder` (below the areas).
    pub fn copies(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.areas.join(folder))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(SAVE_PREFIX))
            .collect();
        names.sort();
        names
    }

    pub fn downloads(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.areas.join("downloads"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The editor asks for a file; this test is the Files window and answers the
    /// request with what `choose` makes of its ticket.
    pub fn pick(
        &self,
        purpose: Purpose,
        start: &str,
        choose: impl FnOnce(&str) -> Vec<Picked>,
    ) -> Result<(PickReply, Vec<OwnedFd>), BusError> {
        let call = Pick {
            purpose,
            start: start.to_owned(),
            by_path: false,
        };
        self.ask(call, purpose, choose)
    }

    /// The editor makes `call` (`pick` or `pick_ticket`); this test is the Files window,
    /// which must have been asked for `purpose`.
    pub fn ask<C>(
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

    pub fn chose(ticket: &str, path: &Path) -> Picked {
        Picked {
            ticket: ticket.to_owned(),
            choice: Some(Choice {
                uri: String::new(),
                path: path.display().to_string(),
                name: "shown name".into(),
            }),
            replace: false,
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

pub fn refused<T: std::fmt::Debug>(outcome: Result<T, BusError>, code: u32) -> bool {
    matches!(outcome, Err(BusError::Remote(ErrorCode::Service(c))) if c == code)
}

pub fn denied<T: std::fmt::Debug>(outcome: Result<T, BusError>) -> bool {
    matches!(outcome, Err(BusError::Remote(ErrorCode::PermissionDenied)))
}

pub fn read(file: &mut File) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map(|_| bytes)
}
