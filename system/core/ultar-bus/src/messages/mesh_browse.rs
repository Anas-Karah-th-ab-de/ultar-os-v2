//! Contract of the mesh for a paired device as a place in Files (OFFEN-PLAN 9.6c, B34): the
//! read contract. Files on this device asks the mesh what a paired device shares
//! ([`PeerBrowse`]) and has one file of it fetched ([`PeerFetch`]).
//!
//! The other device decides alone what it shows: its mesh answers only a device that is
//! paired and connected with its proven key, and its launcher lists and opens only what
//! the person there shared with exactly this device (`launcher.peer_list`,
//! `launcher.peer_ticket`; a ticket per file, redeemed once). Nothing is written there.
//! A fetched file arrives like a file that was sent (in the folder for received files,
//! `mesh.received`) and is opened with its app – without the question "accept?", because
//! the person here asked for it.

use crate::message::{Call, Message};
use crate::messages::launcher::Listing;
use crate::messages::mesh::SERVICE;
use serde::{Deserialize, Serialize};

/// How long Files waits for a listing of another device (milliseconds).
pub const BROWSE_WAIT_MS: u64 = 8000;
/// Most names in a path to another device's item.
pub const MAX_PATH: usize = 33;

/// `mesh.peer_list` – what `device` shares with this device: with no `path` the shared
/// items by their shown names (two of the same name are told apart there), below that the
/// items of a shared folder.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PeerBrowse {
    /// The paired device.
    pub device: String,
    /// The shown name of the share, then the folders below it.
    pub path: Vec<String>,
}

/// Answer to [`PeerBrowse`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PeerListing {
    /// The device answered (`false`: not connected, not paired, refused or no answer).
    pub ok: bool,
    /// What it shares there.
    pub listing: Listing,
}

/// `mesh.peer_fetch` – fetch one shared file of `device` (the share, then the folders and
/// the file's name): it arrives in the folder for received files and opens in its app, or is
/// shown there when no app opens such a file.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PeerFetch {
    /// The paired device.
    pub device: String,
    /// The shown name of the share and the names below it.
    pub path: Vec<String>,
    /// The compositor's token for the person's double click: what opens takes the keyboard.
    pub activation_token: Option<u64>,
}

/// Answer to [`PeerFetch`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FetchStarted {
    /// The device was asked (the file follows if it shares it).
    pub asked: bool,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(PeerBrowse, PeerListing, FetchStarted);

impl Message for PeerFetch {
    const VERSION: u16 = 2;
}

impl Call for PeerBrowse {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "peer_list";
    type Reply = PeerListing;
}

impl Call for PeerFetch {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "peer_fetch";
    type Reply = FetchStarted;
}

/// Whether `path` is a plain path to an item of another device: at most [`MAX_PATH`]
/// plain names ([`crate::messages::launcher::name_ok`], none hidden).
pub fn path_ok(path: &[String]) -> bool {
    path.len() <= MAX_PATH
        && path
            .iter()
            .all(|n| crate::messages::launcher::name_ok(n) && !n.starts_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_and_paths() {
        assert_eq!(PeerBrowse::METHOD, "peer_list");
        assert_eq!(PeerFetch::METHOD, "peer_fetch");
        assert!(path_ok(&["abc".into(), "Bilder".into()]));
        assert!(!path_ok(&[".ssh".into()]));
        assert!(!path_ok(&["a/b".into()]));
        assert!(!path_ok(&vec!["a".to_owned(); MAX_PATH + 1]));
    }
}
