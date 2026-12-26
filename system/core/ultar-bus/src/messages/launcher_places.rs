//! The file broker ("Dateivermittler", OFFEN-PLAN 9.5, B34): the separated areas of the apps
//! and the person's shares, reached through the launcher only (part of the launcher's
//! contract, see [`super::launcher`]).
//!
//! The safe design the owner chose (B34, 21.12.2026):
//!
//! * No folder of another user id is ever bound into a running cell. The broker reads an
//!   app's data for the Files window **one item at a time**: it lists one folder
//!   ([`PlaceList`]) or opens one regular file for reading and hands over the **open
//!   descriptor** ([`PlaceOpen`]) – never a path, never a folder, never a link.
//! * Before every access it checks the owner: the app's data directory and every item on
//!   the way belong to the app's own user id; anything else (a link, an item of another
//!   user) is refused.
//! * By default only the **files of the app** are shown: no hidden name (configuration,
//!   caches, databases) is listed or opened. **All data** ([`PlaceList::all`]) is shown only
//!   after an administrator confirmed it in the system dialog ([`PlaceUnlock`]); the
//!   permission ends after [`ALL_SECONDS`] or with [`PlaceLock`].
//! * A **share** ([`ShareAdd`]) gives an app or a paired device one item of the person's
//!   areas, read-only. An app gets a **copy** in its own data (`Freigegeben/`), made by the
//!   broker without following any link; removing the share removes the copy at once. A
//!   folder for an app from another system needs an administrator (system dialog), a single
//!   file does not (decision E2). A paired device reads only what is shared with it, through
//!   the mesh ([`PeerList`], [`PeerTicket`]), and its shares end with the pairing
//!   ([`PeerGone`]).
//!
//! Callers: the Files window holds the pseudo method [`PLACES_METHOD`] (areas, shares), the
//! device mesh holds [`super::launcher_files::FILES_METHOD`] (what is shared with a device).

use super::launcher::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Pseudo method a caller of the area and share calls must hold besides the call itself
/// (the Files window).
pub const PLACES_METHOD: &str = "places";
/// How long "show all data" stays open after the administrator confirmed it (seconds).
pub const ALL_SECONDS: u64 = 600;
/// Most items one listing returns.
pub const MAX_LISTED: usize = 5000;
/// Most folders below an area's top a place may name.
pub const MAX_FOLDERS: usize = 32;
/// Most shares on the device.
pub const MAX_SHARES: usize = 256;
/// Most files one shared folder may hold (what is beyond is not copied).
pub const MAX_SHARE_FILES: usize = 1000;
/// Deepest folder of a shared folder that is copied.
pub const MAX_SHARE_DEPTH: usize = 16;
/// Most bytes one share copies into an app.
pub const MAX_SHARE_BYTES: u64 = 1024 * 1024 * 1024;
/// The folder in an app's data where its shares lie.
pub const SHARED_FOLDER: &str = "Freigegeben";
/// Prefix of a share target that is an app (`app:<id>`).
pub const TARGET_APP: &str = "app:";
/// Prefix of a share target that is a paired device (`mesh:<device id>`).
pub const TARGET_DEVICE: &str = "mesh:";

/// What kind of separated area an app's data is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum AreaKind {
    /// A Linux program (`foreign.deb-…`).
    Linux,
    /// A Windows program (`foreign.exe-…`, `foreign.msi-…`).
    Windows,
    /// An Android app (`foreign.apk-…`).
    Android,
    /// An app of the Store (its own cell, signed by its publisher).
    App,
}

impl AreaKind {
    /// The kind of the app `id` (`profile`: its profile word, `app.foreign` or
    /// `app.standard`); `None` for any other app (system apps are not separated areas).
    pub fn of(id: &str, profile: &str) -> Option<Self> {
        match profile {
            "app.standard" => Some(Self::App),
            "app.foreign" => {
                let rest = id.strip_prefix("foreign.")?;
                let kind = rest.split('-').next()?;
                match kind {
                    "deb" => Some(Self::Linux),
                    "exe" | "msi" => Some(Self::Windows),
                    "apk" => Some(Self::Android),
                    _ => Some(Self::Linux),
                }
            }
            _ => None,
        }
    }
}

/// One separated area.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Area {
    /// The app whose data it is.
    pub app: String,
    /// What kind of app.
    pub kind: AreaKind,
}

/// `launcher.place_areas`: the separated areas (the Store apps and the apps from other
/// systems with a data directory) and whether "show all data" is open for the caller.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlaceAreas;

/// Reply to [`PlaceAreas`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PlaceAreasReply {
    /// The areas, by app id.
    pub areas: Vec<Area>,
    /// "Show all data" is open for the caller (seconds left; 0: closed).
    pub all_seconds: u64,
}

/// What a listed item is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A folder.
    Folder,
    /// A regular file.
    File,
    /// A link (shown, never followed).
    Link,
    /// Anything else (shown, never opened).
    Other,
}

/// One listed item.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Listed {
    /// Its name (data).
    pub name: String,
    /// What it is.
    pub kind: ItemKind,
    /// Its size in bytes (files).
    pub size: u64,
    /// Last change, seconds since 1970.
    pub modified: i64,
}

/// `launcher.place_list`: the items of one folder of an area. `folders` are names below the
/// area's top (each a plain name: no `/`, not `.` or `..`). Without `all` no hidden name is
/// listed or walked through; with `all` the caller must have [`PlaceUnlock`]ed.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PlaceList {
    /// The app whose area it is.
    pub app: String,
    /// The folders below the area's top.
    pub folders: Vec<String>,
    /// Show all data (hidden items too).
    pub all: bool,
}

/// Reply to [`PlaceList`] and [`PeerList`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Listing {
    /// The items (at most [`MAX_LISTED`]).
    pub items: Vec<Listed>,
}

/// `launcher.place_open`: one regular file of an area, for reading only; the answer carries
/// its open descriptor. Same rules as [`PlaceList`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PlaceOpen {
    /// The app whose area it is.
    pub app: String,
    /// The folders below the area's top.
    pub folders: Vec<String>,
    /// The file's name.
    pub name: String,
    /// Show all data (hidden items too).
    pub all: bool,
}

/// Reply to [`PlaceOpen`], beside the open descriptor.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Opened {
    /// The file's name (data).
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
}

/// `launcher.place_unlock`: "show all data". The launcher asks for an administrator in the
/// system dialog; with the confirmation the caller may list and open hidden items for
/// [`ALL_SECONDS`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlaceUnlock;

/// `launcher.place_lock`: ends "show all data" for the caller.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlaceLock;

/// Reply to [`PlaceUnlock`] and [`PlaceLock`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Unlocked {
    /// Seconds "show all data" stays open (0: closed, refused or cancelled).
    pub seconds: u64,
}

/// `launcher.share_add`: the person shares the item at `place` (a `files://<area>/<path>`
/// URI of the person's areas, a file or a folder, reached without any link) with `target`
/// (`app:<id>` – a Store app or an app from another system – or `mesh:<device id>`),
/// read-only. Needs the caller's `launcher.choice` as well: it speaks for the person.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ShareAdd {
    /// The shared item.
    pub place: String,
    /// Who gets it.
    pub target: String,
}

/// Reply to [`ShareAdd`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ShareAdded {
    /// The share's id.
    pub id: String,
}

/// One share.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Share {
    /// Its id.
    pub id: String,
    /// The shared item (`files://` URI).
    pub place: String,
    /// It is a folder.
    pub folder: bool,
    /// Who gets it (`app:<id>`, `mesh:<device id>`).
    pub target: String,
    /// When it was made, seconds since 1970.
    pub since: i64,
}

/// `launcher.share_list`: every share.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ShareList;

/// Reply to [`ShareList`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Shares {
    /// The shares, oldest first.
    pub shares: Vec<Share>,
}

/// `launcher.share_remove`: ends a share; an app's copy is removed at once.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ShareRemove {
    /// The share's id.
    pub id: String,
}

/// Reply to [`ShareRemove`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShareRemoved {
    /// It was there and is gone.
    pub removed: bool,
}

/// `launcher.peer_list` (the mesh, for a paired device that asked): what is shared with
/// `device`. With no `path` the shared items themselves by their shown names (`Fotos (2)` for
/// a second share of that name), below that the items of a shared folder – no hidden name, no
/// link followed.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PeerList {
    /// The asking device's id.
    pub device: String,
    /// The shown name of the share, then the folders below the shared folder.
    pub path: Vec<String>,
}

/// `launcher.peer_ticket` (the mesh): a ticket for one file that is shared with `device`
/// (`path`: the shown name of the share, then the folders and the file's name below a shared
/// folder; the share alone for a shared file). The mesh redeems it with `launcher.file_send`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PeerTicket {
    /// The asking device's id.
    pub device: String,
    /// The shown name of the share and the names below it.
    pub path: Vec<String>,
}

/// `launcher.peer_gone` (the mesh): the pairing with these devices ended, or was made anew. What
/// anybody on this computer shared with them ends, also of people who are not in front; answered
/// with [`ShareRemoved`] once that is written down, with an error when it could not be – then the
/// mesh asks again.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PeerGone {
    /// The ids of the devices.
    pub devices: Vec<String>,
}

/// Whether `target` names an app or a device in the form of [`ShareAdd::target`].
pub fn target_ok(target: &str) -> bool {
    let rest = target
        .strip_prefix(TARGET_APP)
        .or_else(|| target.strip_prefix(TARGET_DEVICE));
    rest.is_some_and(|r| {
        !r.is_empty()
            && r.len() <= 128
            && r.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            && !r.starts_with('.')
    })
}

/// Whether `name` is a plain name of one item (no separator, not `.`/`..`, no control
/// character, at most 255 bytes).
pub fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name != "."
        && name != ".."
        && !name.contains(['/', '\0'])
        && !name.chars().any(char::is_control)
}

macro_rules! places_call {
    ($call:ty, $method:literal, $reply:ty) => {
        impl Message for $call {
            const VERSION: u16 = 1;
        }
        impl Call for $call {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
            type Reply = $reply;
        }
    };
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    PlaceAreasReply,
    Listing,
    Opened,
    Unlocked,
    ShareAdded,
    Shares,
    ShareRemoved,
    Area,
    Listed,
    Share
);

places_call!(PlaceAreas, "place_areas", PlaceAreasReply);
places_call!(PlaceList, "place_list", Listing);
places_call!(PlaceOpen, "place_open", Opened);
places_call!(PlaceUnlock, "place_unlock", Unlocked);
places_call!(PlaceLock, "place_lock", Unlocked);
places_call!(ShareAdd, "share_add", ShareAdded);
places_call!(ShareList, "share_list", Shares);
places_call!(ShareRemove, "share_remove", ShareRemoved);
places_call!(PeerList, "peer_list", Listing);
places_call!(PeerTicket, "peer_ticket", super::launcher_files::Ticket);
places_call!(PeerGone, "peer_gone", ShareRemoved);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_the_id_and_system_apps_are_no_area() {
        assert_eq!(
            AreaKind::of("foreign.deb-mousepad", "app.foreign"),
            Some(AreaKind::Linux)
        );
        assert_eq!(
            AreaKind::of("foreign.exe-notepad", "app.foreign"),
            Some(AreaKind::Windows)
        );
        assert_eq!(
            AreaKind::of("foreign.apk-signal", "app.foreign"),
            Some(AreaKind::Android)
        );
        assert_eq!(
            AreaKind::of("org.example.app", "app.standard"),
            Some(AreaKind::App)
        );
        assert_eq!(AreaKind::of("files", "app.system"), None);
    }

    #[test]
    fn targets_and_names_are_checked() {
        assert!(target_ok("app:foreign.deb-mousepad"));
        assert!(target_ok("mesh:abc123"));
        for bad in [
            "", "app:", "files", "app:../x", "mesh:a/b", "app:.x", "user:x",
        ] {
            assert!(!target_ok(bad), "{bad}");
        }
        assert!(name_ok("Bericht.pdf") && name_ok(".config"));
        for bad in ["", ".", "..", "a/b", "a\0", "a\nb"] {
            assert!(!name_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_calls_belong_to_the_launcher() {
        assert_eq!(PlaceOpen::SERVICE, "launcher");
        assert_eq!(PlaceOpen::METHOD, "place_open");
        assert_eq!(PeerTicket::METHOD, "peer_ticket");
        assert_eq!(PeerGone::METHOD, "peer_gone");
        assert_eq!(ShareAdd::METHOD, "share_add");
    }
}
