//! Open files handed over by the launcher (part of the launcher's contract, see
//! [`super::launcher`]): the launcher is the one service that reaches the person's file
//! areas. It opens exactly one file and passes the **open descriptor** with its answer
//! (`pass_fd` in the bus policy); the receiver gets no path and no access to the areas.
//!
//! * The device mesh sends and receives files this way ([`FileSend`], [`FileReceive`],
//!   [`FileKeep`]). These three need the pseudo method [`FILES_METHOD`] as well, so a
//!   policy line that names a call by mistake does not make its caller one who reads the
//!   person's files.
//! * An app asks the person for a file ([`Pick`]): the launcher starts the Files window
//!   as the picker, waits for its answer (`files.picked`, which only Files may publish)
//!   and hands the chosen file over – read-only, or for "save as" a file it just made.
//!
//! Never a folder, never a link, never an existing file for writing.

use super::filepick::Purpose;
use super::launcher::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Pseudo method a caller of `file_send`, `file_receive` and `file_keep` must hold
/// besides the call itself.
pub const FILES_METHOD: &str = "files";
/// Longest place a caller may name (bytes).
pub const MAX_PLACE: usize = 2048;
/// Longest name of a file that is made (characters).
pub const MAX_FILE_NAME: usize = 120;
/// Largest file that is handed over for sending or made for receiving (4 GiB).
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Most files one caller may be receiving at once.
pub const MAX_RECEIVING: usize = 8;
/// Most apps that may be waiting for the person's choice at once.
pub const MAX_PICKS: usize = 8;
/// How long the launcher waits for the person to choose (seconds).
pub const PICK_SECONDS: u64 = 600;
/// How long a caller of [`Pick`] waits for the answer.
pub const PICK_CALL_SECONDS: u64 = PICK_SECONDS + 15;
/// The area received files are made in.
pub const RECEIVE_AREA: &str = "downloads";

/// Whether `name` can be the name of a file the launcher makes: one path part, not
/// hidden, no control character, at most [`MAX_FILE_NAME`] characters.
pub fn file_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_FILE_NAME
        && name.len() <= 255
        && !name.starts_with('.')
        && name.trim() == name
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

/// `launcher.file_send`: opens the file at `place` for reading only. The answer carries
/// one descriptor (`O_RDONLY`). `place` is a `files://<area>/<path>` URI or the file's
/// path below the areas (`/areas/<area>/…` as an app sees it, or the device's own path);
/// it must name a regular file of one of the person's areas, reached without any link.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileSend {
    /// The file.
    pub place: String,
}

/// Reply to [`FileSend`], beside the open descriptor.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileSendReply {
    /// The file's name (data).
    pub name: String,
    /// Its size in bytes when it was opened.
    pub size: u64,
}

/// `launcher.file_receive`: makes a new, hidden part file in the area [`RECEIVE_AREA`]
/// for a file of `size` bytes that shall be called `name`. The answer carries one
/// descriptor for writing only. Nothing is overwritten and nothing shows under `name`
/// until [`FileKeep`] says the file is complete.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileReceive {
    /// The name the file shall get ([`file_name_ok`]).
    pub name: String,
    /// Its size in bytes (at most [`MAX_FILE_BYTES`]).
    pub size: u64,
}

/// Reply to [`FileReceive`], beside the open descriptor.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileReceiveReply {
    /// Names this file in [`FileKeep`].
    pub ticket: u64,
}

/// `launcher.file_keep`: ends a [`FileReceive`]. `keep`: the part file has exactly the
/// announced size and gets its name (a free one: `name (2).ext` when `name` is taken);
/// otherwise, and with `keep = false`, it is removed.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileKeep {
    /// The ticket of [`FileReceiveReply`].
    pub ticket: u64,
    /// Keep the file (it arrived whole) or remove it.
    pub keep: bool,
}

/// Reply to [`FileKeep`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileKeepReply {
    /// The `files://` URI of the kept file; `None`: it was removed.
    pub uri: Option<String>,
}

/// `launcher.pick`: asks the person to choose a file in the Files window and hands the
/// chosen file over as one open descriptor – [`Purpose::File`]: for reading only;
/// [`Purpose::Save`]: a file the launcher just made (it did not exist), for writing only.
/// [`Purpose::Folder`] is refused: no folder is ever handed over. The call is answered
/// when the person chose, cancelled or closed the window, at the latest after
/// [`PICK_SECONDS`]. One app waits for one choice at a time.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Pick {
    /// What to choose.
    pub purpose: Purpose,
    /// Where the window starts: a `files://` place without a query; for
    /// [`Purpose::Save`] its last part is the name to suggest. Empty: the documents.
    pub start: String,
}

/// Reply to [`Pick`]; with a choice, beside the open descriptor.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PickReply {
    /// The shown name of what was chosen (data); `None`: cancelled – no descriptor.
    pub name: Option<String>,
}

macro_rules! launcher_call {
    ($call:ty, $method:literal, $reply:ty) => {
        impl Message for $call {
            const VERSION: u16 = 1;
        }
        impl Message for $reply {
            const VERSION: u16 = 1;
        }
        impl Call for $call {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
            type Reply = $reply;
        }
    };
}

launcher_call!(FileSend, "file_send", FileSendReply);
launcher_call!(FileReceive, "file_receive", FileReceiveReply);
launcher_call!(FileKeep, "file_keep", FileKeepReply);
launcher_call!(Pick, "pick", PickReply);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_made_file_has_a_plain_visible_name() {
        for good in ["notes.txt", "Bericht (2).docx", "ملاحظات.txt", "a"] {
            assert!(file_name_ok(good), "{good}");
        }
        let long = "a".repeat(MAX_FILE_NAME + 1);
        for bad in [
            "", ".", "..", ".hidden", "a/b", "a\\b", "c:x", " a", "a ", "a\nb", "a\0", &long,
        ] {
            assert!(!file_name_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_calls_belong_to_the_launcher() {
        assert_eq!(FileSend::SERVICE, "launcher");
        assert_eq!(FileSend::METHOD, "file_send");
        assert_eq!(FileReceive::METHOD, "file_receive");
        assert_eq!(FileKeep::METHOD, "file_keep");
        assert_eq!(Pick::METHOD, "pick");
        const { assert!(PICK_CALL_SECONDS > PICK_SECONDS) };
    }
}
