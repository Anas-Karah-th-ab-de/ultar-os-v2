//! Handing a downloaded file to another app ("Show in folder" opens the Files app with the
//! file selected). In its cell the browser has no other program: it asks the launcher
//! (`launcher.show_file`, [`BusFiles`]), which opens Files for a file of the browser's own
//! areas only. Without the bus the Files app is started as `<program> --select <file>`.
//! When it cannot be shown the user is told so – nothing pretends to have worked.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Why a file could not be handed over.
#[derive(Debug)]
pub enum HandoffError {
    /// The app is not installed.
    Missing,
    /// Starting it failed.
    Start(std::io::Error),
    /// The launcher did not show it (the file is gone, no answer).
    Refused,
}

impl HandoffError {
    /// The message for the person.
    pub fn key(&self) -> &'static str {
        match self {
            HandoffError::Missing => "web.handoff.missing",
            HandoffError::Start(_) | HandoffError::Refused => "web.handoff.failed",
        }
    }
}

impl fmt::Display for HandoffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HandoffError::Missing => f.write_str("files app not installed"),
            HandoffError::Start(e) => write!(f, "files app could not start: {e}"),
            HandoffError::Refused => f.write_str("the launcher did not show the file"),
        }
    }
}

impl std::error::Error for HandoffError {}

/// Shows files in another app.
pub trait Handoff {
    /// Shows `file` in its folder.
    fn show_in_folder(&mut self, file: &Path) -> Result<(), HandoffError>;
    /// Why the last file was not shown, when that is known only later (asked every turn).
    fn failed(&mut self) -> Option<HandoffError> {
        None
    }
}

/// The Files app as a program.
#[derive(Debug, Clone)]
pub struct FilesApp {
    /// Its program.
    pub program: PathBuf,
}

impl Handoff for FilesApp {
    fn show_in_folder(&mut self, file: &Path) -> Result<(), HandoffError> {
        if !self.program.is_file() {
            return Err(HandoffError::Missing);
        }
        Command::new(&self.program)
            .arg("--select")
            .arg(file)
            .stdin(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(HandoffError::Start)
    }
}

#[cfg(feature = "bus")]
pub use bus::BusFiles;

#[cfg(feature = "bus")]
mod bus {
    use super::{Handoff, HandoffError};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{channel, Receiver, TryRecvError};
    use std::time::Duration;
    use ultar_bus::messages::launcher::{ShowFile, ERROR_UNKNOWN_APP};
    use ultar_bus::{BusError, Client, ClientOptions, ErrorCode};

    /// How long the launcher may take to start a window.
    const TIMEOUT: Duration = Duration::from_secs(20);

    /// The Files app through the launcher, asked on a thread of its own (the window goes on).
    #[derive(Debug)]
    pub struct BusFiles {
        socket: PathBuf,
        waiting: Option<Receiver<Option<HandoffError>>>,
    }

    impl BusFiles {
        /// Asks through the bus socket `socket` (`ULTAR_BUS_SOCKET` of the launcher).
        pub fn new(socket: PathBuf) -> BusFiles {
            BusFiles {
                socket,
                waiting: None,
            }
        }
    }

    fn ask(socket: &Path, place: String) -> Option<HandoffError> {
        let client = Client::connect(socket, ClientOptions::named("browser")).ok();
        let reply = client.map(|client| {
            let reply = client.call(&ShowFile { place }, TIMEOUT);
            client.close();
            reply
        });
        match reply {
            Some(Ok(reply)) if reply.shown => None,
            Some(Err(BusError::Remote(ErrorCode::Service(ERROR_UNKNOWN_APP)))) => {
                Some(HandoffError::Missing)
            }
            _ => Some(HandoffError::Refused),
        }
    }

    impl Handoff for BusFiles {
        fn show_in_folder(&mut self, file: &Path) -> Result<(), HandoffError> {
            let place = file.to_str().ok_or(HandoffError::Refused)?.to_owned();
            let (tx, rx) = channel();
            let socket = self.socket.clone();
            let work = move || {
                let _ = tx.send(ask(&socket, place));
            };
            std::thread::Builder::new()
                .name("web-files".into())
                .spawn(work)
                .map_err(HandoffError::Start)?;
            self.waiting = Some(rx);
            Ok(())
        }

        fn failed(&mut self) -> Option<HandoffError> {
            let said = match self.waiting.as_ref()?.try_recv() {
                Ok(said) => said,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Some(HandoffError::Refused),
            };
            self.waiting = None;
            said
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_files_app_is_reported() {
        let mut app = FilesApp {
            program: PathBuf::from("/nonexistent/ultar-files"),
        };
        assert!(matches!(
            app.show_in_folder(Path::new("/x")),
            Err(HandoffError::Missing)
        ));
        assert!(!HandoffError::Missing.to_string().is_empty());
        assert_eq!(HandoffError::Refused.key(), "web.handoff.failed");
    }
}
