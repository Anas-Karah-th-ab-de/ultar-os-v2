//! Open files handed over by the launcher (part of the launcher's contract, see
//! [`super::launcher`]): the launcher is the one service that reaches the person's file
//! areas. It opens exactly one file and passes the **open descriptor** with its answer
//! (`pass_fd` in the bus policy); the receiver gets no path and no access to the areas.
//!
//! * The device mesh sends and receives files this way ([`FileSend`], [`FileReceive`],
//!   [`FileKeep`]). These three need the pseudo method [`FILES_METHOD`] as well, so a
//!   policy line that names a call by mistake does not make its caller one who reads the
//!   person's files.
//! * A file is sent only when the person chose it: the choice is made in the Files
//!   window ([`FileTicket`], Files' own call) or in the picker ([`PickTicket`]), and the
//!   launcher answers it with a **ticket** – short-lived, usable once, bound to that one
//!   file and to the service that may send it. [`FileSend`] takes nothing but a ticket.
//! * An app that shows a file the person chose for it – handed over by the picker, or the
//!   one it was started to open – may offer **that file** for handing over to another
//!   device ([`FileOffer`]). It proves which file it means with its open descriptor; it
//!   cannot name a place. The offer gives nothing until the person asks to hand over
//!   ([`FileOfferArm`], the shell's call): then the sending service redeems it once. What
//!   it changed and has not saved it offers as a **draft** ([`FileOffer::draft`]): a sealed
//!   copy in memory, bound to the same rules.
//! * Saving into a file that was handed over goes through a copy the launcher makes
//!   beside it and moves onto it when it is whole ([`SaveBegin`], [`SaveEnd`]); a new
//!   file "save as" made and the app does not want is removed again ([`FileDiscard`]).
//! * An app asks the person for a file ([`Pick`]): the launcher starts the Files window
//!   as the picker, waits for its answer (`files.picked`, which only Files may publish)
//!   and hands the chosen file over – read-only, for "save as" a file it just made, or,
//!   to edit, the chosen existing file for reading and writing.
//!
//! Never a folder, never a link, never a file the person did not choose.

use super::filepick::{Choice, Purpose};
use super::launcher::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Pseudo method a caller of `file_send`, `file_receive` and `file_keep` must hold
/// besides the call itself.
pub const FILES_METHOD: &str = "files";
/// Pseudo method a caller of `file_ticket` must hold besides the call itself: it speaks
/// for the person's choice (the Files window).
pub const CHOICE_METHOD: &str = "choice";
/// How long a ticket for sending a file is good (seconds).
pub const TICKET_SECONDS: u64 = 60;
/// Most tickets that may be waiting to be used at once.
pub const MAX_TICKETS: usize = 16;
/// Most files one app may offer for handing over; the launcher remembers as many as chosen for
/// the app, and those of one choice of several (`filepick::MAX_SEVERAL`) – the oldest is forgotten.
pub const MAX_CHOSEN: usize = 16;
/// Most files that may be offered at once, by all apps together.
pub const MAX_OFFERS: usize = 64;
/// Largest draft an app may offer ([`FileOffer::draft`]).
pub const MAX_DRAFT_BYTES: u64 = 32 * 1024 * 1024;
/// Most saves into handed-over files one app may have under way.
pub const MAX_SAVING: usize = 4;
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

/// `launcher.file_ticket`: the person chose the file at `place` to be sent by `service`
/// ("Send to device" in the Files window). The launcher opens it for reading only and
/// keeps it open under a ticket that `service` alone can redeem, once, within
/// [`TICKET_SECONDS`] ([`FileSend`]). `place` is a `files://<area>/<path>` URI or the
/// file's path below the areas (`/areas/<area>/…` as an app sees it, or the device's own
/// path); it must name a regular file of one of the person's areas, reached without any
/// link. `service` must hold [`FILES_METHOD`] and is never the caller itself.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileTicket {
    /// The file.
    pub place: String,
    /// The bus identity of the service that will send it (`system.mesh`).
    pub service: String,
}

/// A ticket for one chosen file (reply to [`FileTicket`], part of [`PickTicketReply`]).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Ticket {
    /// What the sending service hands to [`FileSend`] (32 hex digits).
    pub ticket: String,
    /// The file's name (data).
    pub name: String,
}

/// `launcher.pick_ticket`: asks the person to choose a file in the Files window (as
/// [`Pick`] does) and answers with a ticket for `service` instead of a descriptor: the
/// caller never holds the file, it can only have it sent. Bounds as for [`Pick`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PickTicket {
    /// The bus identity of the service that will send the file (`system.mesh`).
    pub service: String,
    /// Where the window starts (as [`Pick::start`]).
    pub start: String,
}

/// Reply to [`PickTicket`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PickTicketReply {
    /// The ticket of what was chosen; `None`: cancelled.
    pub chosen: Option<Ticket>,
}

/// `launcher.pick_place`: asks the person for a file or a folder in the Files window (as
/// [`Pick`] does) and answers with the **place** – for Settings alone, whose settings name
/// places the device's services follow (bus policy). Nothing is opened and no descriptor goes
/// along. Bounds as for [`Pick`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PickPlace {
    /// [`Purpose::File`] or [`Purpose::Folder`].
    pub purpose: Purpose,
    /// Where the window starts (as [`Pick::start`]).
    pub start: String,
}

/// Reply to [`PickPlace`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PickPlaceReply {
    /// What was chosen; `None`: cancelled.
    pub choice: Option<Choice>,
}

/// `launcher.file_send`: redeems a ticket. The answer carries the one descriptor
/// (`O_RDONLY`) of the file the person chose when the ticket was made. A ticket is good
/// once, for the service it was made for, until its time is over; anything else – no
/// ticket, another service's, a used or an old one – gives nothing. No place can be named.
/// An app's offer ([`Offer::offer`]) is redeemed the same way, once per [`FileOfferArm`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileSend {
    /// The ticket ([`Ticket::ticket`]).
    pub ticket: String,
}

/// Reply to [`FileSend`], beside the open descriptor.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileSendReply {
    /// The file's name (data).
    pub name: String,
    /// Its size in bytes when it was opened.
    pub size: u64,
    /// It lies nowhere yet: what an app showed and had not saved ([`FileOffer::draft`]).
    /// (Version 2)
    pub draft: bool,
}

/// `launcher.file_receive`: makes a new, hidden part file in the area [`RECEIVE_AREA`]
/// for a file of `size` bytes that shall be called `name`. The answer carries one
/// descriptor for writing only. Nothing is overwritten and nothing shows under `name`
/// until [`FileKeep`] says the file is complete; then it gets its name in `folder`, the
/// folder of the person's areas the person chose for received files – in the downloads when
/// none is named or that folder is not there (any more).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileReceive {
    /// The name the file shall get ([`file_name_ok`]).
    pub name: String,
    /// Its size in bytes (at most [`MAX_FILE_BYTES`]).
    pub size: u64,
    /// Where it shall lie: a folder of the person's areas as `files://<area>/<folder>/…`
    /// (`mesh.set_inbox`, [`crate::messages::mesh_received::inbox_ok`]); empty: the
    /// downloads.
    pub folder: String,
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
///
/// [`FILE_KEEP_ALL`] with `keep = false` removes every part file the caller still has open
/// – a receiving service sends it when it starts, so a file it was receiving when it ended
/// does not stay hidden in the downloads until the launcher restarts or 24 hours pass.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileKeep {
    /// The ticket of [`FileReceiveReply`].
    pub ticket: u64,
    /// Keep the file (it arrived whole) or remove it.
    pub keep: bool,
}

/// The ticket of [`FileKeep`] that names all part files of the caller (no
/// [`FileReceive`] gets it; only with `keep = false`).
pub const FILE_KEEP_ALL: u64 = 0;

/// Reply to [`FileKeep`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileKeepReply {
    /// The `files://` URI of the kept file; `None`: it was removed.
    pub uri: Option<String>,
}

/// `launcher.pick`: asks the person to choose a file in the Files window and hands the
/// chosen file over as one open descriptor – [`Purpose::File`]: for reading only;
/// [`Purpose::Save`]: a file the launcher just made (it did not exist), for writing only;
/// [`Purpose::Edit`]: exactly the chosen, existing regular file, for reading and writing
/// (no other file, no folder, no link is followed).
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
    /// The app works with paths in the areas of its own manifest (Ultar Office): a choice its
    /// cell shows is answered with [`PickReply::path`], without a descriptor. For
    /// [`Purpose::Save`] only places of its own areas are offered and the launcher makes no
    /// file; any other existing file comes as a descriptor for reading. (Version 2)
    pub by_path: bool,
}

/// Reply to [`Pick`]; with a choice, beside the open descriptor.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PickReply {
    /// The shown name of what was chosen (data); `None`: cancelled – no descriptor.
    pub name: Option<String>,
    /// [`Pick::by_path`] only: the chosen file as the caller's cell shows it (`/areas/…`), when
    /// it lies in an area the caller's manifest declares; no descriptor then. (Version 2)
    pub path: Option<String>,
}

/// `launcher.file_offer`, with **one descriptor**: the app offers the file it shows for
/// handing over by `service`. The descriptor must be open on a regular file the person
/// chose for this app (the launcher compares device and inode with the file it reaches
/// itself at each such place), or on one in an area the app has itself ([`FileOffer::place`]).
/// A file has one offer (a new one replaces it), an app at most [`MAX_CHOSEN`]. The offer is
/// redeemed with [`FileSend`], and only after [`FileOfferArm`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileOffer {
    /// The bus identity of the service that will send the file (`system.mesh`).
    pub service: String,
    /// The app shows something it has not saved: the descriptor is then a **sealed** copy in
    /// memory of what a save would write (at most [`MAX_DRAFT_BYTES`]), and this is the name
    /// it shall get on the other device ([`file_name_ok`]). An app has one draft; a new one
    /// replaces it. (Version 2)
    pub draft: Option<String>,
    /// Where the file lies when nobody chose it one by one, but the app has its area itself
    /// (`files` of its signed manifest) – the next song of an album: its address
    /// (`files://media-music/a.mp3`). The descriptor stays the proof: the offer counts only when
    /// the launcher reaches the very same file there. Without a descriptor: the place the person
    /// chose for the app to save at ([`Pick::by_path`]), where it makes the file itself; what lies
    /// there when the person hands over is what goes. (Version 2)
    pub place: Option<String>,
}

/// Reply to [`FileOffer`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Offer {
    /// What the app reports as its activity's file; the sending service hands it to
    /// [`FileSend`] (32 hex digits).
    pub offer: String,
    /// The file's name (data).
    pub name: String,
}

/// `launcher.file_offer_arm`: the person asked to hand over what is in front (the shell's
/// gesture, the helper on the person's word). For [`TICKET_SECONDS`] one offer can be
/// redeemed, once.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileOfferArm;

/// Reply to [`FileOfferArm`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Armed {
    /// How long an offer can be redeemed (seconds).
    pub seconds: u64,
}

/// `launcher.file_discard`, with **one descriptor**: removes the new file "save as" made
/// for this app, when the app does not save into it (a name it cannot write). Only a file
/// the launcher made for this caller, and only while it is still empty.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileDiscard;

/// Reply to [`FileDiscard`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Discarded {
    /// The file is gone (`false`: it was not empty and stays).
    pub removed: bool,
}

/// `launcher.save_begin`, with **one descriptor** of a file the person chose for this app:
/// the launcher makes a hidden copy-to-be beside it and answers with its descriptor, for
/// writing only. The file itself is untouched until [`SaveEnd`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SaveBegin;

/// Reply to [`SaveBegin`], beside the open descriptor.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SaveBeginReply {
    /// Names this save in [`SaveEnd`].
    pub ticket: u64,
}

/// `launcher.save_end`: `keep` – the copy is whole and is moved onto the file in one step
/// (the descriptor of [`SaveBegin`] is then open on the file); otherwise it is removed
/// and the file stays as it was.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SaveEnd {
    /// The ticket of [`SaveBeginReply`].
    pub ticket: u64,
    /// Replace the file (the copy is whole) or give the save up.
    pub keep: bool,
}

/// Reply to [`SaveEnd`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SaveEndReply {
    /// The file now holds what was written.
    pub saved: bool,
}

/// `launcher.show_file`: shows one file in its folder in the Files window, selected ("Show in
/// folder" of the browser's downloads). Only a plain file that is there, in an area the calling
/// app has itself, while the app has a window; nothing is opened and nothing is handed over.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ShowFile {
    /// The file: a `files://<area>/<path>` address or `/areas/<area>/<path>`, as the app sees it.
    pub place: String,
}

/// Reply to [`ShowFile`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileShown {
    /// A Files window was started for it.
    pub shown: bool,
}

macro_rules! launcher_call {
    ($call:ty, $method:literal, $reply:ty) => {
        launcher_call!($call, $method, $reply, 1);
    };
    ($call:ty, $method:literal, $reply:ty, $version:literal) => {
        launcher_call!($call, $method, $reply, $version, 1);
    };
    ($call:ty, $method:literal, $reply:ty, $version:literal, $reply_version:literal) => {
        impl Message for $call {
            // 2 for `file_receive`: the folder of the received file was added (10.12.2026)
            const VERSION: u16 = $version;
        }
        impl Message for $reply {
            const VERSION: u16 = $reply_version;
        }
        impl Call for $call {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
            type Reply = $reply;
        }
    };
}

// 2 for the reply of `file_send` and for `file_offer`: drafts (25.12.2026)
launcher_call!(FileSend, "file_send", FileSendReply, 1, 2);
launcher_call!(FileReceive, "file_receive", FileReceiveReply, 2);
launcher_call!(FileKeep, "file_keep", FileKeepReply);
// 2 for `pick` and its reply: choices of an app that works with paths (24.12.2026)
launcher_call!(Pick, "pick", PickReply, 2, 2);
launcher_call!(FileTicket, "file_ticket", Ticket);
launcher_call!(PickTicket, "pick_ticket", PickTicketReply);
launcher_call!(PickPlace, "pick_place", PickPlaceReply);
launcher_call!(FileOffer, "file_offer", Offer, 2);
launcher_call!(FileOfferArm, "file_offer_arm", Armed);
launcher_call!(FileDiscard, "file_discard", Discarded);
launcher_call!(SaveBegin, "save_begin", SaveBeginReply);
launcher_call!(SaveEnd, "save_end", SaveEndReply);
launcher_call!(ShowFile, "show_file", FileShown);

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
        assert_eq!(FileTicket::METHOD, "file_ticket");
        assert_eq!(PickTicket::METHOD, "pick_ticket");
        assert_eq!(ShowFile::METHOD, "show_file");
        const { assert!(TICKET_SECONDS < PICK_SECONDS) };
        const { assert!(PICK_CALL_SECONDS > PICK_SECONDS) };
    }
}
