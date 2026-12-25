//! Calls, sound and notes over the mesh: a call on the phone can be offered to a paired
//! device, answered, talked and hung up from either side; notes can be mirrored, all gated
//! by [`Right::Call`] (off after pairing), everything encrypted; two-way calls need it both ways.

use crate::audio_link;
use crate::device;
use crate::node::{Effect, Node};
use crate::voice::{Codec, OPUS};
use crate::wire::Frame;
use std::collections::BTreeMap;
use ultar_bus::messages::mesh::{Capability, Right};
use ultar_bus::messages::mesh_calls::{
    CallAudio, CallIncoming, CallPhase, CallProgress, NoteRemote,
};
use ultar_bus::messages::notify::Urgency;

/// Longest mirrored title.
pub const MAX_TITLE: usize = 128;
/// Longest mirrored body.
pub const MAX_TEXT: usize = 1024;
/// Longest application id of a mirrored notification.
pub const MAX_APP: usize = 64;

fn cut(mut text: String, max: usize) -> String {
    let mut end = max.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

fn urgency_word(urgency: Urgency) -> u8 {
    match urgency {
        Urgency::Low => 0,
        Urgency::Normal => 1,
        Urgency::High => 2,
    }
}

fn urgency_from(word: u8) -> Urgency {
    match word {
        0 => Urgency::Low,
        2 => Urgency::High,
        _ => Urgency::Normal,
    }
}

struct Incoming {
    peer: String,
    active: bool,
    /// The offering device hears Opus.
    opus: bool,
}

/// The calls a node is involved in and its notification counter.
#[derive(Default)]
pub(crate) struct Calls {
    next: u64,
    out: BTreeMap<u64, String>,
    incoming: BTreeMap<u64, Incoming>,
    /// The coder of the calls whose voice travels as Opus (the others: PCM).
    voices: BTreeMap<u64, Codec>,
    /// This device speaks and hears PCM only ([`Node::set_opus`]).
    pcm_only: bool,
    note_seq: u64,
    pub(crate) media: crate::media_link::Media,
}

impl Calls {
    /// Offer ids start at a number of the device's own, so that the offers of two phones
    /// never meet on the desk (the desk keys its incoming offers by id alone).
    pub(crate) fn salted(device_id: &str) -> Calls {
        let salt = device_id.bytes().fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
        Calls {
            next: u64::from(salt) << 32,
            media: crate::media_link::Media::salted(device_id),
            ..Calls::default()
        }
    }

    /// The call `id` runs with `peer` (offered by this device, or answered here).
    fn runs(&self, id: u64, peer: &str) -> bool {
        let answered = |c: &Incoming| c.peer == peer && c.active;
        self.out.get(&id).is_some_and(|p| p == peer) || self.incoming.get(&id).is_some_and(answered)
    }

    /// A call with `peer` rings or runs.
    pub(crate) fn with(&self, peer: &str) -> bool {
        self.out.values().any(|p| p == peer) || self.incoming.values().any(|c| c.peer == peer)
    }

    /// The voice of call `id` travels as Opus from now on; `false`: PCM.
    fn begin_opus(&mut self, id: u64) -> bool {
        let codec = Codec::new().filter(|_| !self.pcm_only);
        let ready = codec.is_some();
        self.voices.extend(codec.map(|c| (id, c)));
        ready
    }

    /// The coders of calls that are over go.
    fn tidy(&mut self) {
        let (out, incoming) = (&self.out, &self.incoming);
        let open = |id: &u64| out.contains_key(id) || incoming.contains_key(id);
        self.voices.retain(|id, _| open(id));
    }

    /// Removes every call with `peer` and reports them failed (the link is gone).
    pub(crate) fn peer_down(&mut self, peer: &str) -> Vec<Effect> {
        let mut effects = Vec::new();
        let out: Vec<u64> = self
            .out
            .iter()
            .filter(|(_, p)| p.as_str() == peer)
            .map(|(id, _)| *id)
            .collect();
        for id in out {
            self.out.remove(&id);
            effects.push(Effect::CallProgress(CallProgress {
                id,
                device: peer.to_owned(),
                phase: CallPhase::Failed,
            }));
        }
        let incoming: Vec<u64> = self
            .incoming
            .iter()
            .filter(|(_, c)| c.peer == peer)
            .map(|(id, _)| *id)
            .collect();
        for id in incoming {
            self.incoming.remove(&id);
            effects.push(Effect::CallProgress(CallProgress {
                id,
                device: peer.to_owned(),
                phase: CallPhase::Failed,
            }));
        }
        self.tidy();
        effects
    }
}

impl Node {
    /// Whether calls of this device may use Opus (standard: yes). Without it they travel as
    /// PCM, as with a device of an older version.
    pub fn set_opus(&mut self, on: bool) {
        self.calls.pcm_only = !on;
    }

    /// Offers the call that rings here to one paired device; `0` when no offer went out.
    pub fn call_offer(&mut self, device: &str, caller: &str, video: bool) -> (u64, Vec<Effect>) {
        let can = self.links.get(device).is_some_and(|l| {
            self.paired(device)
                && l.device
                    .as_ref()
                    .is_some_and(|d| d.can(Capability::AudioIn) && d.can(Capability::AudioOut))
        });
        if !can {
            return (0, Vec::new());
        }
        self.calls.next += 1;
        let id = self.calls.next;
        self.calls.out.insert(id, device.to_owned());
        let opus = (!self.calls.pcm_only).then(|| OPUS.to_owned());
        let effects = vec![
            Effect::Send(
                device.to_owned(),
                Frame::Call {
                    id,
                    caller: device::clean_name(caller),
                    video,
                    voices: opus.into_iter().collect(),
                },
            ),
            Effect::CallProgress(CallProgress {
                id,
                device: device.to_owned(),
                phase: CallPhase::Offered,
            }),
        ];
        (id, effects)
    }

    /// This device answers or declines the call `id` (offered by a paired device).
    pub fn call_answer(&mut self, id: u64, accept: bool) -> Vec<Effect> {
        let Some(offered) = self.calls.incoming.get(&id) else {
            return Vec::new();
        };
        if offered.active {
            return Vec::new();
        }
        let peer = offered.peer.clone();
        if !accept {
            self.calls.incoming.remove(&id);
            let answer = Frame::CallAnswer {
                id,
                accept,
                voice: None,
            };
            return vec![
                Effect::Send(peer.clone(), answer),
                Effect::CallProgress(CallProgress {
                    id,
                    device: peer,
                    phase: CallPhase::Declined,
                }),
            ];
        }
        let opus = offered.opus;
        if let Some(offered) = self.calls.incoming.get_mut(&id) {
            offered.active = true;
        }
        let opus = opus && self.calls.begin_opus(id);
        let answer = Frame::CallAnswer {
            id,
            accept,
            voice: opus.then(|| OPUS.to_owned()),
        };
        vec![
            Effect::Send(peer.clone(), answer),
            Effect::CallProgress(CallProgress {
                id,
                device: peer,
                phase: CallPhase::Accepted,
            }),
        ]
    }

    /// Hangs up from this side; nothing when no such call is open here.
    pub fn call_end(&mut self, id: u64) -> Vec<Effect> {
        self.calls.voices.remove(&id);
        if let Some(peer) = self.calls.out.remove(&id) {
            return vec![
                Effect::Send(peer.clone(), Frame::CallEnd { id }),
                Effect::CallProgress(CallProgress {
                    id,
                    device: peer,
                    phase: CallPhase::Ended,
                }),
            ];
        }
        if let Some(offered) = self.calls.incoming.remove(&id) {
            return vec![
                Effect::Send(offered.peer.clone(), Frame::CallEnd { id }),
                Effect::CallProgress(CallProgress {
                    id,
                    device: offered.peer,
                    phase: CallPhase::Ended,
                }),
            ];
        }
        Vec::new()
    }

    /// Sends one voice frame (20 ms of PCM) toward the paired device `device`, coded as the
    /// two agreed; refused for bytes of the wrong size, an unknown call, or a device that is
    /// not paired.
    pub fn call_audio(&mut self, device: &str, id: u64, seq: u64, pcm: &[u8]) -> Vec<Effect> {
        let may = self.calls.runs(id, device) && self.paired(device);
        if !may || !audio_link::is_frame(pcm) {
            return Vec::new();
        }
        let frame = match self.calls.voices.get_mut(&id) {
            Some(codec) => {
                let Some(packet) = codec.pack(pcm) else {
                    return Vec::new();
                };
                let opus = device::encode(&packet);
                Frame::CallVoice { id, seq, opus }
            }
            None => {
                let pcm = device::encode(pcm);
                Frame::CallAudio { id, seq, pcm }
            }
        };
        vec![Effect::Send(device.to_owned(), frame)]
    }

    /// The local notifyd reports a notification to mirror; a confidential one (a password,
    /// a one-time code) never leaves this device.
    pub fn note_mirror(
        &mut self,
        title: &str,
        text: &str,
        app: &str,
        urgency: Urgency,
        confidential: bool,
        hide_on_locked: bool,
    ) -> Vec<Effect> {
        if confidential || (title.is_empty() && text.is_empty()) {
            return Vec::new();
        }
        self.calls.note_seq += 1;
        let seq = self.calls.note_seq;
        self.links
            .iter()
            .filter(|(id, l)| {
                self.paired(id) && l.device.as_ref().is_some_and(|d| d.can(Capability::Screen))
            })
            .map(|(id, _)| {
                Effect::Send(
                    id.clone(),
                    Frame::Note {
                        seq,
                        title: cut(title.to_owned(), MAX_TITLE),
                        text: cut(text.to_owned(), MAX_TEXT),
                        app: cut(app.to_owned(), MAX_APP),
                        urgency: urgency_word(urgency),
                        hide_on_locked,
                    },
                )
            })
            .collect()
    }

    pub(crate) fn on_call_frame(&mut self, peer: &str, frame: Frame) -> Vec<Effect> {
        match frame {
            Frame::Call {
                id,
                caller,
                video,
                voices,
            } => {
                let opus = voices.iter().any(|v| v == OPUS);
                self.on_call(peer, id, caller, (video, opus))
            }
            Frame::CallAnswer { id, accept, voice } => {
                let opus = voice.as_deref() == Some(OPUS);
                self.on_call_answer(peer, id, accept, opus)
            }
            Frame::CallEnd { id } => self.on_call_end(peer, id),
            Frame::CallAudio { id, seq, pcm } => self.on_call_audio(peer, id, seq, pcm),
            Frame::CallVoice { id, seq, opus } => self.on_call_voice(peer, id, seq, &opus),
            Frame::Note {
                title,
                text,
                app,
                urgency,
                hide_on_locked,
                ..
            } => self.on_note(peer, title, text, app, urgency, hide_on_locked),
            _ => Vec::new(),
        }
    }

    fn on_call(
        &mut self,
        peer: &str,
        id: u64,
        caller: String,
        (video, opus): (bool, bool),
    ) -> Vec<Effect> {
        let can = self.config.capabilities.contains(&Capability::AudioIn)
            && self.config.capabilities.contains(&Capability::AudioOut);
        // No right: nothing rings here (the offering device learns nothing).
        if !can || !self.allows(peer, Right::Call) || self.calls.incoming.contains_key(&id) {
            return Vec::new();
        }
        let from_name = self
            .links
            .get(peer)
            .and_then(|l| l.device.as_ref())
            .map_or_else(|| "device".to_owned(), |d| d.name.clone());
        self.calls.incoming.insert(
            id,
            Incoming {
                peer: peer.to_owned(),
                active: false,
                opus,
            },
        );
        vec![Effect::CallIncoming(CallIncoming {
            id,
            from: peer.to_owned(),
            from_name,
            caller,
            video,
        })]
    }

    fn on_call_answer(
        &mut self,
        peer: &str,
        id: u64,
        accept: bool,
        opus: bool,
    ) -> Vec<Effect> {
        let Some(out) = self.calls.out.get(&id) else {
            return Vec::new();
        };
        if out != peer {
            return Vec::new();
        }
        let phase = if accept {
            if opus {
                self.calls.begin_opus(id);
            }
            CallPhase::Accepted
        } else {
            self.calls.out.remove(&id);
            CallPhase::Declined
        };
        vec![Effect::CallProgress(CallProgress {
            id,
            device: peer.to_owned(),
            phase,
        })]
    }

    fn on_call_end(&mut self, peer: &str, id: u64) -> Vec<Effect> {
        if let Some(out) = self.calls.out.get(&id) {
            if out != peer {
                return Vec::new();
            }
            self.calls.out.remove(&id);
            self.calls.tidy();
            return vec![Effect::CallProgress(CallProgress {
                id,
                device: peer.to_owned(),
                phase: CallPhase::Ended,
            })];
        }
        if let Some(offered) = self.calls.incoming.get(&id) {
            if offered.peer != peer {
                return Vec::new();
            }
            self.calls.incoming.remove(&id);
            self.calls.tidy();
            return vec![Effect::CallProgress(CallProgress {
                id,
                device: peer.to_owned(),
                phase: CallPhase::Ended,
            })];
        }
        Vec::new()
    }

    /// The voice of call `id` is taken from `peer`.
    fn hears(&self, peer: &str, id: u64) -> bool {
        self.calls.runs(id, peer) && self.allows(peer, Right::Call)
    }

    fn on_call_audio(&mut self, peer: &str, id: u64, seq: u64, pcm: String) -> Vec<Effect> {
        let fits = device::decode(&pcm).is_some_and(|bytes| audio_link::is_frame(&bytes));
        if !fits || !self.hears(peer, id) {
            return Vec::new();
        }
        vec![Effect::CallAudio(CallAudio {
            id,
            seq,
            pcm,
            device: peer.to_owned(),
        })]
    }

    fn on_call_voice(&mut self, peer: &str, id: u64, seq: u64, opus: &str) -> Vec<Effect> {
        if !self.hears(peer, id) {
            return Vec::new();
        }
        let codec = self.calls.voices.get_mut(&id);
        let Some((codec, packet)) = codec.zip(device::decode(opus)) else {
            return Vec::new();
        };
        let heard = codec.unpack(seq, &packet).into_iter();
        let audio = |(seq, pcm): (u64, Vec<u8>)| {
            Effect::CallAudio(CallAudio {
                id,
                seq,
                pcm: device::encode(&pcm),
                device: peer.to_owned(),
            })
        };
        heard.map(audio).collect()
    }

    fn on_note(
        &mut self,
        peer: &str,
        title: String,
        text: String,
        app: String,
        urgency: u8,
        hide_on_locked: bool,
    ) -> Vec<Effect> {
        let fits = !(title.is_empty() && text.is_empty())
            && title.len() <= MAX_TITLE
            && text.len() <= MAX_TEXT
            && app.len() <= MAX_APP;
        let wanted = self.config.capabilities.contains(&Capability::Screen);
        if !fits || !wanted || !self.allows(peer, Right::Call) {
            return Vec::new();
        }
        let from_name = self
            .links
            .get(peer)
            .and_then(|l| l.device.as_ref())
            .map_or_else(|| "device".to_owned(), |d| d.name.clone());
        vec![Effect::Note(NoteRemote {
            from: peer.to_owned(),
            from_name,
            title,
            text,
            app,
            urgency: urgency_from(urgency),
            hide_on_locked,
        })]
    }
}
