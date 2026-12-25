//! Apps made on this device (part of the launcher's contract, see [`super::launcher`];
//! OFFEN-PLAN 11.13): the App-Builder hands over the package it built and signed with the key it
//! made for this device. No other device knows that key and none is asked to trust it: it counts
//! for this one package, whose id must begin with `local.`, and an administrator is asked before
//! a new app or one that wants more rights is installed.

use super::launcher::{InstallReply, SERVICE};
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Error code: somebody else has an app of this id here – another person's App-Builder made it, or
/// one with another key, also when it was removed and its data kept. The app needs another name.
pub const ERROR_NAME_TAKEN: u32 = 18;

/// `launcher.install_made` – installs a package this device made. Only the App-Builder may call
/// it (bus policy).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct InstallMade {
    /// Path of the package as the caller sees it.
    pub package: String,
    /// The public key it is signed with (64 hex digits).
    pub key: String,
}

impl Message for InstallMade {
    const VERSION: u16 = 1;
}

impl Call for InstallMade {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "install_made";
    type Reply = InstallReply;
}
