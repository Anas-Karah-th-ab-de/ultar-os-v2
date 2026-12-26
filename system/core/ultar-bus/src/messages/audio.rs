//! Contract of the audio service: volume, mute and the output of the device.
//!
//! On a device without sound card the state says `present: false` and every change
//! answers [`AudioOutcome::NoDevice`] – the shell shows "no sound device", never a
//! working slider. What a device is called: [`DeviceName`].

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "audio";

/// `audio.state` – the output in use and its volume (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AudioState {
    /// A sound card with playback controls exists.
    pub present: bool,
    /// Volume of the output in use, 0–100.
    pub volume_percent: u8,
    /// Muted.
    pub muted: bool,
    /// What the output in use is called.
    pub output: DeviceName,
    /// Id of the output in use.
    pub output_id: Option<String>,
    /// The output has a volume control (some have only a switch).
    pub has_volume: bool,
}

/// One output.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Output {
    /// Its id: the same for the same device, wherever and whenever it is plugged in.
    pub id: String,
    /// What it is called.
    pub name: DeviceName,
    /// In use.
    pub active: bool,
}

/// What follows the id of a card where the one means what is plugged into its socket: `card0` are
/// the speakers of the built-in card, `card0-buchse` the headphones in it.
pub const SOCKET: &str = "-buchse";

/// The id of the card behind an id of [`Outputs`] or [`Inputs`]. The speakers of a card and its
/// socket are two outputs, its microphones two inputs; one of the two is in use at a time.
pub fn card_of(id: &str) -> &str {
    id.strip_suffix(SOCKET).unwrap_or(id)
}

/// What can be in use beside each other: of every card the active one, else the one the service
/// lists first, which would be used.
pub fn one_of_each_card(all: &[Output]) -> Vec<&Output> {
    let used = |o: &Output| {
        let mut same = all.iter().filter(|x| card_of(&x.id) == card_of(&o.id));
        let active = same.clone().find(|x| x.active);
        active.or_else(|| same.next()).map(|x| &x.id)
    };
    all.iter().filter(|o| used(o) == Some(&o.id)).collect()
}

/// `audio.set_volume` – volume of the output in use.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SetVolume {
    /// 0–100 (larger values are refused).
    pub percent: u8,
}

/// `audio.set_mute` – mute or unmute the output in use.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SetMute {
    /// Muted.
    pub on: bool,
}

/// `audio.outputs` – the outputs of the device.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Outputs {}

/// Answer to [`Outputs`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct OutputsReply {
    /// The outputs.
    pub outputs: Vec<Output>,
    /// Nobody chose the one in use (or the chosen one is not there): the service did.
    pub automatic: bool,
}

/// `audio.set_output` – use another output.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetOutput {
    /// Id from [`Outputs`]; empty: the service chooses (the built-in card, or a monitor while nobody
    /// would hear that).
    pub id: String,
}

/// `audio.inputs` – the microphones of the device (cards that record).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Inputs {}

/// Answer to [`Inputs`]: `active` marks the one recorded from now.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct InputsReply {
    /// The microphones.
    pub inputs: Vec<Output>,
    /// Nobody chose the one in use (or the chosen one is not there): the service did.
    pub automatic: bool,
}

/// `audio.set_input` – record from another microphone, whatever the output is.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetInput {
    /// Id from [`Inputs`]; empty: the service chooses (a microphone-only device if there is
    /// one, else the card that plays).
    pub id: String,
}

/// How a change went.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioOutcome {
    /// Done.
    Done,
    /// There is no sound device.
    NoDevice,
    /// No such output, or a value out of range.
    Invalid,
    /// The output has no such control.
    Unsupported,
    /// The driver refused.
    Failed,
}

/// Answer to the changes.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct AudioReply {
    /// The result.
    pub outcome: AudioOutcome,
}

/// `audio.mic_state` - who is recording the microphone right now (retained). The shell
/// shows its microphone mark while `in_use` is true; `users` are bus identities (data, not
/// interface text) for the page that explains who listens. Only `ultar-audiod` publishes
/// it, and it is the one place that knows: every recording goes through the sound server.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct MicState {
    /// At least one program records the microphone.
    pub in_use: bool,
    /// The identities that record (sorted, each once).
    pub users: Vec<String>,
}

/// `audio.streams` – the apps with an open stream at the sound server, playing or recording
/// (retained). Only `ultar-audiod` publishes it (every stream goes through it, and it knows
/// the app behind each connection from the connection's user id) and only the launcher
/// takes it, for the light sleep of apps: an app that plays or records is not held. Always
/// the whole set; sent when the set changes.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AudioStreams {
    /// The launcher's ids of those apps ([`super::app_set::app_set`]).
    pub apps: Vec<String>,
}

impl AudioStreams {
    /// The report for the apps `ids` name.
    pub fn of<I: IntoIterator<Item = S>, S: AsRef<str>>(ids: I) -> Self {
        let apps = super::app_set::app_set(ids);
        Self { apps }
    }

    /// Whether this is a report the sound server makes; the launcher takes no other.
    pub fn is_valid(&self) -> bool {
        super::app_set::is_app_set(&self.apps)
    }
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
/// The messages in which a device is called by [`DeviceName`] since version 2.
macro_rules! version_two {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 2; } )* };
}
version_one!(
    AudioStreams,
    MicState,
    SetVolume,
    SetMute,
    Outputs,
    SetOutput,
    Inputs,
    SetInput,
    AudioReply
);
version_two!(AudioState, Output, InputsReply);
impl Message for OutputsReply {
    // (2: the names; 3: whether the service chose)
    const VERSION: u16 = 3;
}

impl Topic for AudioState {
    const TOPIC: &'static str = "audio.state";
    const RETAINED: bool = true;
}

impl Topic for AudioStreams {
    const TOPIC: &'static str = "audio.streams";
    const RETAINED: bool = true;
    // (no sound server, no streams it could name – but also nobody who says so)
    const WITH_SENDER: bool = true;
}

impl Topic for MicState {
    const TOPIC: &'static str = "audio.mic_state";
    const RETAINED: bool = true;
}

macro_rules! call {
    ($t:ty, $m:literal, $r:ty) => {
        impl Call for $t {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $m;
            type Reply = $r;
        }
    };
}
call!(SetVolume, "set_volume", AudioReply);
call!(SetMute, "set_mute", AudioReply);
call!(Outputs, "outputs", OutputsReply);
call!(SetOutput, "set_output", AudioReply);
call!(Inputs, "inputs", InputsReply);
call!(SetInput, "set_input", AudioReply);

#[path = "audio_more.rs"]
mod more;
pub use more::*;
#[path = "audio_names.rs"]
mod names;
pub use names::*;
#[path = "audio_routes.rs"]
mod routes;
pub use routes::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn messages_round_trip() {
        let s = AudioState {
            present: true,
            volume_percent: 40,
            muted: false,
            output: DeviceName::called("HDA Intel PCH"),
            output_id: Some("card0".into()),
            has_volume: true,
        };
        assert_eq!(decode::<AudioState>(&encode(&s).unwrap()).unwrap(), s);
        let o = OutputsReply {
            outputs: vec![Output {
                id: "card0".into(),
                name: DeviceKind::Speakers.into(),
                active: true,
            }],
            automatic: true,
        };
        assert_eq!(decode::<OutputsReply>(&encode(&o).unwrap()).unwrap(), o);
        let r = AudioReply {
            outcome: AudioOutcome::NoDevice,
        };
        assert_eq!(decode::<AudioReply>(&encode(&r).unwrap()).unwrap(), r);
        let m = MicState {
            in_use: true,
            users: vec!["system.calld".into(), "system.voiced".into()],
        };
        assert_eq!(decode::<MicState>(&encode(&m).unwrap()).unwrap(), m);
        assert_eq!(MicState::TOPIC, "audio.mic_state");
        assert!(!MicState::default().in_use);
    }

    #[test]
    fn of_a_card_with_a_socket_one_end_is_used_at_a_time() {
        let all = |active: &str| -> Vec<Output> {
            let one = |id: &str| Output {
                id: id.into(),
                name: DeviceName::default(),
                active: id == active,
            };
            ["card0-buchse", "card0", "bild", "usb-1@1"].map(one).into()
        };
        let ids = |active: &str| -> Vec<String> {
            let all = all(active);
            let used = one_of_each_card(&all).into_iter();
            used.map(|o| o.id.clone()).collect()
        };
        assert_eq!(ids("card0"), ["card0", "bild", "usb-1@1"]);
        assert_eq!(ids("card0-buchse"), ["card0-buchse", "bild", "usb-1@1"]);
        assert_eq!(ids("bild"), ["card0-buchse", "bild", "usb-1@1"]);
        assert_eq!(
            (card_of("card0-buchse"), card_of("usb0")),
            ("card0", "usb0")
        );
    }

    #[test]
    fn audio_streams_round_trip_as_a_checked_set() {
        let s = AudioStreams::of(["foreign.deb-player", "browser", "browser"]);
        assert_eq!(s.apps, ["browser", "foreign.deb-player"]);
        assert_eq!(decode::<AudioStreams>(&encode(&s).unwrap()).unwrap(), s);
        assert!(s.is_valid() && AudioStreams::default().is_valid());
        let twice = AudioStreams {
            apps: vec!["a".into(), "a".into()],
        };
        assert!(!twice.is_valid());
        assert_eq!(AudioStreams::TOPIC, "audio.streams");
        assert_eq!(AudioStreams::VERSION, 1);
    }
}
