//! Calls and topic of the audio service added for Settings › Sound (re-exported from `audio`;
//! every message here is new, version 1): the volume of each app that plays now
//! ([`AppStreams`], [`SetAppVolume`]) and the level of the microphone ([`WatchLevel`],
//! topic [`InputLevel`] `audio.level`). Watching the level opens the microphone like any
//! recording: `audio.mic_state` names the watcher, so the shell shows its microphone mark.

use super::{AudioReply, SERVICE};
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// The level is sent at most this often (milliseconds between two `audio.level`).
pub const LEVEL_EVERY_MS: u32 = 100;
/// A watch of the level ends after this many seconds unless [`WatchLevel`] comes again.
pub const LEVEL_LEASE_SECS: u32 = 10;

/// The volume of one app that holds a stream.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AppVolume {
    /// The launcher's id of the app (the name comes from the catalog).
    pub app: String,
    /// Its volume, 0–100 (100: as the app plays it).
    pub percent: u8,
}

/// `audio.app_streams` – the apps that play or record now, with their volume.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AppStreams {}

/// Answer to [`AppStreams`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AppStreamsReply {
    /// The apps, sorted by id.
    pub streams: Vec<AppVolume>,
}

/// `audio.set_app_volume` – the volume of one app (kept across restarts). `Invalid`: more
/// than 100 or not an app id.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetAppVolume {
    /// The launcher's id of the app.
    pub app: String,
    /// 0–100.
    pub percent: u8,
}

/// `audio.watch_level` – send `audio.level` while the caller looks (`on`), for at most
/// [`LEVEL_LEASE_SECS`] after the last call. `NoDevice`: no card.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct WatchLevel {
    /// Watch (`true`) or stop.
    pub on: bool,
}

/// `audio.level` – the loudest the microphone was in the last [`LEVEL_EVERY_MS`] (not
/// retained; only while somebody watches).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct InputLevel {
    /// 0–100.
    pub percent: u8,
}

version_one!(
    AppVolume,
    AppStreams,
    AppStreamsReply,
    SetAppVolume,
    WatchLevel,
    InputLevel
);

impl Topic for InputLevel {
    const TOPIC: &'static str = "audio.level";
    const RETAINED: bool = false;
}

call!(AppStreams, "app_streams", AppStreamsReply);
call!(SetAppVolume, "set_app_volume", AudioReply);
call!(WatchLevel, "watch_level", AudioReply);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_added_messages_round_trip() {
        let r = AppStreamsReply {
            streams: vec![AppVolume {
                app: "browser".into(),
                percent: 40,
            }],
        };
        assert_eq!(decode::<AppStreamsReply>(&encode(&r).unwrap()).unwrap(), r);
        let l = InputLevel { percent: 63 };
        assert_eq!(decode::<InputLevel>(&encode(&l).unwrap()).unwrap(), l);
        assert_eq!(InputLevel::TOPIC, "audio.level");
        assert_eq!(<WatchLevel as Call>::METHOD, "watch_level");
        assert_eq!(<SetAppVolume as Call>::METHOD, "set_app_volume");
        assert_eq!(<AppStreams as Call>::METHOD, "app_streams");
    }
}
