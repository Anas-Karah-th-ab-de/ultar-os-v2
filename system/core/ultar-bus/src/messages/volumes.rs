//! Contract of the removable-drive service: mounted drives of the person in front, ejecting
//! them and mounting an ejected one again.

use super::volumes_crypt::Encrypted;
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "volumes";

/// What kind of drive a mounted one is (the shell shows only those that can be pulled out).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum DriveKind {
    /// A drive on USB.
    Usb,
    /// A memory card (SD).
    Card,
    /// A disk built into the computer (another system's partition).
    #[default]
    Disk,
}

impl DriveKind {
    /// Can be pulled out: USB drives and memory cards.
    pub fn removable(self) -> bool {
        self != DriveKind::Disk
    }
}

/// One mounted drive.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Mounted {
    /// Id (kernel name of the partition, e.g. `sdb1`).
    pub id: String,
    /// Label, or the id when the drive has none (data).
    pub name: String,
    /// Where the files are (`file:///…`).
    pub uri: String,
    /// A partition of a disk built into the computer (another system's), or a drive the Ultar
    /// kernel mounted itself: read-only, and "eject" only takes it out of the list until the
    /// service starts again.
    #[serde(default)]
    pub internal: bool,
    /// USB drive, memory card or built-in disk – from the bus it is attached to, never from
    /// whether this service can eject it (the Ultar kernel's own mounts of a USB drive are
    /// `internal` but still a [`DriveKind::Usb`]).
    pub kind: DriveKind,
    /// The file system's label (data); empty when it has none or it is not known.
    pub label: String,
    /// Size of the file system in bytes; 0 when it cannot be measured.
    pub size_bytes: u64,
    /// Put in while the system was running (not there at the service's start): only such a
    /// drive is announced with a notice.
    pub plugged: bool,
}

/// A drive the person in front ejected and has not pulled out yet: the service still holds it
/// and [`Mount`] mounts it again.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Ejected {
    /// Id (kernel name of the partition, e.g. `sdb1`).
    pub id: String,
    /// Label, or the id when the drive has none (data).
    pub name: String,
    /// A partition of a disk built into the computer (mounted read-only again).
    pub internal: bool,
    /// USB drive, memory card or built-in disk.
    pub kind: DriveKind,
}

/// The file system a drive is given by [`Format`] (board DisksFormat).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum FileSystem {
    /// FAT32: the oldest devices, cars and televisions read it; one file at most 4 GB.
    #[default]
    Fat32,
    /// exFAT: Windows, macOS and phones read it; files larger than 4 GB.
    ExFat,
    /// ext4: for Linux and Ultar devices only; keeps the rights of the files.
    Ext4,
}

impl FileSystem {
    /// The most characters the name of the new file system may have: FAT32 11, exFAT 11
    /// (UTF-16 units; the board's hint said 15 – the exFAT specification keeps 11), ext4 16
    /// bytes.
    pub fn max_label(self) -> usize {
        match self {
            FileSystem::Fat32 | FileSystem::ExFat => 11,
            FileSystem::Ext4 => 16,
        }
    }
}

/// A drive being erased and formatted for the person in front (board DisksFormatProgress).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Formatting {
    /// Id of the drive ([`Mounted::id`]).
    pub id: String,
    /// The name it gets (data).
    pub label: String,
    /// The file system it gets.
    pub fs: FileSystem,
    /// Every block is overwritten first.
    pub wipe: bool,
    /// How far, 0–100.
    pub percent: u8,
}

/// `volumes.state` – the drives mounted for the person in front (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct VolumesState {
    /// Mounted drives.
    pub mounted: Vec<Mounted>,
    /// Drives the person in front ejected that are still put in (they can be mounted again).
    pub ejected: Vec<Ejected>,
    /// Drives being formatted for the person in front, with how far it is.
    pub formatting: Vec<Formatting>,
    /// The encrypted drives and partitions that are put in, open or closed ([`Encrypted`]).
    pub encrypted: Vec<Encrypted>,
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

/// `volumes.mount` – mount a drive the person in front ejected ([`VolumesState::ejected`])
/// again, at the same place as when it was put in. Only a drive the service holds and that is
/// still put in; nothing else can be named.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Mount {
    /// Its id ([`Ejected::id`]).
    pub id: String,
}

/// How a [`Mount`] went.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MountOutcome {
    /// Mounted: its files can be opened again.
    Done,
    /// No such ejected drive of the person in front (or it was pulled out).
    Unknown,
    /// The kernel refused.
    Failed,
    /// It is encrypted: the person is being asked for its password.
    Asked,
}

/// Answer to [`Mount`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct MountReply {
    /// The result.
    pub outcome: MountOutcome,
}

/// `volumes.format` – erase a removable drive and give it a new, empty file system.
/// Everything on it is lost. Only a drive that can be pulled, mounted for the person in front;
/// never a disk built into the computer.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Format {
    /// Id of the drive ([`Mounted::id`]).
    pub id: String,
    /// The new name (at most [`FileSystem::max_label`] characters are kept; FAT32 keeps only
    /// ASCII letters, digits, space, `-` and `_`).
    pub label: String,
    /// Overwrite every block of the drive first (slow: the whole size is written once).
    pub wipe: bool,
    /// The new file system.
    pub fs: FileSystem,
    /// The drive gets a password: the service asks for it in the system dialog before anything
    /// is erased, and everything on the drive is encrypted from then on. (Version 3)
    pub encrypt: bool,
}

/// How a [`Format`] request was taken.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum FormatOutcome {
    /// Started (with [`Format::encrypt`]: the person is being asked for the password first); a
    /// notification says when it is done (the drive is mounted again then).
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
// Version 2 since `Mounted::internal` (03.12.2026), version 3 since `kind`, `label`,
// `size_bytes` and `plugged` (04.12.2026), `VolumesState` version 4 since `ejected`
// (10.12.2026), version 5 since `formatting` (21.12.2026), version 6 since `encrypted`
// (24.12.2026); `Format` version 2 since `fs` (21.12.2026), version 3 since `encrypt`,
// `MountReply` version 2 since `MountOutcome::Asked` (24.12.2026): the layout on the wire
// changed, so a program built before that refuses the message instead of misreading it
// (message.rs).
impl Message for Mounted {
    const VERSION: u16 = 3;
}
impl Message for VolumesState {
    const VERSION: u16 = 6;
}
impl Message for Format {
    const VERSION: u16 = 3;
}
impl Message for MountReply {
    const VERSION: u16 = 2;
}
version_one!(
    Ejected,
    Eject,
    EjectReply,
    Mount,
    Usage,
    Space,
    UsageReply,
    Formatting,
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

impl Call for Mount {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "mount";
    type Reply = MountReply;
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
                kind: DriveKind::Usb,
                label: "STICK".into(),
                size_bytes: 32 << 30,
                plugged: true,
            }],
            ejected: vec![Ejected {
                id: "sdc1".into(),
                name: "CARD".into(),
                internal: false,
                kind: DriveKind::Card,
            }],
            formatting: vec![Formatting {
                id: "sdd1".into(),
                label: "صور الرحلة".into(),
                fs: FileSystem::ExFat,
                wipe: true,
                percent: 64,
            }],
            encrypted: vec![Encrypted {
                id: "kern:usb0-2048".into(),
                name: "usb0-2048".into(),
                internal: false,
                kind: DriveKind::Usb,
                size_bytes: 64 << 30,
                open: true,
            }],
        };
        assert_eq!(decode::<VolumesState>(&encode(&s).unwrap()).unwrap(), s);
        assert_eq!(<VolumesState as Message>::VERSION, 6);
        let m = MountReply {
            outcome: MountOutcome::Failed,
        };
        assert_eq!(decode::<MountReply>(&encode(&m).unwrap()).unwrap(), m);
        assert_eq!((Mount::SERVICE, Mount::METHOD), ("volumes", "mount"));
        assert!(DriveKind::Usb.removable() && DriveKind::Card.removable());
        assert!(!DriveKind::Disk.removable());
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

    #[test]
    fn a_format_names_its_file_system() {
        let f = Format {
            id: "sdd1".into(),
            label: "DATA".into(),
            wipe: false,
            fs: FileSystem::Ext4,
            encrypt: true,
        };
        assert_eq!(decode::<Format>(&encode(&f).unwrap()).unwrap(), f);
        assert_eq!(<Format as Message>::VERSION, 3);
        assert_eq!(
            [FileSystem::Fat32, FileSystem::ExFat, FileSystem::Ext4].map(FileSystem::max_label),
            [11, 11, 16]
        );
    }
}
