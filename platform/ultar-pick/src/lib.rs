//! An app's way to a file the person chooses (`docs/integration/file-picker.md`): the app
//! asks the launcher (`launcher.pick`), the launcher starts the Files window as the picker
//! and hands the chosen file over **open**. The app gets no path and needs no file area.
//!
//! * [`Picker`] asks on a thread of its own and keeps the answers until the app's loop
//!   takes them ([`Picker::take`]) – the person may take minutes to choose.
//! * [`Kept`] is a file that was handed over and that a document lives in: saving goes
//!   through the launcher, which makes a copy beside the file and moves it onto the file
//!   only when it is whole (`launcher.save_begin`, `save_end`) – a save that breaks off
//!   leaves the file as it was. A new file the app does not want is removed again.
//! * [`Saves`] does that on a thread of its own, so the window never waits for the launcher.
//! * [`Openings`] brings an address the app is asked to open while it runs already.
//! * [`offer`] and [`Offering`]: the app offers the file it shows for handing over to
//!   another device. It proves which file it means with its open descriptor; the offer
//!   id is what it reports as its activity's file (`docs/integration/ultar-mesh.md`).
//! * [`save_start`] is the place "save as" starts at, [`read_bounded`] reads a document
//!   from a file that was handed over.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::messages::launcher::{
    FileDiscard, FileOffer, Pick, SaveBegin, SaveEnd, PICK_CALL_SECONDS,
};
use ultar_bus::{Client, ClientOptions};

mod apart;
mod openings;

pub use apart::{Ended, Next, Saves};
pub use openings::Openings;

/// Longest wait for each of the launcher's two answers when a file is saved. It moves the
/// copy and syncs the folder, which takes a while on a busy or slow storage; the windows
/// save on a thread of their own ([`Saves`]).
const SAVE_TIME: Duration = Duration::from_secs(20);
/// Longest wait for the launcher when a new file is given back (on the window's thread).
const DISCARD_TIME: Duration = Duration::from_secs(5);
/// Longest wait for the launcher when the shown file is offered (best effort, on the
/// window's thread).
const OFFER_TIME: Duration = Duration::from_millis(300);
/// The bus identity of the service that sends files to the person's devices.
pub const SENDER: &str = "system.mesh";

/// A file that was handed over open, and that a document may live in from then on.
pub struct Kept {
    file: File,
    bus: Option<Client>,
}

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kept").field("file", &self.file).finish()
    }
}

impl From<File> for Kept {
    /// A file without a launcher behind it (tests, a window without a bus): saved in place.
    fn from(file: File) -> Kept {
        Kept::new(file, None)
    }
}

impl Kept {
    /// `file`, saved through the launcher reached over `bus` (`None`: in place, see
    /// [`rewrite`]).
    pub fn new(file: File, bus: Option<Client>) -> Kept {
        Kept { file, bus }
    }

    /// The open file.
    pub fn file(&self) -> &File {
        &self.file
    }

    /// Whether the file was handed over for reading only: the person chose it to edit, and it
    /// lies where nothing can be written (a drive, a file without the right). The app shows
    /// it and saves into a new file ("save as"). What the descriptor itself allows decides.
    pub fn read_only(&self) -> bool {
        rustix::fs::fcntl_getfl(&self.file)
            .is_ok_and(|flags| (flags & rustix::fs::OFlags::ACCMODE) == rustix::fs::OFlags::RDONLY)
    }

    /// Names this very file (device and inode): it changes when the app shows another
    /// file, and after a save, which replaces the file.
    pub fn key(&self) -> Option<String> {
        file_key(&self.file)
    }

    /// The open file alone (an app that only reads).
    pub fn into_file(self) -> File {
        self.file
    }

    /// Replaces what the file holds by `bytes`, whole or not at all: the launcher makes a
    /// copy beside the file, `bytes` are written and synced there, and only then the copy
    /// is moved onto the file in one step. When anything fails the file is as it was.
    pub fn save(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let Some(bus) = &self.bus else {
            return rewrite(&self.file, bytes);
        };
        let refused = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let (begun, mut fds) = bus
            .call_with_fds(&SaveBegin, &[self.file.as_fd()], SAVE_TIME)
            .map_err(|_| refused())?;
        let copy = fds.pop().filter(|_| fds.is_empty()).map(File::from);
        let copy = copy.ok_or_else(refused)?;
        let written = (&copy).write_all(bytes).and_then(|()| copy.sync_all());
        let end = SaveEnd {
            ticket: begun.ticket,
            keep: written.is_ok(),
        };
        let ended = bus.call(&end, SAVE_TIME);
        written?;
        if !ended.is_ok_and(|end| end.saved) {
            // the answer may have been lost after the copy was moved: then the copy is the
            // file, and only with it can the next save find its place. The save still
            // counts as failed, so the document stays unsaved and nothing is claimed.
            if replaced(&self.file, &copy) {
                self.file = copy;
            }
            return Err(refused());
        }
        // the copy is the file now
        self.file = copy;
        Ok(())
    }

    /// The app does not save into this new file ("save as" with a name it cannot write):
    /// the launcher removes it again, as long as it is empty.
    pub fn discard(self) {
        if let Some(bus) = &self.bus {
            let _ = bus.call_with_fds(&FileDiscard, &[self.file.as_fd()], DISCARD_TIME);
        }
    }
}

/// Whether `copy` took the place of `file`: the old file has no name any more, the copy has.
fn replaced(file: &File, copy: &File) -> bool {
    use std::os::unix::fs::MetadataExt;
    let named = |f: &File| f.metadata().map(|m| m.nlink() > 0);
    matches!((named(file), named(copy)), (Ok(false), Ok(true)))
}

/// Names the open `file` itself (device and inode), for [`Offering::id`].
pub fn file_key(file: &File) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata().ok()?;
    Some(format!("file:{}:{}", meta.dev(), meta.ino()))
}

/// Tells the device mesh what the app shows (`mesh.set_activity`), so the person can
/// continue it on another device: `uri` is the place in the app, `file` the launcher's
/// offer of the shown file ([`offer`]). Best effort and without waiting (the mesh service may
/// be asleep and is started by the call); without the mesh nothing happens.
pub fn report(bus: &Client, app: &str, title: &str, uri: Option<&str>, file: Option<String>) {
    use ultar_bus::messages::mesh::{Activity, SetActivity};
    let activity = Activity {
        app: app.to_owned(),
        title: title.to_owned(),
        uri: uri.map(str::to_owned),
        file,
    };
    let set = SetActivity {
        activity: Some(activity),
    };
    let _ = bus.tell(&set);
}

/// Offers the app's open `file` for handing over to another device: the launcher checks
/// that it is a file the person chose for this app and answers with the offer's id – what
/// the app reports as its activity's file. `None`: no offer (no launcher, not such a file).
/// The offer gives nothing until the person asks to hand over.
pub fn offer(bus: &Client, file: &File) -> Option<String> {
    let call = FileOffer {
        service: SENDER.to_owned(),
    };
    let offered = bus.call_with_fds(&call, &[file.as_fd()], OFFER_TIME);
    offered.ok().map(|(offer, _)| offer.offer)
}

/// The offer of the file an app shows; the launcher is asked again only when the app
/// shows another file.
#[derive(Default)]
pub struct Offering {
    shown: Option<String>,
    id: Option<String>,
}

impl Offering {
    /// The offer's id for the file the app shows now. `shown` names that file for the app
    /// (its address or name; `None`: nothing to offer), `open` opens it when it has to be
    /// offered.
    pub fn id(
        &mut self,
        bus: &Client,
        shown: Option<&str>,
        open: impl FnOnce() -> Option<File>,
    ) -> Option<String> {
        if self.shown.as_deref() != shown {
            self.shown = shown.map(str::to_owned);
            self.id = shown.and_then(|_| open()).and_then(|f| offer(bus, &f));
        }
        self.id.clone()
    }
}

pub use ultar_bus::messages::filepick::Purpose;

/// What asking the person for a file led to.
#[derive(Debug)]
pub enum Picked {
    /// The chosen file and its name: open for reading ([`Purpose::File`]), or for reading
    /// and writing ([`Purpose::Edit`]; for reading only where nothing can be written,
    /// [`Kept::read_only`]).
    Open(Kept, String),
    /// The new file to save into ([`Purpose::Save`]), open for writing, and its name.
    Save(Kept, String),
    /// No file could be handed over (no bus, no right, not a file of the person).
    Failed,
}

/// Asks the person for a file through the launcher. Cancelling gives no answer at all.
pub struct Picker {
    bus: Option<Client>,
    answers: Sender<Picked>,
    arrived: Receiver<Picked>,
}

impl Picker {
    /// A picker that asks over `bus` (`None`: every question fails at once).
    pub fn new(bus: Option<Client>) -> Self {
        let (answers, arrived) = channel();
        Self {
            bus,
            answers,
            arrived,
        }
    }

    /// A picker with a bus connection of its own at `socket`, named `app_id`.
    pub fn connect(socket: Option<&Path>, app_id: &str) -> Self {
        Self::new(socket.and_then(|s| Client::connect(s, ClientOptions::named(app_id)).ok()))
    }

    /// Whether there is a launcher to ask at all.
    pub fn available(&self) -> bool {
        self.bus.is_some()
    }

    /// The bus connection the picker asks over.
    pub fn bus(&self) -> Option<&Client> {
        self.bus.as_ref()
    }

    /// The launcher's answer; `None`: the person chose nothing.
    fn call(bus: &Client, purpose: Purpose, start: String) -> Option<Picked> {
        let wait = Duration::from_secs(PICK_CALL_SECONDS);
        let ask = Pick {
            purpose,
            start,
            by_path: false,
        };
        let Ok((reply, mut fds)) = bus.call_with_fds(&ask, &[], wait) else {
            return Some(Picked::Failed);
        };
        let name = reply.name?;
        let kept = |fd| Kept::new(File::from(fd), Some(bus.clone()));
        let picked = match fds.pop() {
            Some(fd) if fds.is_empty() && purpose == Purpose::Save => Picked::Save(kept(fd), name),
            Some(fd) if fds.is_empty() => Picked::Open(kept(fd), name),
            _ => Picked::Failed,
        };
        Some(picked)
    }

    /// Asks for a file (`purpose`: [`Purpose::File`], [`Purpose::Edit`] or
    /// [`Purpose::Save`]) with the window starting at `start` (a `files://` place; empty:
    /// the documents). Returns at once; the answer is taken with [`Picker::take`].
    pub fn ask(&self, purpose: Purpose, start: String) {
        self.ask_with(purpose, start, false);
    }

    /// Like [`Picker::ask`], but cancelling answers too, as [`Picked::Failed`]: for an app that
    /// must answer someone else either way (the browser answers the page's file field).
    pub fn ask_answered(&self, purpose: Purpose, start: String) {
        self.ask_with(purpose, start, true);
    }

    fn ask_with(&self, purpose: Purpose, start: String, cancel_answers: bool) {
        let Some(bus) = self.bus.clone() else {
            let _ = self.answers.send(Picked::Failed);
            return;
        };
        let answers = self.answers.clone();
        let work = move || match Self::call(&bus, purpose, start) {
            Some(picked) => {
                let _ = answers.send(picked);
            }
            None if cancel_answers => {
                let _ = answers.send(Picked::Failed);
            }
            None => {}
        };
        let asking = std::thread::Builder::new().name("ultar-pick".into());
        if asking.spawn(work).is_err() {
            let _ = self.answers.send(Picked::Failed);
        }
    }

    /// The next answer that arrived, if any.
    pub fn take(&self) -> Option<Picked> {
        self.arrived.try_recv().ok()
    }
}

/// Where "save as" starts: the documents, suggesting `name`.
pub fn save_start(name: &str) -> String {
    let mut start = String::from("files://documents/");
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            start.push(char::from(b));
        } else {
            start.push_str(&format!("%{b:02X}"));
        }
    }
    start
}

/// Everything `file` holds, from where it stands; `None` when that is more than `most`
/// bytes (nothing bigger is ever read into memory).
pub fn read_bounded(file: &mut impl Read, most: u64) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    file.take(most.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= most).then_some(bytes))
}

/// Replaces what the open `file` holds by `bytes`, in place. Not atomic – a failure in the
/// middle leaves the file short; with a launcher [`Kept::save`] is used instead.
pub fn rewrite(mut file: &File, bytes: &[u8]) -> std::io::Result<()> {
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_in(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ultar-pick-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_default();
        dir.join("doc.txt")
    }

    #[test]
    fn save_as_starts_in_the_documents_with_the_name_suggested() {
        assert_eq!(save_start(""), "files://documents/");
        assert_eq!(save_start("a b.txt"), "files://documents/a%20b.txt");
        assert_eq!(
            save_start("../x?pick=1"),
            "files://documents/..%2Fx%3Fpick%3D1"
        );
        assert_eq!(save_start("م.txt"), "files://documents/%D9%85.txt");
    }

    #[test]
    fn nothing_bigger_than_the_bound_is_read() {
        let mut exact: &[u8] = b"12345";
        assert_eq!(
            read_bounded(&mut exact, 5).ok(),
            Some(Some(b"12345".to_vec()))
        );
        let mut bigger: &[u8] = b"123456";
        assert_eq!(read_bounded(&mut bigger, 5).ok(), Some(None));
    }

    #[test]
    fn a_shorter_text_replaces_a_longer_one_in_the_same_open_file() {
        let path = file_in("rewrite");
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        let Ok(file) = made else {
            panic!("create");
        };
        assert!(rewrite(&file, b"a long first text").is_ok());
        assert!(rewrite(&file, b"short").is_ok());
        assert_eq!(std::fs::read(&path).unwrap_or_default(), b"short");
        assert!(!Kept::from(file).read_only());
        // a file that was handed over for reading only cannot be saved into
        let Ok(read_only) = File::open(&path) else {
            panic!("open");
        };
        assert!(rewrite(&read_only, b"x").is_err());
        assert!(Kept::from(read_only).read_only());
        assert_eq!(std::fs::read(&path).unwrap_or_default(), b"short");
    }

    #[test]
    fn without_a_bus_every_question_fails_at_once() {
        let picker = Picker::connect(None, "org.ultar.test");
        assert!(!picker.available());
        assert!(picker.take().is_none());
        picker.ask(Purpose::File, String::new());
        assert!(matches!(picker.take(), Some(Picked::Failed)));
        assert!(picker.take().is_none());
    }
}
