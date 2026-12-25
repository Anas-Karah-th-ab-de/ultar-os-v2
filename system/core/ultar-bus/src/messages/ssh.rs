//! Contract of the developer access's switch (`ultar-sshd schalter`, OFFEN-PLAN 7.6,
//! `docs/archiv/integration/ssh.md`).
//!
//! The developer access is a root shell over SSH. Its switch and its key list change only after
//! an administrator confirmed exactly that change in the system dialog
//! (`sysdialog.authenticate` version 2, with an action subject); the service asks itself and
//! checks the grant (digest, time, nonce once) before it writes anything. Switching off needs no
//! question. The service follows the setting `sharing.ssh`: a change to `true` is the request to
//! switch on, a refused question sets the setting back.
//!
//! | Name | Kind | Retained | Owner |
//! |---|---|---|---|
//! | `ssh.state` | topic | yes | the switch: on or off, how many keys are allowed |
//! | `ssh.keys` | call | – | the allowed keys (fingerprint and comment) |
//! | `ssh.add_key` | call | – | allows a key, after the system dialog |
//! | `ssh.remove_key` | call | – | takes a key back, after the system dialog |
//!
//! `ssh.add_key` and `ssh.remove_key` answer only after the person decided: callers wait
//! [`CALL_TIMEOUT_MS`].

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "ssh";
/// The setting the switch follows.
pub const SETTING: &str = "sharing.ssh";
/// Longest key line in bytes (an RSA key of 16384 bits fits).
pub const MAX_KEY_LINE: usize = 8192;
/// Most keys the list keeps.
pub const MAX_KEYS: usize = 64;
/// How long a caller of `ssh.add_key` / `ssh.remove_key` waits (the question in the system
/// dialog, and a little more).
pub const CALL_TIMEOUT_MS: u64 = crate::messages::sysdialog::CALL_TIMEOUT_MS + 1_000;

/// The action subject's tool (a text key of [`PART`]) when the access is switched on
/// (`port`).
pub const ACTION_ON: &str = "ssh.confirm.on";
/// See [`ACTION_ON`]: a key is allowed (`fingerprint`, `comment`).
pub const ACTION_ADD_KEY: &str = "ssh.confirm.add_key";
/// See [`ACTION_ON`]: a key is taken back (`fingerprint`).
pub const ACTION_REMOVE_KEY: &str = "ssh.confirm.remove_key";

/// The switch's texts (`ssh.confirm.*`, the questions before a change) for the system dialog:
/// Arabic and English built in, others from the language pack's part.
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-ssh", "locales/ssh");

/// `ssh.state` – the developer access as the switch sees it (retained).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SshState {
    /// Switched on (the access opens when at least one key is allowed).
    pub on: bool,
    /// Allowed keys (the data partition's list and the image's).
    pub keys: u32,
}

/// One allowed key.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct KeyInfo {
    /// `SHA256:…` of the key.
    pub fingerprint: String,
    /// The comment of its line (data).
    pub comment: String,
    /// From the image (`/etc/ultar/entwickler.keys`): cannot be taken back here.
    pub fixed: bool,
}

/// `ssh.keys` – the allowed keys.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Keys {}

/// Answer to [`Keys`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct KeysReply {
    /// In the order of the files.
    pub keys: Vec<KeyInfo>,
}

/// `ssh.add_key` – allow a public key (one OpenSSH line).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AddKey {
    /// `ssh-ed25519 AAAA… comment`.
    pub line: String,
}

/// `ssh.remove_key` – take back the key with this fingerprint.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct RemoveKey {
    /// `SHA256:…`.
    pub fingerprint: String,
}

/// Answer to [`AddKey`] and [`RemoveKey`]: the change was made.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct KeyDone {
    /// The state after the change.
    pub state: SshState,
}

/// Why the switch did not change the key list (`ErrorCode::Service(code)`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SshError {
    /// The line is no public key (or too long).
    BadKey = 1,
    /// No such key in the changeable list.
    UnknownKey = 2,
    /// The key is allowed already.
    Known = 3,
    /// The list is full ([`MAX_KEYS`]).
    Full = 4,
    /// Nobody confirmed in the system dialog (cancelled, no answer, no grant, a grant for
    /// something else).
    NotConfirmed = 5,
    /// The list could not be written.
    Storage = 6,
}

impl SshError {
    /// Every error.
    pub const ALL: [SshError; 6] = [
        SshError::BadKey,
        SshError::UnknownKey,
        SshError::Known,
        SshError::Full,
        SshError::NotConfirmed,
        SshError::Storage,
    ];

    /// The service code.
    pub const fn code(self) -> u32 {
        self as u32
    }

    /// The error of a service code.
    pub fn of(code: u32) -> Option<SshError> {
        Self::ALL.into_iter().find(|e| e.code() == code)
    }
}

impl Message for SshState {
    const VERSION: u16 = 1;
}
impl Message for Keys {
    const VERSION: u16 = 1;
}
impl Message for KeysReply {
    const VERSION: u16 = 1;
}
impl Message for AddKey {
    const VERSION: u16 = 1;
}
impl Message for RemoveKey {
    const VERSION: u16 = 1;
}
impl Message for KeyDone {
    const VERSION: u16 = 1;
}

impl Topic for SshState {
    const TOPIC: &'static str = "ssh.state";
    const RETAINED: bool = true;
}

impl Call for Keys {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "keys";
    type Reply = KeysReply;
}

impl Call for AddKey {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "add_key";
    type Reply = KeyDone;
}

impl Call for RemoveKey {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "remove_key";
    type Reply = KeyDone;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn messages_round_trip_and_codes_are_distinct() {
        let s = SshState { on: true, keys: 2 };
        assert_eq!(decode::<SshState>(&encode(&s).unwrap()).unwrap(), s);
        let add = AddKey {
            line: "ssh-ed25519 AAAA مفتاح".into(),
        };
        assert_eq!(decode::<AddKey>(&encode(&add).unwrap()).unwrap(), add);
        for e in SshError::ALL {
            assert_eq!(SshError::of(e.code()), Some(e));
        }
        assert_eq!(SshError::of(0), None);
    }

    /// Every question of the switch has its text in the three languages, with its arguments.
    #[test]
    fn every_question_has_its_text() {
        for (lang, file) in [
            ("ar", include_str!("../../locales/ssh/ar.ftl")),
            ("en", include_str!("../../locales/ssh/en.ftl")),
            ("de", include_str!("../../locales/ssh/de.ftl")),
        ] {
            for (key, args) in [(ACTION_ON, 1), (ACTION_ADD_KEY, 2), (ACTION_REMOVE_KEY, 1)] {
                let line = file
                    .lines()
                    .find(|l| l.starts_with(&format!("{key} =")))
                    .unwrap_or_else(|| panic!("{lang}: {key}"));
                for i in 0..args {
                    assert!(
                        line.contains(&format!("{{arg{i}}}")),
                        "{lang}: {key} arg{i}"
                    );
                }
            }
        }
    }
}
