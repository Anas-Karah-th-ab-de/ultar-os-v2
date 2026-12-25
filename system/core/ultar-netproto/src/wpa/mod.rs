//! WPA2- and WPA3-Personal (IEEE 802.11-2016 clause 12): the keys, the EAPOL-Key frames, the RSN
//! element, the 4-way and the group-key handshake and SAE, the password exchange of WPA3.
//!
//! | Side | Handshake | SAE |
//! |---|---|---|
//! | station (this device joins a network) | [`handshake`] | [`sae`] |
//! | access point (this device is a hotspot, OFFEN-PLAN 8.1) | [`authenticator`] | [`sae_host`] |

pub mod authenticator;
pub mod eapol;
pub mod handshake;
pub mod keys;
pub mod rsn;
pub mod sae;
pub mod sae_host;

pub use authenticator::{Authenticator, GroupKeys};
pub use handshake::{GroupKey, Step, Supplicant};
pub use keys::{Pmk, Ptk};
pub use sae::Sae;
pub use sae_host::SaeHost;

/// How the keys of a connection are managed (the AKM suite negotiated).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum KeyMgmt {
    /// WPA2-Personal (00-0F-AC:2): PMK from the passphrase, HMAC-SHA1 PRF and MIC.
    #[default]
    Psk,
    /// WPA3-Personal (00-0F-AC:8): PMK from SAE, SHA-256 key derivation, AES-CMAC MIC,
    /// management frame protection.
    Sae,
    /// WPA2-Enterprise (00-0F-AC:1): PMK from the sign-in (802.1X), the rest as [`Self::Psk`].
    Eap,
    /// WPA3-Enterprise (00-0F-AC:5): PMK from the sign-in, SHA-256 key derivation, AES-CMAC MIC.
    EapSha256,
}

impl KeyMgmt {
    /// SHA-256 and AES-CMAC instead of SHA-1.
    fn newer(self) -> bool {
        matches!(self, KeyMgmt::Sae | KeyMgmt::EapSha256)
    }

    /// The key is from a sign-in to a server.
    pub fn enterprise(self) -> bool {
        matches!(self, KeyMgmt::Eap | KeyMgmt::EapSha256)
    }
}

/// Why a passphrase, element or frame was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WpaError {
    /// A passphrase must be 8–63 printable ASCII characters or 64 hex digits.
    BadPassphrase,
    /// The SSID is empty or longer than 32 bytes.
    BadSsid,
    /// A malformed RSN element.
    BadElement,
    /// A malformed EAPOL-Key frame.
    BadFrame,
    /// A frame that does not belong to this point of the handshake.
    Unexpected,
    /// The replay counter did not increase.
    Replay,
    /// The MIC is wrong (another passphrase, or a forged frame).
    BadMic,
    /// Message 3 carries another ANonce than message 1.
    NonceMismatch,
    /// The RSN element in message 3 differs from the network's (downgrade).
    RsnMismatch,
    /// The key data could not be unwrapped or holds no usable group key.
    BadKeyData,
    /// An SAE frame or value is malformed or not acceptable (group, scalar, element).
    BadSae,
    /// The peer's SAE confirm does not verify: most likely a wrong password.
    SaeConfirm,
}

impl std::fmt::Display for WpaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            WpaError::BadPassphrase => "bad passphrase",
            WpaError::BadSsid => "bad ssid",
            WpaError::BadElement => "bad rsn element",
            WpaError::BadFrame => "bad eapol-key frame",
            WpaError::Unexpected => "unexpected frame",
            WpaError::Replay => "replayed frame",
            WpaError::BadMic => "bad mic",
            WpaError::NonceMismatch => "anonce changed",
            WpaError::RsnMismatch => "rsn element mismatch",
            WpaError::BadKeyData => "bad key data",
            WpaError::BadSae => "bad sae frame",
            WpaError::SaeConfirm => "sae confirm mismatch",
        };
        f.write_str(s)
    }
}

impl std::error::Error for WpaError {}
