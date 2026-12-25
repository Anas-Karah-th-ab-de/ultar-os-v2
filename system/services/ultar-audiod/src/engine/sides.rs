//! More than one output at a time (OFFEN-PLAN 8.2c T2): calls may have an output and a
//! microphone of their own (a headset), and an app may be given an output. Every such output
//! ([`Side`]) has its own card, mixer and queue beside the default one; a stream plays there as
//! long as that card is there and in the default output otherwise – without the program
//! noticing. A call ducks media on every output, and the echo canceller knows what every
//! speaker plays.

use super::play::{Queue, Shape};
use super::{Engine, Holder, REOPEN};
use crate::align::Ear;
use crate::capture::mono_of;
use crate::conn::{Conn, Phase};
use crate::device::{Device, Listen};
use crate::mix::Mix;
use crate::nodecards::BUILT_IN;
use crate::resample::Resampler;
use std::io;
use std::time::Instant;
use ultar_audio_stream::{Class, CARD_RATE};
use ultar_hal_linux::sound::node::Position;

/// Outputs beside the default one at the same time at most.
const MAX_SIDES: usize = 4;

/// Opens the microphone with this id (a card that is not open for playing).
pub type MicOpener = Box<dyn FnMut(&str) -> io::Result<Box<dyn Device>> + Send>;

/// What the person chose beside the default output and microphone. The service leaves out the
/// default card itself and cards that are not there.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Routes {
    /// The output of calls and their ringing.
    pub call: Option<String>,
    /// The microphone of calls.
    pub call_mic: Option<String>,
    /// The outputs of apps.
    pub apps: Vec<(Holder, String)>,
    /// Volume and mute as a gain (per mille) of cards without a control of their own.
    pub gains: Vec<(String, u16)>,
}

/// One output beside the default one.
struct Side {
    id: String,
    device: Option<Box<dyn Device>>,
    next_open: Option<Instant>,
    mix: Mix,
    queue: Queue,
}

/// The microphone of calls when it is another than the default one.
struct CallMic {
    opener: Option<MicOpener>,
    /// The card opened only to record from it, and its id.
    device: Option<(String, Box<dyn Device>)>,
    next_open: Option<Instant>,
    /// What piled up before the call is thrown away.
    fresh: bool,
    to16: Resampler,
    far16: Resampler,
}

/// Everything between the streams and the cards.
pub(super) struct Outs {
    /// `accessibility.mono_audio`: both channels in every speaker.
    pub(super) mono: bool,
    /// What everything played in the default output is multiplied with (per mille): volume and
    /// mute of cards whose node has no control of its own.
    pub(super) master: u16,
    routes: Routes,
    sides: Vec<Side>,
    mic: CallMic,
}

impl Default for Outs {
    fn default() -> Self {
        Outs {
            mono: false,
            master: 1000,
            routes: Routes::default(),
            sides: Vec::new(),
            mic: CallMic {
                opener: None,
                device: None,
                next_open: None,
                fresh: true,
                to16: Resampler::new(CARD_RATE, 16_000),
                far16: Resampler::new(CARD_RATE, 16_000),
            },
        }
    }
}

/// What a call hears of its own microphone this round.
pub(super) struct CallSound {
    pub(super) mic48: Vec<f32>,
    pub(super) mic16: Vec<f32>,
    /// What the speakers played meanwhile (16 kHz), and whether it comes frame for frame.
    pub(super) far16: Vec<f32>,
    pub(super) paired: bool,
}

/// What was read of a microphone, and where it was right after.
type Heard = (Vec<f32>, Option<Position>);

fn class_of(c: &Conn) -> Option<Class> {
    match &c.phase {
        Phase::Open(o) => Some(o.hello.class),
        _ => None,
    }
}

/// Whether `c` is a call that records.
pub(super) fn is_call(c: &Conn) -> bool {
    class_of(c) == Some(Class::Call) && c.records()
}

impl Outs {
    /// The output `c` is to play in when it is another than the default one: the one its app was
    /// given, or for a call and its ringing the output of calls.
    fn wanted(&self, c: &Conn) -> Option<&str> {
        let class = class_of(c)?;
        let given = c.holder.as_ref().and_then(|h| {
            let mut apps = self.routes.apps.iter();
            apps.find(|(of, _)| of == h).map(|(_, id)| id.as_str())
        });
        let call = matches!(class, Class::Call | Class::Ring);
        given.or_else(|| self.routes.call.as_deref().filter(|_| call))
    }

    fn open_side(&self, id: &str) -> Option<usize> {
        let there = |s: &Side| s.id == id && s.device.is_some();
        self.sides.iter().position(there)
    }

    fn gain_of(&self, id: &str) -> u16 {
        let mut gains = self.routes.gains.iter();
        gains.find(|(of, _)| of == id).map_or(1000, |(_, g)| *g)
    }

    /// No output beside the default one has anything to play.
    pub(super) fn quiet(&self) -> bool {
        let still = |s: &Side| s.mix.is_empty() && s.queue.tail == 0;
        self.sides.iter().all(still)
    }

    /// The mixer the stream `id` is in: of an output beside the default one, or `main`.
    pub(super) fn mix_of<'a>(&'a mut self, main: &'a mut Mix, id: u64) -> &'a mut Mix {
        let mut sides = self.sides.iter_mut();
        sides.find(|s| s.mix.has(id)).map_or(main, |s| &mut s.mix)
    }

    /// The streams that ended without anything left to play.
    pub(super) fn reap(&mut self, gone: &mut Vec<u64>) {
        for s in &mut self.sides {
            gone.extend(s.mix.reap());
        }
    }

    /// The microphone of calls is closed; the next call hears nothing of before.
    pub(super) fn close_call_mic(&mut self) {
        let mic = &mut self.mic;
        (mic.device, mic.next_open, mic.fresh) = (None, None, true);
    }

    /// Adds to `far` what the outputs beside the default one played while the microphone `ear`
    /// heard the frames just read; `false`: one of them does not say where it is.
    pub(super) fn sides_heard(&mut self, ear: Ear, mic: &Position, far: &mut [f32]) -> bool {
        self.sides.iter_mut().all(|s| {
            let mut dev = s.device.iter_mut();
            dev.all(|dev| s.queue.heard(dev.as_mut(), ear, mic, far))
        })
    }

    pub(super) fn sides_forget(&mut self, ear: Ear) {
        self.sides.iter_mut().for_each(|s| s.queue.forget(ear));
    }

    /// The microphone of the output `call` beside the default one runs (calls record from it), and
    /// no other one.
    pub(super) fn listen_sides(&mut self, call: Option<&str>) {
        for s in &mut self.sides {
            let own = call == Some(s.id.as_str());
            if let Some(dev) = s.device.as_mut() {
                // (one that does not start records nothing, and is tried again)
                let _ = dev.listen(Listen { main: false, own });
            }
        }
    }

    /// Whether the stream `id` plays in an output beside the default one that is there.
    pub(super) fn holds(&self, id: u64) -> bool {
        let here = |s: &Side| s.device.is_some() && s.mix.has(id);
        self.sides.iter().any(here)
    }
}

impl Engine {
    /// Opens the microphones of calls with `opener` (without one calls hear the default one).
    pub fn set_call_mic(&mut self, opener: MicOpener) {
        self.outs.mic.opener = Some(opener);
    }

    /// The person's choice of outputs for calls and apps; running streams move at once.
    pub fn set_routes(&mut self, routes: Routes) {
        if self.outs.routes.call_mic != routes.call_mic {
            self.outs.close_call_mic();
        }
        self.outs.routes = routes;
    }

    /// The outputs beside the default one that are open now.
    pub fn sides_open(&self) -> Vec<String> {
        let open = self.outs.sides.iter().filter(|s| s.device.is_some());
        open.map(|s| s.id.clone()).collect()
    }

    /// Opens the outputs somebody wants, closes those nobody uses any more, and moves every
    /// stream to where it belongs.
    pub(super) fn arrange(&mut self, now: Instant) {
        let mut wanted: Vec<String> = Vec::new();
        for c in self.conns.iter().filter(|c| c.voice) {
            let id = self.outs.wanted(c);
            if let Some(id) = id.filter(|id| !wanted.iter().any(|w| w == id)) {
                wanted.push(id.to_owned());
            }
        }
        for id in &wanted {
            let known = self.outs.sides.iter().any(|s| &s.id == id);
            if !known && self.outs.sides.len() < MAX_SIDES {
                self.outs.sides.push(Side {
                    id: id.clone(),
                    device: None,
                    next_open: None,
                    mix: Mix::new(),
                    queue: Queue::default(),
                });
            }
        }
        for s in &mut self.outs.sides {
            let due = s.next_open.is_none_or(|t| now >= t);
            if s.device.is_none() && due && wanted.contains(&s.id) {
                s.device = (self.opener)(Some(s.id.as_str())).ok();
                s.next_open = Some(now + REOPEN);
            }
        }
        self.place();
        self.outs.sides.retain(|s| {
            let still = s.device.is_none() || s.queue.tail == 0;
            wanted.contains(&s.id) || !(s.mix.is_empty() && still)
        });
    }

    /// Every open stream goes to the mixer of the output it is to play in.
    fn place(&mut self) {
        for c in self.conns.iter().filter(|c| c.voice) {
            if !matches!(c.phase, Phase::Open(_)) {
                continue; // it plays out where it is
            }
            let want = self.outs.wanted(c).and_then(|id| self.outs.open_side(id));
            let sides = &mut self.outs.sides;
            let at = sides.iter().position(|s| s.mix.has(c.id));
            if at == want {
                continue;
            }
            let voice = match at {
                Some(i) => sides[i].mix.take(c.id),
                None => self.mix.take(c.id),
            };
            match (voice, want) {
                (Some(v), Some(i)) => sides[i].mix.put(v),
                (Some(v), None) => self.mix.put(v),
                (None, _) => {}
            }
        }
    }

    /// The output `id` beside the default one ends (it is the default one now, or its card is
    /// gone): its streams go on in the default output.
    pub(super) fn close_side(&mut self, id: &str) {
        for s in self.outs.sides.iter_mut().filter(|s| s.id == id) {
            s.device = None;
            s.queue = Queue::default();
            for v in s.mix.take_all() {
                self.mix.put(v);
            }
        }
    }

    pub(super) fn pass_sides(&mut self, far: &mut [f32]) {
        for s in &mut self.outs.sides {
            let at = s.device.as_mut().and_then(|d| d.position_own());
            s.queue.pass(at, far);
        }
    }

    /// A call or a ring in one output ducks media in all of them.
    pub(super) fn duck_together(&mut self) {
        let mut all = self.mix.active_classes();
        for s in &self.outs.sides {
            for (a, b) in all.iter_mut().zip(s.mix.active_classes()) {
                *a |= b;
            }
        }
        self.mix.set_elsewhere(all);
        for s in &mut self.outs.sides {
            s.mix.set_elsewhere(all);
        }
    }

    pub(super) fn play_sides(&mut self, now: Instant) {
        let mut gone = Vec::new();
        for i in 0..self.outs.sides.len() {
            let gain = self.outs.gain_of(&self.outs.sides[i].id);
            let shape = Shape {
                mono: self.outs.mono,
                gain,
            };
            let s = &mut self.outs.sides[i];
            let Some(dev) = s.device.as_mut() else {
                continue;
            };
            let done = (&mut self.finished, now);
            if s.queue
                .fill(dev.as_mut(), &mut s.mix, shape, done)
                .is_err()
            {
                gone.push(s.id.clone());
            }
        }
        for id in gone {
            self.close_side(&id);
        }
    }

    /// The microphone calls record from, when they have one of their own and a call records.
    pub(super) fn call_mic_id(&self) -> Option<String> {
        let id = self.outs.routes.call_mic.clone();
        id.filter(|_| self.conns.iter().any(is_call))
    }

    /// The microphone of calls for this round (`None`: no call records, none is chosen, or it is
    /// not there – then calls hear the default one). `by_clock`: what the speakers played.
    pub(super) fn call_sound(&mut self, by_clock: &[f32], now: Instant) -> Option<CallSound> {
        let Some(id) = self.call_mic_id() else {
            self.outs.close_call_mic();
            return None;
        };
        let fresh = std::mem::take(&mut self.outs.mic.fresh);
        if fresh {
            self.forget_ear(Ear::Call);
        }
        let Some((mic48, at)) = self.read_call_mic(&id, fresh, now) else {
            self.outs.mic.fresh = true;
            return None;
        };
        let far = self.far_end(Ear::Call, at, mic48.len());
        let (mut mic16, mut far16) = (Vec::new(), Vec::new());
        self.outs.mic.to16.process(&mic48, &mut mic16);
        let played = far.as_deref().unwrap_or(by_clock);
        self.outs.mic.far16.process(played, &mut far16);
        Some(CallSound {
            mic48,
            mic16,
            far16,
            paired: far.is_some(),
        })
    }

    /// Reads the card `id`: the default output's own microphone, the one of an output that is
    /// open anyway, or a card opened only to record.
    fn read_call_mic(&mut self, id: &str, fresh: bool, now: Instant) -> Option<Heard> {
        let main = self.output.as_deref().unwrap_or(BUILT_IN) == id;
        let held = if main {
            Some(self.card.device.as_mut()?)
        } else {
            let side = self.outs.open_side(id);
            side.and_then(|i| self.outs.sides[i].device.as_mut())
        };
        if let Some(dev) = held {
            let mic48 = heard(fresh, |buf| dev.read_own(buf))?;
            return Some((mic48, dev.position_own()));
        }
        let mic = &mut self.outs.mic;
        let due = mic.next_open.is_none_or(|t| now >= t);
        if mic.device.is_none() && due {
            mic.next_open = Some(now + REOPEN);
            let open = mic.opener.as_mut().and_then(|open| open(id).ok());
            // it runs as long as the call records: closing it ([`Outs::close_call_mic`]) ends it
            let who = Listen {
                main: true,
                own: false,
            };
            let running = open.and_then(|mut d| d.listen(who).is_ok().then_some(d));
            mic.device = running.map(|d| (id.to_owned(), d));
        }
        let (_, dev) = mic.device.as_mut()?;
        let mic48 = heard(fresh, |buf| dev.read(buf));
        let at = dev.position();
        if mic48.is_none() {
            mic.device = None;
        }
        mic48.map(|m| (m, at))
    }
}

/// What a microphone heard since the last look (48 kHz, mono); with `fresh` what piled up before
/// is thrown away. `None` when the card is gone.
fn heard(
    fresh: bool,
    mut read: impl FnMut(&mut [i16]) -> io::Result<usize>,
) -> Option<Vec<f32>> {
    let mut buf = vec![0i16; 9600];
    if fresh {
        for _ in 0..64 {
            if !matches!(read(&mut buf), Ok(n) if n > 0) {
                break;
            }
        }
    }
    let mut mic48 = Vec::new();
    for _ in 0..4 {
        match read(&mut buf) {
            Ok(0) => break,
            Ok(n) => mic48.extend(mono_of(&buf[..n])),
            Err(_) => return None,
        }
    }
    Some(mic48)
}
