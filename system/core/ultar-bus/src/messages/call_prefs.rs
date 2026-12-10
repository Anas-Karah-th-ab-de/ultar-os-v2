//! How calls ring on this device and the list of blocked numbers (part of [`super`], the
//! `call` contract). The call service keeps both and is the only one that acts on them: it
//! plays the ringtone (sound class `ring`), lets a call ring through "Do not disturb" only as
//! [`QuietCalls`] says and offers a ringing call to the person's other devices only when
//! [`PhonePrefs::other_devices`] is on. Only the phone app may read or change them (`call.*`).

use super::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

use super::requests::Done;

/// The ringtone of incoming calls (tones made by the call service, no sound files).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RingTone {
    /// Two tones, two seconds on, two off.
    #[default]
    Classic,
    /// A soft rising double beep.
    Soft,
    /// Four short high beeps.
    Digital,
    /// No sound: the call only shows.
    Silent,
}

impl RingTone {
    /// Every tone in the order of the settings.
    pub const ALL: [RingTone; 4] = [
        RingTone::Classic,
        RingTone::Soft,
        RingTone::Digital,
        RingTone::Silent,
    ];
}

/// Which calls ring while "Do not disturb" is on (they always show).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum QuietCalls {
    /// None rings.
    Nobody,
    /// A number that called within the last 15 minutes rings the second time.
    #[default]
    Repeated,
    /// Every call rings.
    Everyone,
}

impl QuietCalls {
    /// Every choice in the order of the settings.
    pub const ALL: [QuietCalls; 3] = [
        QuietCalls::Nobody,
        QuietCalls::Repeated,
        QuietCalls::Everyone,
    ];
}

/// Seconds within which a second call of the same number counts as repeated.
pub const REPEATED_WITHIN_S: u64 = 15 * 60;

/// How calls ring on this device.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct PhonePrefs {
    /// The ringtone.
    pub tone: RingTone,
    /// Calls that ring while "Do not disturb" is on.
    pub quiet: QuietCalls,
    /// A ringing call also rings on the person's paired devices that may carry calls.
    pub other_devices: bool,
    /// A ringing call also vibrates (on a device with a vibration motor; with every tone,
    /// the silent one too, and through "Do not disturb" only as [`Self::quiet`] says).
    pub vibrate: bool,
}

impl Default for PhonePrefs {
    fn default() -> Self {
        PhonePrefs {
            tone: RingTone::Classic,
            quiet: QuietCalls::Repeated,
            other_devices: true,
            vibrate: true,
        }
    }
}

/// `call.prefs` – how calls ring here.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Prefs;

/// Answer to [`Prefs`]: how calls ring and what this device can do.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PrefsReply {
    /// How calls ring.
    pub prefs: PhonePrefs,
    /// The device has a vibration motor (the power service said so): only then the phone
    /// offers [`PhonePrefs::vibrate`].
    pub can_vibrate: bool,
}

/// `call.set_prefs` – change how calls ring here (kept by the call service).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SetPrefs {
    /// The new preferences.
    pub prefs: PhonePrefs,
}

/// `call.ring_test` – play a ringtone for a few seconds (choosing a tone); a ringing call or
/// a call going on wins: then nothing plays.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct RingTest {
    /// The tone to hear ([`RingTone::Silent`] stops a test).
    pub tone: RingTone,
}

/// `call.blocked` – the blocked numbers (as the service compares them), oldest first.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Blocked;

/// Answer to [`Blocked`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct BlockedReply {
    /// The numbers (at most [`super::MAX_BLOCKED`]).
    pub numbers: Vec<String>,
}

// Version 2: `PhonePrefs::vibrate` and the answer `PrefsReply` (10.12.2026).
impl Message for PhonePrefs {
    const VERSION: u16 = 2;
}
impl Message for PrefsReply {
    const VERSION: u16 = 1;
}
impl Message for BlockedReply {
    const VERSION: u16 = 1;
}

macro_rules! calls {
    ($($call:ident => $method:literal, $reply:ident, $version:literal;)*) => {$(
        impl Message for $call {
            const VERSION: u16 = $version;
        }
        impl Call for $call {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
            type Reply = $reply;
        }
    )*};
}

calls! {
    Prefs => "prefs", PrefsReply, 2;
    SetPrefs => "set_prefs", Done, 2;
    RingTest => "ring_test", Done, 1;
    Blocked => "blocked", BlockedReply, 1;
}
