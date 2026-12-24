//! Encrypted drives (LUKS; OFFEN-PLAN 9.9b, 9.6a): which ones are put in ([`Encrypted`] in
//! `volumes.state`), opening one ([`Unlock`]), and the question for its password
//! ([`AskDrivePassword`]). The password goes from the system dialog to the drive service and
//! nowhere else: an app names the drive, it never sees or sends a password.

use super::auth::Secret;
use super::volumes::{DriveKind, SERVICE};
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Fewest characters of a new drive's password.
pub const MIN_PASSWORD: usize = 8;
/// Longest name of a drive in the question.
pub const MAX_DRIVE_NAME: usize = 64;

/// An encrypted drive, or an encrypted partition of another system in this computer.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Encrypted {
    /// Its id; while it is open the id of its entry in `VolumesState::mounted` too.
    pub id: String,
    /// The name it is shown with (data).
    pub name: String,
    /// A partition of a disk built into the computer: it is opened read-only.
    pub internal: bool,
    /// USB drive, memory card or built-in disk.
    pub kind: DriveKind,
    /// Size of the encrypted partition in bytes.
    pub size_bytes: u64,
    /// Open: its files are mounted.
    pub open: bool,
}

/// `volumes.unlock` – opens an encrypted drive that is put in: the service asks the person in
/// front for its password in the system dialog and mounts it when it is right.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Unlock {
    /// Its id ([`Encrypted::id`]).
    pub id: String,
}

/// How an [`Unlock`] was taken.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnlockOutcome {
    /// The person is being asked; `volumes.state` says when the drive is open.
    Asked,
    /// No such closed drive, or nobody in front.
    Unknown,
    /// Another drive's password is being asked, or the drive is being formatted.
    Busy,
}

/// Answer to [`Unlock`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct UnlockReply {
    /// The result.
    pub outcome: UnlockOutcome,
}

/// What the password is wanted for.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DriveSecret {
    /// To open the drive.
    #[default]
    Open,
    /// To open it: the last one was wrong.
    Again,
    /// The new password of a drive that is about to be erased and encrypted: typed twice, at
    /// least [`MIN_PASSWORD`] characters.
    New,
}

/// `sysdialog.drive_password` – the drive service asks the person in front for the password of
/// a drive, in the system's trusted frame.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AskDrivePassword {
    /// The drive's name (data, at most [`MAX_DRIVE_NAME`] characters shown); empty: it is named
    /// by what it is and how big.
    pub drive: String,
    /// USB drive, memory card or built-in disk.
    pub kind: DriveKind,
    /// Size in bytes; 0: not known.
    pub size_bytes: u64,
    /// What for.
    pub purpose: DriveSecret,
}

/// Answer to [`AskDrivePassword`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct DrivePassword {
    /// What the person typed; `None`: cancelled, or nobody answered in time.
    pub password: Option<Secret>,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    Encrypted,
    Unlock,
    UnlockReply,
    AskDrivePassword,
    DrivePassword
);

impl Call for Unlock {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "unlock";
    type Reply = UnlockReply;
}

impl Call for AskDrivePassword {
    const SERVICE: &'static str = super::sysdialog::SERVICE;
    const METHOD: &'static str = "drive_password";
    type Reply = DrivePassword;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn a_password_travels_and_is_never_shown() {
        let reply = DrivePassword {
            password: Some(Secret::new("sehr geheim".into())),
        };
        let back = decode::<DrivePassword>(&encode(&reply).unwrap()).unwrap();
        assert_eq!(back, reply);
        assert!(!format!("{back:?}").contains("geheim"));
        for purpose in [DriveSecret::Open, DriveSecret::Again, DriveSecret::New] {
            let ask = AskDrivePassword {
                drive: "صور الرحلة".into(),
                kind: DriveKind::Card,
                size_bytes: 64 << 30,
                purpose,
            };
            let back = decode::<AskDrivePassword>(&encode(&ask).unwrap()).unwrap();
            assert_eq!(back, ask);
        }
    }
}
