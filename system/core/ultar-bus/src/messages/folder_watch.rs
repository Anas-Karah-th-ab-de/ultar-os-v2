//! Contract of the folder watch (`ultar-folderwatch`, OFFEN-PLAN 5.10): "a new file arrived in this
//! folder" for folders of the person, without anyone else reading the folder.
//!
//! Settings asks the service to watch a folder the person chose in the system picker
//! ([`super::filepick`]; the path comes from Files alone) and gets an id for it. From then on the
//! service tells on [`FolderAdded`] **only that id** when a new entry appeared in that folder – no
//! name, no type, no size, no content. The helper follows the topic and starts the routines of
//! that id; it never learns the path and gets no access to files. Only Settings calls
//! [`Watch`] and [`Unwatch`]; only the service publishes [`FolderAdded`]; only the helper follows
//! it (bus policy).

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "folders";
/// Bytes of an id (lower-case hexadecimal).
pub const ID_LEN: usize = 16;
/// Most folders watched at once.
pub const MAX_WATCHED: usize = 32;

/// Whether `id` has the form of a watch id: [`ID_LEN`] lower-case hex digits.
pub fn is_id(id: &str) -> bool {
    id.len() == ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `folders.watch` – watch the folder at `path` (the path Files answered).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Watch {
    /// The folder, as the device's services see it.
    pub path: String,
}

/// Answer to [`Watch`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum Watching {
    /// Watched under this id (the same id again for a folder already watched).
    Id(String),
    /// Not a folder of the person's areas (or not a folder, a link, unreadable).
    NotAllowed,
    /// [`MAX_WATCHED`] folders are watched already.
    TooMany,
}

/// `folders.unwatch` – stop watching the folder with `id`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Unwatch {
    /// Its id.
    pub id: String,
}

/// Answer to [`Unwatch`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Unwatched {
    /// It was watched.
    pub ok: bool,
}

/// `folders.added` – something new appeared in the watched folder `id` (once per look, however
/// many entries arrived).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FolderAdded {
    /// The folder's id.
    pub id: String,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(Watch, Watching, Unwatch, Unwatched, FolderAdded);

impl Call for Watch {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "watch";
    type Reply = Watching;
}

impl Call for Unwatch {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "unwatch";
    type Reply = Unwatched;
}

impl Topic for FolderAdded {
    const TOPIC: &'static str = "folders.added";
    const RETAINED: bool = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_sixteen_lower_case_hex_digits() {
        assert!(is_id("0123456789abcdef"));
        for bad in [
            "",
            "0123456789ABCDEF",
            "0123456789abcde",
            "0123456789abcdefa",
            "../x/../x/../xx",
            "0123456789abcdeg",
        ] {
            assert!(!is_id(bad), "{bad}");
        }
    }
}
