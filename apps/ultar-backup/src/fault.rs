//! Why something did not work: what the person reads about it. What exactly failed stands in the
//! log ([`crate::drive`]).

use crate::back::Trouble;
use crate::drive::Drive;
use rustic_core::RusticError;
use std::io::ErrorKind;

/// Why something did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The passphrase does not open this backup.
    Passphrase,
    /// The drive is not there any more, or cannot be read or written.
    Drive,
    /// The drive is full.
    Full,
    /// The backup is damaged.
    Damaged,
    /// The person ended it.
    Stopped,
    /// A run is going on already.
    Busy,
    /// The files could not be written back.
    Files,
    /// The device has too little free memory now; nothing is wrong with the drive or the backup.
    Memory,
}

impl Fault {
    /// What it means for the person, as a text key.
    pub fn key(self) -> &'static str {
        match self {
            Fault::Passphrase => "backup.fault.passphrase",
            Fault::Drive => "backup.fault.drive",
            Fault::Full => "backup.fault.full",
            Fault::Damaged => "backup.fault.damaged",
            Fault::Stopped => "backup.fault.stopped",
            Fault::Busy => "backup.fault.busy",
            Fault::Files => "backup.fault.files",
            Fault::Memory => "backup.fault.memory",
        }
    }

    /// What went wrong: what the drive said first, else what the library says.
    pub(crate) fn of(drive: &Drive, e: &RusticError) -> Fault {
        match drive.why() {
            Some(ErrorKind::Interrupted) => Fault::Stopped,
            Some(ErrorKind::StorageFull | ErrorKind::QuotaExceeded) => Fault::Full,
            Some(ErrorKind::OutOfMemory) => Fault::Memory,
            // (the drive is there, but not everything on it)
            Some(ErrorKind::UnexpectedEof) => Fault::Damaged,
            Some(ErrorKind::NotFound) if drive.there() => Fault::Damaged,
            Some(_) => Fault::Drive,
            None if e.is_incorrect_password() => Fault::Passphrase,
            None => Fault::Damaged,
        }
    }

    /// Why files did not come back from `drive`.
    pub(crate) fn of_the_way_back(drive: &Drive, trouble: &Trouble) -> Fault {
        match trouble {
            Trouble::Backup(e) => Fault::of(drive, e),
            Trouble::Folder(e) => match e.kind() {
                ErrorKind::Interrupted => Fault::Stopped,
                kind => {
                    eprintln!("ultar-backup: the new folder: {e}");
                    match kind {
                        ErrorKind::OutOfMemory => Fault::Memory,
                        _ => Fault::Files,
                    }
                }
            },
        }
    }
}
