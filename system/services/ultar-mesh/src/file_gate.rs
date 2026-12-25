//! The person's files, reached through open descriptors only (`docs/OFFEN-PLAN.md` 6.1,
//! `docs/archiv/integration/ultar-mesh.md` "Files through the launcher").
//!
//! The mesh has no access to the person's file areas. The launcher has: it opens the one
//! file that is sent (read-only) or makes the one file that is received (new, write-only;
//! when whole it lies in the folder the person chose, [`crate::inbox`], or in the
//! downloads) and hands the open descriptor over the bus (`launcher.file_send`,
//! `file_receive`, `file_keep`). The mesh reads and writes through it and never sees a
//! folder; it only names the chosen one as a `files://` place.
//!
//! The mesh cannot name a file to send. It passes on a **ticket** the launcher made when
//! the person chose the file (in the Files window or the picker); the ticket is good
//! once, for this service, for a short time.

use crate::inbox::ChosenFolder;
use std::fs::File;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::launcher::{FileKeep, FileReceive, FileSend, FILE_KEEP_ALL};
use ultar_bus::{Call, Client};

/// How long the launcher gets to open, make or name a file.
const GATE_TIME: Duration = Duration::from_secs(5);

/// A file the launcher handed over for sending.
#[derive(Debug)]
pub struct Opened {
    /// Open for reading.
    pub file: File,
    /// Its name.
    pub name: String,
    /// It lies nowhere yet: what an app showed and had not saved.
    pub draft: bool,
}

/// Whoever opens the person's files for the mesh.
pub trait FileGate: Send + Sync + std::fmt::Debug {
    /// Redeems `ticket` (made by the launcher for the file the person chose to send): the
    /// file, or the draft an app offered. `None`: nothing is handed over – no ticket, not
    /// this service's, used or too old.
    fn open(&self, ticket: &str) -> Option<Opened>;

    /// Makes a new file for `size` bytes that shall be called `name`: the open file (for
    /// writing) and its ticket for [`FileGate::keep`]. It has no name of its own yet.
    fn create(&self, name: &str, size: u64) -> Option<(File, u64)>;

    /// Ends [`FileGate::create`]: `keep` – the file arrived whole and gets its name (the
    /// answer is its `files://` URI); otherwise it is removed (`None`).
    fn keep(&self, ticket: u64, keep: bool) -> Option<String>;

    /// Removes every file [`FileGate::create`] made for this service that was not ended
    /// yet – at the service's start, for what it was receiving when it ended. `false`:
    /// the gate could not be asked.
    fn abandon_all(&self) -> bool {
        true
    }
}

/// The launcher, asked over the bus.
pub struct LauncherGate {
    client: Client,
    /// Where received files shall lie (the downloads until the person chooses).
    folder: Arc<ChosenFolder>,
}

impl std::fmt::Debug for LauncherGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LauncherGate")
    }
}

/// The one descriptor of an answer, as a file that really is a plain file.
fn one_file(mut fds: Vec<OwnedFd>) -> Option<File> {
    let fd = fds.pop().filter(|_| fds.is_empty())?;
    let file = File::from(fd);
    file.metadata().ok()?.is_file().then_some(file)
}

impl LauncherGate {
    /// The launcher reached through `client`; received files go to the downloads.
    pub fn new(client: Client) -> Self {
        Self {
            client,
            folder: Arc::default(),
        }
    }

    /// Received files go to the folder `folder` holds (as it is when each one arrives).
    #[must_use]
    pub fn with_folder(mut self, folder: Arc<ChosenFolder>) -> Self {
        self.folder = folder;
        self
    }

    fn file<C: Call>(&self, call: &C) -> Option<(File, C::Reply)> {
        // any error – no launcher, no right, not a file of the person – is "no file"
        let (reply, fds) = self.client.call_with_fds(call, &[], GATE_TIME).ok()?;
        Some((one_file(fds)?, reply))
    }
}

impl FileGate for LauncherGate {
    fn open(&self, ticket: &str) -> Option<Opened> {
        let call = FileSend {
            ticket: ticket.to_owned(),
        };
        self.file(&call).map(|(file, reply)| Opened {
            file,
            name: reply.name,
            draft: reply.draft,
        })
    }

    fn create(&self, name: &str, size: u64) -> Option<(File, u64)> {
        let call = FileReceive {
            name: name.to_owned(),
            size,
            folder: self.folder.place(),
        };
        self.file(&call).map(|(file, reply)| (file, reply.ticket))
    }

    fn keep(&self, ticket: u64, keep: bool) -> Option<String> {
        let reply = self
            .client
            .call(&FileKeep { ticket, keep }, GATE_TIME)
            .ok()?;
        reply.uri
    }

    fn abandon_all(&self) -> bool {
        let call = FileKeep {
            ticket: FILE_KEEP_ALL,
            keep: false,
        };
        self.client.call(&call, GATE_TIME).is_ok()
    }
}
