//! The updater's progress (`update.progress`, retained; owner `ultar-updated`). The rest of
//! the update contract lives in `ultar-update` (`contract`); the progress is here so that
//! services that only follow it (ultar-init's security state) need not link the updater.

use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// What the updater is doing or waiting for.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Nothing to do; the system is up to date as far as known.
    Idle,
    /// Asking the source for a newer release.
    Checking,
    /// A newer release exists and can be downloaded.
    Available,
    /// Downloading (or copying from a stick).
    Downloading,
    /// A download was interrupted and can be continued.
    Paused,
    /// The release is downloaded and verified; it can be installed.
    Staged,
    /// Writing the release to the other slot.
    Applying,
    /// Installed; a restart starts the new version.
    RebootRequired,
    /// The new version is running and is being checked.
    Verifying,
}

impl Phase {
    /// All phases (for catalogue completeness checks).
    pub const ALL: [Phase; 9] = [
        Phase::Idle,
        Phase::Checking,
        Phase::Available,
        Phase::Downloading,
        Phase::Paused,
        Phase::Staged,
        Phase::Applying,
        Phase::RebootRequired,
        Phase::Verifying,
    ];

    /// i18n key of the phase.
    pub fn key(self) -> &'static str {
        match self {
            Phase::Idle => "update.state.idle",
            Phase::Checking => "update.state.checking",
            Phase::Available => "update.state.available",
            Phase::Downloading => "update.state.downloading",
            Phase::Paused => "update.state.paused",
            Phase::Staged => "update.state.staged",
            Phase::Applying => "update.state.applying",
            Phase::RebootRequired => "update.state.reboot_required",
            Phase::Verifying => "update.state.verifying",
        }
    }

    /// True while an operation is running (more [`Progress`] events will follow).
    pub fn busy(self) -> bool {
        matches!(self, Phase::Checking | Phase::Downloading | Phase::Applying)
    }
}

/// Topic `update.progress` (retained): the current state of the updater.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Progress {
    /// Phase.
    pub phase: Phase,
    /// Bytes done in the running operation (0 when not applicable).
    pub done: u64,
    /// Bytes in total (0 when not applicable).
    pub total: u64,
    /// The release the phase is about, when one is known.
    pub version: Option<String>,
    /// The release closes a serious hole.
    pub critical: bool,
    /// i18n key of the release notes of that release.
    pub notes_key: Option<String>,
    /// i18n key of the failure that ended the last operation, if it failed.
    pub error_key: Option<String>,
}

impl Message for Progress {
    const VERSION: u16 = 1;
}

impl Topic for Progress {
    const TOPIC: &'static str = "update.progress";
    const RETAINED: bool = true;
}
