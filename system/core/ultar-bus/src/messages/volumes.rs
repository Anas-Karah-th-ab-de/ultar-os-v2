//! Contract of the removable-drive service: mounted drives of the person in front and
//! ejecting them.

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "volumes";

/// One mounted drive.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Mounted {
    /// Id (kernel name of the partition, e.g. `sdb1`).
    pub id: String,
    /// Label, or the id when the drive has none (data).
    pub name: String,
    /// Where the files are (`file:///…`).
    pub uri: String,
    /// A partition of a disk built into the computer (another system's): read-only, and
    /// "eject" only takes it out of the list until the service starts again.
    #[serde(default)]
    pub internal: bool,
}

/// `volumes.state` – the drives mounted for the person in front (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct VolumesState {
    /// Mounted drives.
    pub mounted: Vec<Mounted>,
}

/// `volumes.eject` – unmount a drive so it can be pulled out.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Eject {
    /// Its id.
    pub id: String,
}

/// How an eject went.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum EjectOutcome {
    /// Unmounted: it can be pulled out.
    Done,
    /// Files on it are still open.
    Busy,
    /// No such mounted drive.
    Unknown,
    /// The kernel refused.
    Failed,
}

/// Answer to [`Eject`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct EjectReply {
    /// The result.
    pub outcome: EjectOutcome,
}

/// `volumes.format` – erase a removable drive and give it a new, empty file system (FAT).
/// Everything on it is lost. Only a drive that can be pulled, mounted for the person in front;
/// never a disk built into the computer.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Format {
    /// Id of the drive ([`Mounted::id`]).
    pub id: String,
    /// The new name (at most 11 characters are kept; letters outside ASCII are left out).
    pub label: String,
    /// Overwrite every block of the drive first (slow: the whole size is written once).
    pub wipe: bool,
}

/// How a [`Format`] request was taken.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum FormatOutcome {
    /// Started; a notification says when it is done (the drive is mounted again then).
    Started,
    /// No such mounted drive of the person in front.
    Unknown,
    /// A disk built into the computer: never formatted by this call.
    Fixed,
    /// Files on it are still open, or another format is running.
    Busy,
    /// The kernel refused to unmount it.
    Failed,
}

/// Answer to [`Format`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FormatReply {
    /// The result.
    pub outcome: FormatOutcome,
}

/// Id of the device's own storage in [`UsageReply`].
pub const INTERNAL: &str = "internal";

/// Most places answered by [`Usage`].
pub const MAX_USAGE: usize = 32;

/// `volumes.usage` – how full the device's own storage and the mounted drives are.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Usage {}

/// How full one place is.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Space {
    /// [`INTERNAL`] or the id of a mounted drive.
    pub id: String,
    /// Label of the drive (data); empty for the device's own storage.
    pub name: String,
    /// Size of the file system in bytes.
    pub total_bytes: u64,
    /// Bytes a person can still fill.
    pub free_bytes: u64,
}

/// Answer to [`Usage`]: the device's own storage first, then the drives mounted for the
/// person in front; a place that cannot be measured is left out. At most [`MAX_USAGE`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct UsageReply {
    /// The places.
    pub places: Vec<Space>,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
// Version 2 since `Mounted::internal` (03.12.2026): the layout on the wire changed, so a program
// built before that refuses the message instead of misreading it (message.rs).
impl Message for Mounted {
    const VERSION: u16 = 2;
}
impl Message for VolumesState {
    const VERSION: u16 = 2;
}
version_one!(
    Eject,
    EjectReply,
    Usage,
    Space,
    UsageReply,
    Format,
    FormatReply
);

impl Topic for VolumesState {
    const TOPIC: &'static str = "volumes.state";
    const RETAINED: bool = true;
}

impl Call for Eject {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "eject";
    type Reply = EjectReply;
}

impl Call for Format {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "format";
    type Reply = FormatReply;
}

impl Call for Usage {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "usage";
    type Reply = UsageReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn messages_round_trip() {
        let s = VolumesState {
            mounted: vec![Mounted {
                id: "sdb1".into(),
                name: "STICK".into(),
                uri: "file:///run/ultar/media/amal/STICK".into(),
                internal: false,
            }],
        };
        assert_eq!(decode::<VolumesState>(&encode(&s).unwrap()).unwrap(), s);
        let r = EjectReply {
            outcome: EjectOutcome::Busy,
        };
        assert_eq!(decode::<EjectReply>(&encode(&r).unwrap()).unwrap(), r);
        let u = UsageReply {
            places: vec![Space {
                id: INTERNAL.into(),
                name: String::new(),
                total_bytes: 64 << 30,
                free_bytes: 20 << 30,
            }],
        };
        assert_eq!(decode::<UsageReply>(&encode(&u).unwrap()).unwrap(), u);
    }
}
