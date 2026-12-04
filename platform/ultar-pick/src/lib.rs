//! An app's way to a file the person chooses (`docs/integration/file-picker.md`): the app
//! asks the launcher (`launcher.pick`), the launcher starts the Files window as the picker
//! and hands the chosen file over **open**. The app gets no path and needs no file area.
//!
//! * [`Picker`] asks on a thread of its own and keeps the answers until the app's loop
//!   takes them ([`Picker::take`]) – the person may take minutes to choose.
//! * [`save_start`] is the place "save as" starts at, [`read_bounded`] and [`rewrite`]
//!   are how a document is read from and saved into a file that was handed over.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::messages::launcher::{Pick, PICK_CALL_SECONDS};
use ultar_bus::{Client, ClientOptions};

pub use ultar_bus::messages::filepick::Purpose;

/// What asking the person for a file led to.
#[derive(Debug)]
pub enum Picked {
    /// The chosen file and its name: open for reading ([`Purpose::File`]), or for reading
    /// and writing ([`Purpose::Edit`]).
    Open(File, String),
    /// The new file to save into ([`Purpose::Save`]), open for writing, and its name.
    Save(File, String),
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

    /// The launcher's answer; `None`: the person chose nothing.
    fn call(bus: &Client, purpose: Purpose, start: String) -> Option<Picked> {
        let wait = Duration::from_secs(PICK_CALL_SECONDS);
        let Ok((reply, mut fds)) = bus.call_with_fds(&Pick { purpose, start }, &[], wait) else {
            return Some(Picked::Failed);
        };
        let name = reply.name?;
        let picked = match fds.pop() {
            Some(fd) if fds.is_empty() && purpose == Purpose::Save => {
                Picked::Save(File::from(fd), name)
            }
            Some(fd) if fds.is_empty() => Picked::Open(File::from(fd), name),
            _ => Picked::Failed,
        };
        Some(picked)
    }

    /// Asks for a file (`purpose`: [`Purpose::File`], [`Purpose::Edit`] or
    /// [`Purpose::Save`]) with the window starting at `start` (a `files://` place; empty:
    /// the documents). Returns at once; the answer is taken with [`Picker::take`].
    pub fn ask(&self, purpose: Purpose, start: String) {
        let Some(bus) = self.bus.clone() else {
            let _ = self.answers.send(Picked::Failed);
            return;
        };
        let answers = self.answers.clone();
        let work = move || {
            if let Some(picked) = Self::call(&bus, purpose, start) {
                let _ = answers.send(picked);
            }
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

/// Replaces what the open `file` holds by `bytes`. Not atomic: an app that was handed a
/// file has no path to rename a finished copy over.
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
        // a file that was handed over for reading only cannot be saved into
        let Ok(read_only) = File::open(&path) else {
            panic!("open");
        };
        assert!(rewrite(&read_only, b"x").is_err());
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
