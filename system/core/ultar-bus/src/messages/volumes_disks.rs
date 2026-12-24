//! The disks of this computer, their partitions and their health (OFFEN-PLAN 9.9a, 9.9c, 9.13):
//! what is there ([`Disks`]), and changing it ([`ChangeDisk`]). An app only says what is wanted.
//! The drive service checks it against the disk as it is, asks an administrator in the system
//! dialog (`sysdialog.authenticate`, for exactly this change) and does it; the disk the system runs
//! from and the one with `/data` it never touches.

use super::volumes::{DriveKind, FileSystem, SERVICE};
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Most characters (UTF-16 units) of a partition's name.
pub const MAX_PART_NAME: usize = 36;
/// Partitions begin and end at multiples of this many bytes.
pub const ALIGN: u64 = 1 << 20;
/// The smallest partition that is made: every file system fits into it.
pub const MIN_PART: u64 = 64 << 20;

/// What the administrator is asked before a change (`ActionSubject::tool`, a text key of [`PART`]).
/// Every question names the disk (`disk`: what its maker calls it) and its size (`size`).
pub const CONFIRM_TABLE: &str = "volumes.confirm.new_table";
/// See [`CONFIRM_TABLE`]: and the new partition (`part`) with its size (`part_size`).
pub const CONFIRM_CREATE: &str = "volumes.confirm.create";
/// See [`CONFIRM_TABLE`]: and the partition (`part`) with its size (`part_size`).
pub const CONFIRM_DELETE: &str = "volumes.confirm.delete";
/// See [`CONFIRM_TABLE`]: and the partition (`part`) with its new name (`name`).
pub const CONFIRM_RENAME: &str = "volumes.confirm.rename";
/// See [`CONFIRM_TABLE`]: and the partition (`part`) with its new size (`part_size`).
pub const CONFIRM_GROW: &str = "volumes.confirm.grow";
/// See [`CONFIRM_TABLE`]: the disk erases itself.
pub const CONFIRM_ERASE: &str = "volumes.confirm.erase";
/// See [`CONFIRM_TABLE`]: every sector is overwritten.
pub const CONFIRM_OVERWRITE: &str = "volumes.confirm.overwrite";

/// The texts of these questions for the system dialog: Arabic and English built in, others from the
/// language pack's part.
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-volumes", "locales/volumes");

/// `volumes.disks` – the disks of the computer. Only for a signed-in person.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Disks {}

/// Answer to [`Disks`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct DisksReply {
    /// Built-in disks first, then those that can be pulled out.
    pub disks: Vec<Disk>,
}

/// One disk.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Disk {
    /// Its id (`nvme0n1`, `usb0`).
    pub id: String,
    /// USB drive, memory card or built-in disk.
    pub kind: DriveKind,
    /// The name its maker gave it (data; empty: it says none).
    pub model: String,
    /// Its size in bytes.
    pub size_bytes: u64,
    /// The running system lies on it: it is shown and never changed.
    pub system: bool,
    /// Its partition table.
    pub table: TableKind,
    /// Its partitions and the room between them, in the order on the disk.
    pub slices: Vec<Slice>,
    /// What it says about its state.
    pub health: Health,
    /// The ways it can be erased as a whole, the most thorough first (empty for the system's).
    pub erase: Vec<EraseWay>,
}

/// The kind of a partition table.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TableKind {
    /// None: an empty disk, or one file system on all of it.
    #[default]
    None,
    /// GPT: partitions can be made, deleted, named and enlarged.
    Gpt,
    /// The old MBR table: it is shown; a new table replaces it.
    Mbr,
    /// A GPT that contradicts itself: only a new table helps.
    Damaged,
}

/// What a partition is for, by its type and name in the table.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum PartRole {
    /// Somebody's files.
    #[default]
    Files,
    /// A computer starts from it (EFI system partition, BIOS boot).
    Boot,
    /// A part of an Ultar system or of an Ultar medium.
    Ultar,
    /// Windows' own: recovery, reserved.
    Windows,
    /// Swap space.
    Swap,
    /// A physical volume of LVM, or a member of a RAID.
    Pool,
    /// Room no partition uses.
    Free,
}

impl PartRole {
    /// Whether it may hold a person's files: only those are shown on the desktop and in Files.
    pub fn personal(self) -> bool {
        matches!(self, PartRole::Files | PartRole::Pool)
    }
}

/// What lies in a partition, by its first bytes.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Content {
    /// Nothing that is known here.
    #[default]
    Unknown,
    /// FAT12, FAT16 or FAT32.
    Fat,
    /// exFAT.
    ExFat,
    /// ext2, ext3 or ext4.
    Ext4,
    /// NTFS (Windows).
    Ntfs,
    /// Encrypted with LUKS.
    Luks,
    /// Encrypted by Windows (BitLocker): it can be neither opened nor read here.
    BitLocker,
}

/// One partition, or the room between two.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Slice {
    /// Where it begins, in bytes from the start of the disk; names it in [`DiskChange`].
    pub start: u64,
    /// Its size in bytes.
    pub size_bytes: u64,
    /// What it is for.
    pub role: PartRole,
    /// Its name in the table (data).
    pub name: String,
    /// What lies in it.
    pub content: Content,
    /// The label of its file system (data).
    pub label: String,
    /// Its files are mounted.
    pub mounted: bool,
    /// The size in bytes it can be enlarged to; 0: it cannot (no room behind it, or its file
    /// system cannot grow here).
    pub grow_to: u64,
}

/// A judgement of a disk's state.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Condition {
    /// The disk says nothing about itself (most USB sticks and memory cards).
    #[default]
    Unknown,
    /// Nothing is wrong.
    Good,
    /// It works, and something should be watched ([`Health::reasons`]).
    Watch,
    /// It may fail at any time: save the files.
    Failing,
}

/// What is wrong with a disk.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Reason {
    /// The disk itself says that it is failing.
    OwnVerdict,
    /// It can only be read any more.
    ReadOnly,
    /// Its spare blocks run out.
    Spare,
    /// It was written about as often as it is made for.
    Worn,
    /// Sectors could not be read or were replaced.
    BadSectors,
    /// It is too hot.
    Hot,
}

/// What a disk says about its state (NVMe health log, ATA SMART).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Health {
    /// The judgement.
    pub condition: Condition,
    /// Why, when it is not good.
    pub reasons: Vec<Reason>,
    /// Temperature in degrees Celsius.
    pub celsius: Option<i16>,
    /// How much of its life in written data is used, in per cent (over 100: more than planned).
    pub worn_percent: Option<u8>,
    /// Hours it was switched on.
    pub hours: Option<u64>,
    /// Bytes written to it so far.
    pub written_bytes: Option<u64>,
    /// Sectors that were replaced or cannot be read.
    pub bad_sectors: Option<u64>,
}

/// A way to erase a whole disk.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum EraseWay {
    /// The disk erases all of its blocks itself, also the spare ones (NVMe Sanitize or Format,
    /// ATA Security Erase).
    Blocks,
    /// The disk destroys the key it encrypts everything with: done in seconds (NVMe, ATA).
    Key,
    /// Every sector is overwritten once; spare blocks are not reached.
    Overwrite,
}

/// A change of a disk.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum DiskChange {
    /// A new, empty partition table (GPT): everything on the disk is lost.
    NewTable,
    /// A new partition with an empty file system in free room.
    Create {
        /// Where it begins (a multiple of [`ALIGN`] inside a free slice).
        start: u64,
        /// Its size (a multiple of [`ALIGN`]).
        size_bytes: u64,
        /// Its name in the table and the label of its file system.
        name: String,
        /// The file system.
        fs: FileSystem,
        /// It gets a password, which the service asks for.
        encrypt: bool,
    },
    /// Delete the partition that begins at `start`; an encrypted one loses its keys.
    Delete {
        /// Where it begins.
        start: u64,
    },
    /// Give the partition that begins at `start` another name in the table.
    Rename {
        /// Where it begins.
        start: u64,
        /// The new name.
        name: String,
    },
    /// Enlarge the partition that begins at `start`, and the file system in it, into the free
    /// room behind it.
    Grow {
        /// Where it begins.
        start: u64,
        /// Its new size (at most [`Slice::grow_to`]).
        size_bytes: u64,
    },
    /// Erase the whole disk for good.
    Erase {
        /// How.
        way: EraseWay,
    },
}

/// `volumes.disk_change` – change a disk. The answer comes at once; an administrator is then asked,
/// and `volumes.state` ([`DiskWork`]) says how it goes on.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ChangeDisk {
    /// The disk ([`Disk::id`]).
    pub disk: String,
    /// What to change.
    pub what: DiskChange,
}

/// How a [`ChangeDisk`] was taken.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChangeOutcome {
    /// An administrator is being asked.
    Asked,
    /// No such disk or partition, or nobody in front.
    Unknown,
    /// The system lies on it: it is never changed.
    System,
    /// Another change, a format or a password question is under way.
    Busy,
    /// The place, size or name does not fit the disk as it is now.
    Invalid,
    /// This disk or partition cannot do it.
    Unsupported,
}

/// Answer to [`ChangeDisk`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChangeReply {
    /// The result.
    pub outcome: ChangeOutcome,
}

/// How far a change is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WorkState {
    /// The administrator is being asked.
    #[default]
    Asking,
    /// It is being done, with how far in per cent.
    Running(u8),
    /// Done.
    Done,
    /// The administrator said no: nothing was changed.
    Refused,
    /// A file on the disk is still open: nothing was changed.
    InUse,
    /// It failed.
    Failed,
}

/// The change that is being made, or the last one (`VolumesState::work`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct DiskWork {
    /// The disk.
    pub disk: String,
    /// The change.
    pub what: DiskChange,
    /// How far it is.
    pub state: WorkState,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(Disks, DisksReply, ChangeDisk, ChangeReply);

impl Call for Disks {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "disks";
    type Reply = DisksReply;
}

impl Call for ChangeDisk {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "disk_change";
    type Reply = ChangeReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn a_disk_and_every_change_travel_whole() {
        let disk = Disk {
            id: "nvme0n1".into(),
            model: "Muster SSD 1TB".into(),
            size_bytes: 1 << 40,
            table: TableKind::Gpt,
            slices: vec![Slice {
                start: ALIGN,
                size_bytes: 1 << 30,
                role: PartRole::Boot,
                name: "EFI System".into(),
                content: Content::Fat,
                ..Slice::default()
            }],
            health: Health {
                condition: Condition::Watch,
                reasons: vec![Reason::Worn, Reason::Hot],
                celsius: Some(-3),
                worn_percent: Some(104),
                hours: Some(20_000),
                written_bytes: Some(1 << 50),
                bad_sectors: None,
            },
            erase: vec![EraseWay::Blocks, EraseWay::Key],
            ..Disk::default()
        };
        let reply = DisksReply { disks: vec![disk] };
        let back = decode::<DisksReply>(&encode(&reply).unwrap()).unwrap();
        assert_eq!(back, reply);
        let (start, name) = (ALIGN, String::from("صور"));
        let changes = [
            DiskChange::NewTable,
            DiskChange::Create {
                start,
                size_bytes: MIN_PART,
                name: name.clone(),
                fs: FileSystem::Ext4,
                encrypt: true,
            },
            DiskChange::Delete { start },
            DiskChange::Rename { start, name },
            DiskChange::Grow {
                start,
                size_bytes: 1 << 40,
            },
            DiskChange::Erase { way: EraseWay::Key },
        ];
        for what in changes {
            let disk = "nvme0n1".into();
            let ask = ChangeDisk { disk, what };
            let back = decode::<ChangeDisk>(&encode(&ask).unwrap()).unwrap();
            assert_eq!(back, ask);
        }
    }

    #[test]
    fn every_question_has_its_text() {
        let questions = [
            (CONFIRM_TABLE, 2),
            (CONFIRM_CREATE, 4),
            (CONFIRM_DELETE, 4),
            (CONFIRM_RENAME, 4),
            (CONFIRM_GROW, 4),
            (CONFIRM_ERASE, 2),
            (CONFIRM_OVERWRITE, 2),
        ];
        for (lang, file) in [
            ("ar", include_str!("../../locales/volumes/ar.ftl")),
            ("en", include_str!("../../locales/volumes/en.ftl")),
            ("de", include_str!("../../locales/volumes/de.ftl")),
        ] {
            for (key, args) in questions {
                let text = file.lines().find(|l| l.starts_with(&format!("{key} =")));
                let text = text.unwrap_or_else(|| panic!("{lang}: {key}"));
                for i in 0..args {
                    assert!(text.contains(&format!("{{arg{i}}}")), "{lang}: {key} {i}");
                }
            }
        }
    }

    #[test]
    fn only_partitions_with_files_are_a_persons() {
        for role in [PartRole::Files, PartRole::Pool] {
            assert!(role.personal(), "{role:?}");
        }
        for role in [
            PartRole::Boot,
            PartRole::Ultar,
            PartRole::Windows,
            PartRole::Swap,
            PartRole::Free,
        ] {
            assert!(!role.personal(), "{role:?}");
        }
    }
}
