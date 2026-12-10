//! The messages of the updater's contract this app uses (`update.check`, `update.download`,
//! `update.apply`, `update.offline`, topic `update.progress`).
//!
//! The contract lives in `system/core/ultar-update/src/contract.rs`, which an app may not
//! depend on (`ultar-check layers`: apps → `ultar-bus` only). These types are field-for-field
//! copies with the same versions, so they encode identically (postcard, field order);
//! `tests/update_contract.rs` holds the reference bytes. Integration: move the contract into
//! `ultar-bus/src/messages/` and delete this file (docs/integration/settings-installer.md).

use serde::{Deserialize, Serialize};
use ultar_bus::{Call, Message, Topic};

/// Phase of the updater (same order as `ultar_update::contract::Phase`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Up to date.
    Idle,
    /// Asking the source.
    Checking,
    /// A newer release exists.
    Available,
    /// Downloading.
    Downloading,
    /// Download interrupted.
    Paused,
    /// Downloaded and verified.
    Staged,
    /// Writing to the other slot.
    Applying,
    /// A restart starts the new version.
    RebootRequired,
    /// The new version is being checked.
    Verifying,
}

impl Phase {
    /// i18n key of the phase (`update.state.*`, catalogs of the updater).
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
}

/// `update.progress` (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Progress {
    /// Phase.
    pub phase: Phase,
    /// Bytes done.
    pub done: u64,
    /// Bytes in all.
    pub total: u64,
    /// Version of the release concerned.
    pub version: Option<String>,
    /// Security relevant.
    pub critical: bool,
    /// Release notes key.
    pub notes_key: Option<String>,
    /// Last failure (`update.error.*`).
    pub error_key: Option<String>,
}

impl Message for Progress {
    const VERSION: u16 = 1;
}

impl Topic for Progress {
    const TOPIC: &'static str = "update.progress";
    const RETAINED: bool = true;
}

/// `update.check`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Check {}

/// `update.download` – download the newest release.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Download {
    /// Use a metered (or unknown) connection; counts only for an administrator of the updater.
    pub allow_metered: bool,
}

/// `update.apply` – install the downloaded release into the other slot.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Apply {}

/// `update.offline` – an update from a drive or folder.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Offline {
    /// Path of the bundle.
    pub path: String,
    /// Allow an older version.
    pub allow_downgrade: bool,
}

/// "Accepted" answer of the long operations.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Accepted {}

impl Message for Check {
    const VERSION: u16 = 1;
}
impl Message for Offline {
    const VERSION: u16 = 1;
}
impl Message for Download {
    const VERSION: u16 = 1;
}
impl Message for Apply {
    const VERSION: u16 = 1;
}
impl Call for Download {
    const SERVICE: &'static str = "update";
    const METHOD: &'static str = "download";
    type Reply = Accepted;
}
impl Call for Apply {
    const SERVICE: &'static str = "update";
    const METHOD: &'static str = "apply";
    type Reply = Accepted;
}
impl Message for Accepted {
    const VERSION: u16 = 1;
}
impl Call for Check {
    const SERVICE: &'static str = "update";
    const METHOD: &'static str = "check";
    type Reply = Accepted;
}
impl Call for Offline {
    const SERVICE: &'static str = "update";
    const METHOD: &'static str = "offline";
    type Reply = Accepted;
}

/// The updater's error keys (its catalog `update.error.*`, built into this app) in the order
/// of their bus codes: a refused call carries `ErrorCode::Service(code)`, and `code` is the
/// position here (copy of `ultar_update::UpdateError::KEYS`; the tests compare it with the
/// updater's source).
pub const ERROR_KEYS: [&str; 42] = [
    "update.error.io",
    "update.error.malformed",
    "update.error.no_trusted_keys",
    "update.error.unknown_key",
    "update.error.bad_signature",
    "update.error.expired",
    "update.error.wrong_arch",
    "update.error.wrong_edition",
    "update.error.wrong_device",
    "update.error.wrong_channel",
    "update.error.payload_set",
    "update.error.rollback_refused",
    "update.error.needs_intermediate",
    "update.error.up_to_date",
    "update.error.downgrade_refused",
    "update.error.hash_mismatch",
    "update.error.read_back",
    "update.error.size_exceeded",
    "update.error.truncated",
    "update.error.rotation_refused",
    "update.error.state_corrupt",
    "update.error.no_space",
    "update.error.not_staged",
    "update.error.busy",
    "update.error.cancelled",
    "update.error.interrupted",
    "update.error.no_bootable_slot",
    "update.error.boot_control",
    "update.error.previous_unavailable",
    "update.error.no_update",
    "update.error.metered",
    "update.error.permission_denied",
    "update.error.auth_required",
    "update.error.not_entitled",
    "update.error.unknown_channel",
    "update.error.rate_limited",
    "update.error.network",
    "update.error.unhealthy",
    "update.error.invalid_argument",
    "update.error.boot_failed",
    "update.error.tls_unavailable",
    "update.error.layout_not_ab",
];

/// The key of the text for an updater error code; an unknown code reads as a failure on the
/// way, as in the updater's own command line (`update.error.io`).
pub fn error_key(code: u32) -> &'static str {
    usize::try_from(code)
        .ok()
        .and_then(|i| ERROR_KEYS.get(i).copied())
        .unwrap_or("update.error.io")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::bus::BusUpdate;
    use crate::service::{PortError, UpdatePort};
    use std::sync::Arc;
    use std::time::Duration;
    use ultar_bus::{
        Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy, Text,
    };

    /// The keys of `UpdateError::KEYS` as the updater's source lists them.
    fn updater_keys() -> Vec<String> {
        let source = include_str!("../../../../system/core/ultar-update/src/error.rs");
        let start = source.find("pub const KEYS").expect("KEYS in the updater");
        let list = &source[start..];
        let list = &list[..list.find("];").expect("end of KEYS")];
        list.split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn the_error_keys_are_the_updaters_in_its_order() {
        assert_eq!(updater_keys(), ERROR_KEYS.to_vec());
        assert_eq!(error_key(23), "update.error.busy");
        assert_eq!(error_key(u32::MAX), "update.error.io");
    }

    #[test]
    fn every_updater_error_has_its_text_in_every_language() {
        for lang in [
            ultar_i18n::Lang::Ar,
            ultar_i18n::Lang::En,
            ultar_i18n::Lang::De,
        ] {
            let tr = crate::i18n::translator(lang, None);
            for key in ERROR_KEYS {
                assert!(tr.has(key), "{lang:?}: {key}");
            }
        }
    }

    /// The updater refuses with its own codes (busy, nothing downloaded): the Settings app says
    /// the updater's reason, not the settings service's text of the same number.
    #[test]
    fn a_refused_update_is_said_with_the_updaters_text() {
        let dir =
            std::env::temp_dir().join(format!("ultar-settings-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("bus.sock");
        let peer = Arc::new(FixedIdentity::new(Identity::new("app.settings").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&socket, peer)
            .start()
            .unwrap();
        let updater = Client::connect(&socket, ClientOptions::named("updated")).unwrap();
        let endpoint = updater.register("update").unwrap();
        let server = std::thread::spawn(move || {
            for code in [23, 22, 2] {
                let request = endpoint.recv_timeout(Duration::from_secs(10)).unwrap();
                request.fail(ErrorCode::Service(code)).unwrap();
            }
        });
        let app = Client::connect(&socket, ClientOptions::named("settings")).unwrap();
        let mut port = BusUpdate::new(app);
        let refused = |key: &str| Err(PortError::Refused(Text::key(key)));
        assert_eq!(port.check(), refused("update.error.busy"));
        assert_eq!(port.apply(), refused("update.error.not_staged"));
        assert_eq!(port.download(), refused("update.error.no_trusted_keys"));
        server.join().unwrap();
        // the broker wakes its gate through the socket: stop it before the folder goes
        drop(broker);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
