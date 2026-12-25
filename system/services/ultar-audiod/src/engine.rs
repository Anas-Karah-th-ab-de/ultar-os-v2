//! The engine of the sound server: the one holder of the card. It accepts the streams of
//! the programs, mixes what they play, keeps the card's queue short and full, and fans the
//! microphone out to everyone who may record. No threads, no bus: [`Engine::step`] does one
//! round of everything and takes the time as an argument, so the tests drive it with a
//! clock of their own.

use crate::conn::{read_some, Conn, Greeted, Phase, Rights};
use crate::device::Device;
use crate::mix::Mix;
use crate::resample::Resampler;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_audio_stream::{Status, CARD_RATE};
use ultar_service::peercred::peer_credentials;
use ultar_service::socket::{bind_listener_for, ensure_parent};

mod apps;
mod clips;
mod holders;
mod level;
mod listen;
mod play;
mod record;
mod sides;
pub use holders::Holder;
pub use level::{percent as level_percent, LEVEL_FRAMES};
use listen::Lis;
pub use sides::{MicOpener, Routes};

/// Frames mixed at once (5 ms).
pub const PERIOD: usize = 240;
/// Frames the queue of a card that does not say where it is is kept at (10 ms), by the clock.
pub const QUEUE: u64 = 480;
/// Frames the queue of a card that says where it is is kept at (60 ms): the kernel's drivers put
/// 50 ms of silence in front of the first sound, and a USB card has 48 ms of packets on their way.
pub const QUEUE_SEEN: u64 = 2880;
/// The queue a card that does not take more is assumed to hold (200 ms).
const FULL: u64 = 9600;
/// Streams open at the same time at most.
pub const MAX_STREAMS: usize = 16;
/// Connections (with those still sending their hello) at most.
const MAX_CONNS: usize = 32;
/// Longest time one step accounts for (after a stop of the process the clock does not
/// run away).
const MAX_STEP_FRAMES: u64 = CARD_RATE as u64;
/// How long a missing card waits before it is looked for again.
pub const REOPEN: Duration = Duration::from_secs(2);
/// How long the microphone stays on after the last one who heard it, so that whoever listens in
/// pieces does not switch it on and off; the person's master switch turns it off at once.
pub const LINGER: Duration = Duration::from_secs(1);
/// Silence after which the output of a card stops until the next sound.
pub const REST: Duration = Duration::from_secs(10);
/// Samples of one chunk of the microphone for the bus (20 ms at 16 kHz).
pub const CHUNK: usize = 320;

/// One socket programs connect to; the socket is the identity.
pub struct ListenerSpec {
    /// Where the socket is made.
    pub path: PathBuf,
    /// The identity of whoever connects (a bus identity such as `system.calld`).
    pub identity: String,
    /// What that identity may do.
    pub rights: Rights,
    /// The one user id that is this identity: the kernel's peer credentials of every
    /// connection must say it, otherwise the connection is closed. The socket itself may be
    /// open to everybody; being allowed to connect is not being the identity.
    pub uid: Uid,
    /// The id of the app whose user id the launcher gives at run time (the identity is
    /// `app.<id>`), if it is not known at start; the service fills `uid` when it knows it.
    pub app: Option<String>,
    /// File mode of the socket.
    pub mode: Option<u32>,
    /// A launcher profile instead of one user: whoever connects must run as an app of this
    /// profile (apps from other systems, `app.foreign`); the service keeps the members current.
    /// `uid` is then not looked at.
    pub profile: Option<(String, Members)>,
    /// With a profile: its apps that may record (nobody: `None`, or an empty list).
    pub mic: Option<Members>,
}

/// The user ids of the installed apps of a launcher profile (empty: nobody is let in).
pub type Members = Arc<std::sync::Mutex<Vec<u32>>>;

/// A user id that may become known later (`NO_UID` until then: nobody is let in).
pub type Uid = Arc<AtomicU32>;

/// The user id nobody has.
pub const NO_UID: u32 = u32::MAX;

/// A user id that is known now.
pub fn known_uid(uid: u32) -> Uid {
    Arc::new(AtomicU32::new(uid))
}

/// What the engine tells the service around it.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// The identities that record now (sorted, each once).
    Mic(Vec<String>),
    /// The apps with an open stream now, playing or recording (sorted, each once).
    Streams(Vec<Holder>),
    /// 20 ms of microphone at 16 kHz for the bus topic `audio.mic`.
    Chunk(Vec<i16>),
    /// A clip of the bus is played out (`ok`) or could not be played.
    ClipDone {
        /// The request it belongs to.
        request: u64,
        /// It was played.
        ok: bool,
    },
    /// The card appeared (`true`) or went.
    Card(bool),
    /// The level of the microphone of the last 100 ms, 0–100 (only while watched).
    Level(u8),
}

/// Counters for the log and the tests.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Stats {
    /// Streams opened.
    pub opened: u64,
    /// Streams refused for a missing right.
    pub denied: u64,
    /// Connections closed because the peer's user id is not the identity's.
    pub wrong_peer: u64,
    /// Times the card was lost.
    pub card_lost: u64,
}

/// A clip of the bus on its way into the mixer.
struct Clip {
    request: u64,
    rest: VecDeque<(f32, f32)>,
}

/// Opens the card of the output with the given id (`None`: the default one).
pub type Opener = Box<dyn FnMut(Option<&str>) -> io::Result<Box<dyn Device>> + Send>;

/// The engine.
pub struct Engine {
    failed: Vec<String>,
    listeners: Vec<Lis>,
    conns: Vec<Conn>,
    mix: Mix,
    opener: Opener,
    /// The output the sound goes to (`None`: the default card).
    output: Option<String>,
    /// The card and the clock that paces it.
    card: CardState,
    /// What the microphone side keeps: the rates for the bus topic and who records.
    echo: EchoState,
    /// What is done to the sound before the cards, and the outputs beside the default one.
    outs: sides::Outs,
    clips: HashMap<u64, Clip>,
    /// Streams the mixer finished while mixing, to be taken away in `finish`.
    finished: Vec<u64>,
    next_id: u64,
    events: Vec<Event>,
    stats: Stats,
}

struct CardState {
    device: Option<Box<dyn Device>>,
    next_open: Option<Instant>,
    last: Option<Instant>,
    frac: f64,
    queue: play::Queue,
    fresh: bool,
    /// When somebody heard the microphone last.
    heard: Option<Instant>,
    /// The microphone did not start: it is tried again then.
    deaf: Option<Instant>,
    /// When a card was lost while it played or recorded.
    lost: Option<Instant>,
}

struct EchoState {
    mic16: Resampler,
    far16: Resampler,
    bus_users: Vec<String>,
    bus_acc: Vec<i16>,
    mic_now: Vec<String>,
    /// The apps with an open stream as last told ([`Event::Streams`]).
    streams_now: Vec<Holder>,
    /// The microphone's level for whoever watches it.
    level: level::Level,
    /// The person's master switch is off (`privacy.microphone`): nobody hears the microphone.
    mic_off: bool,
    /// The volume of apps the person turned down (per mille; the others play at 1000).
    app_gain: Vec<(Holder, u16)>,
}

impl EchoState {
    fn new() -> Self {
        EchoState {
            mic16: Resampler::new(CARD_RATE, 16_000),
            far16: Resampler::new(CARD_RATE, 16_000),
            bus_users: Vec::new(),
            bus_acc: Vec::new(),
            mic_now: Vec::new(),
            streams_now: Vec::new(),
            level: level::Level::default(),
            mic_off: false,
            app_gain: Vec::new(),
        }
    }
}

impl Engine {
    /// Binds the sockets of `specs`; the card is looked for with `opener`.
    pub fn new(specs: Vec<ListenerSpec>, opener: Opener) -> io::Result<Engine> {
        let mut listeners = Vec::new();
        let mut failed = Vec::new();
        for s in specs {
            // one socket that cannot be made (or its directory: a profile's) must not take
            // the sound of everybody else with it: it is reported and left out
            let bind = || bind_listener_for(&s.path, s.mode, None).map_err(io::Error::other);
            let bound = ensure_parent(&s.path, 0o755)
                .and_then(|()| bind())
                .and_then(|l| l.set_nonblocking(true).map(|()| l));
            match bound {
                Ok(listener) => listeners.push(Lis {
                    listener,
                    identity: s.identity,
                    rights: s.rights,
                    uid: s.uid,
                    app: s.app,
                    profile: s.profile,
                    mic: s.mic,
                }),
                Err(_) => failed.push(s.identity),
            }
        }
        Ok(Engine {
            failed,
            listeners,
            conns: Vec::new(),
            mix: Mix::new(),
            opener,
            output: None,
            card: CardState {
                device: None,
                next_open: None,
                last: None,
                frac: 0.0,
                queue: play::Queue::default(),
                fresh: true,
                heard: None,
                deaf: None,
                lost: None,
            },
            echo: EchoState::new(),
            outs: sides::Outs::default(),
            clips: HashMap::new(),
            finished: Vec::new(),
            next_id: 1,
            events: Vec::new(),
            stats: Stats::default(),
        })
    }

    /// The apps whose user id the launcher has to tell: `(app id, slot)`.
    pub fn app_slots(&self) -> Vec<(String, Uid)> {
        self.listeners
            .iter()
            .filter_map(|l| Some((l.app.clone()?, l.uid.clone())))
            .collect()
    }

    /// The launcher profiles whose members the service has to keep current.
    pub fn profile_slots(&self) -> Vec<(String, Members)> {
        self.listeners
            .iter()
            .filter_map(|l| l.profile.clone())
            .collect()
    }

    /// Identities whose socket could not be made.
    pub fn failed(&self) -> &[String] {
        &self.failed
    }

    /// The counters.
    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    /// Streams that are open (not counting those still sending their hello).
    pub fn streams(&self) -> usize {
        self.conns
            .iter()
            .filter(|c| matches!(c.phase, Phase::Open(_)))
            .count()
    }

    /// Bytes waiting for each recording client, by identity.
    pub fn recorder_backlogs(&self) -> Vec<(String, usize)> {
        self.conns
            .iter()
            .filter_map(|c| match &c.phase {
                Phase::Open(o) => o.rec.as_ref().map(|r| (c.identity.clone(), r.backlog())),
                _ => None,
            })
            .collect()
    }

    /// There is a card.
    pub fn has_card(&self) -> bool {
        self.card.device.is_some()
    }

    /// Nothing connected and nothing playing: the loop may sleep longer.
    pub fn idle(&self) -> bool {
        self.conns.is_empty()
            && self.mix.is_empty()
            && self.echo.bus_users.is_empty()
            && !self.level_watched()
            && self.card.queue.tail == 0
            && self.outs.quiet()
    }

    /// What happened since the last call.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Both channels summed into each (the accessibility setting), for every stream at once.
    pub fn set_mono(&mut self, on: bool) {
        self.outs.mono = on;
    }

    /// Volume and mute of the output as a gain in per mille (1000: unchanged, 0: silence), for
    /// cards whose volume the card itself cannot set.
    pub fn set_master(&mut self, per_mille: u16) {
        self.outs.master = per_mille.min(1000);
    }

    /// Who asked for the microphone over the bus (`audio.capture`); empty: nobody.
    pub fn set_bus_capture(&mut self, users: Vec<String>) {
        if users.is_empty() {
            self.echo.bus_acc.clear();
        }
        self.echo.bus_users = users;
    }

    /// The person's master switch for the microphone. Off, the card is not read, streams that
    /// only record are refused and the open ones end; a call goes on and sends silence.
    pub fn set_mic_on(&mut self, on: bool) {
        self.echo.mic_off = !on;
        if !on {
            self.set_bus_capture(Vec::new());
            self.set_level_watch(Vec::new());
        }
    }

    /// One round: time passes, programs connect, sound is mixed and the microphone fanned
    /// out.
    pub fn step(&mut self, now: Instant) {
        let frames = self.advance(now);
        self.maintain_card(now);
        self.accept(now);
        self.pump(now);
        self.arrange(now);
        let far = self.play(frames);
        self.record(far, now);
        self.finish();
        self.publish_mic();
        self.publish_streams();
    }

    fn advance(&mut self, now: Instant) -> u64 {
        let Some(last) = self.card.last.replace(now) else {
            return 0;
        };
        let exact = now.saturating_duration_since(last).as_secs_f64() * f64::from(CARD_RATE)
            + self.card.frac;
        let frames = (exact.floor() as u64).min(MAX_STEP_FRAMES);
        self.card.frac = exact - exact.floor();
        frames
    }

    /// Sends the sound to the output `id`, opened at the next step; the streams go on there.
    pub fn set_output(&mut self, id: Option<String>) {
        if self.output != id {
            if let Some(id) = &id {
                self.close_side(id);
            }
            self.output = id;
            self.reopen();
        }
    }

    /// The card is opened anew at the next step (another microphone was chosen).
    pub fn reopen(&mut self) {
        if self.card.device.take().is_some() {
            self.events.push(Event::Card(false));
        }
        self.card.queue = play::Queue::default();
        self.card.fresh = true;
        self.card.next_open = None;
    }

    /// The card that plays is gone. Where there is another one (the built-in card when a headset
    /// was pulled out), the streams go on there at once; a card that fails again and again is
    /// tried every two seconds.
    fn lose_card(&mut self, now: Instant) {
        self.stats.card_lost += 1;
        self.reopen();
        let again = |t: Instant| now.saturating_duration_since(t) < REOPEN;
        if !self.card.lost.replace(now).is_some_and(again) {
            self.maintain_card(now);
        }
        if self.card.device.is_some() {
            return;
        }
        self.card.next_open = Some(now + REOPEN);
        // the streams cannot go on: clients see the end and run silent; those of another
        // output do
        self.conns.retain(|c| {
            let elsewhere = self.outs.holds(c.id);
            if c.voice && !elsewhere {
                self.mix.remove(c.id);
            }
            elsewhere
        });
        for (id, clip) in self.clips.drain() {
            self.mix.remove(id);
            self.events.push(Event::ClipDone {
                request: clip.request,
                ok: false,
            });
        }
    }

    fn maintain_card(&mut self, now: Instant) {
        if let Some(dev) = &self.card.device {
            // no write tells while it rests: a card that was pulled out is noticed here
            let due = self.card.next_open.is_none_or(|t| now >= t);
            if !due || !dev.resting() {
                return;
            }
            self.card.next_open = Some(now + REOPEN);
            if dev.there() {
                return;
            }
            self.reopen();
        }
        if self.card.next_open.is_some_and(|t| now < t) {
            return;
        }
        match (self.opener)(self.output.as_deref()) {
            Ok(d) => {
                self.card.device = Some(d);
                self.card.fresh = true;
                self.card.next_open = None;
                self.events.push(Event::Card(true));
            }
            Err(_) => self.card.next_open = Some(now + REOPEN),
        }
    }

    fn accept(&mut self, now: Instant) {
        for l in &self.listeners {
            while let Ok((sock, _)) = l.listener.accept() {
                // who is on the other end is what the kernel recorded at connect; a
                // kernel that does not say refuses everybody (fail closed)
                let peer = peer_credentials(&sock).ok().map(|c| c.uid);
                let Some(peer) = peer.filter(|u| l.admits(*u)) else {
                    self.stats.wrong_peer += 1;
                    continue;
                };
                if self.conns.len() >= MAX_CONNS || sock.set_nonblocking(true).is_err() {
                    continue;
                }
                let id = self.next_id;
                self.next_id += 1;
                self.conns.push(l.conn(id, peer, sock, now));
            }
        }
    }

    fn status_for(&self, c: &Conn, h: &ultar_audio_stream::Hello) -> Status {
        let open = self
            .conns
            .iter()
            .filter(|o| matches!(o.phase, Phase::Open(_)))
            .count();
        let only_records = h.direction.records() && !h.direction.plays();
        if !c.rights.allow(h) || (self.echo.mic_off && only_records) {
            Status::Denied
        } else if self.card.device.is_none() {
            Status::NoDevice
        } else if open >= MAX_STREAMS {
            Status::TooMany
        } else {
            Status::Ok
        }
    }

    fn pump(&mut self, now: Instant) {
        self.feed_clips();
        for i in 0..self.conns.len() {
            if matches!(self.conns[i].phase, Phase::Hello(_)) {
                match self.conns[i].greet(now) {
                    Greeted::Waiting => {}
                    Greeted::Refused => self.conns[i].phase = Phase::Closing,
                    Greeted::Hello(h) => {
                        let status = self.status_for(&self.conns[i], &h);
                        let sent = self.conns[i].reply(status);
                        if status == Status::Ok && sent {
                            self.stats.opened += 1;
                            let gain = self.app_gain_of(self.conns[i].holder.as_ref());
                            let c = &mut self.conns[i];
                            c.open(h);
                            if h.direction.plays() {
                                c.voice = true;
                                self.mix.add(c.id, h.class, h.volume);
                                self.mix.set_app_gain(c.id, gain);
                            }
                        } else {
                            if status == Status::Denied {
                                self.stats.denied += 1;
                            }
                            self.conns[i].phase = Phase::Closing;
                        }
                    }
                }
            }
            self.pump_open(i);
        }
    }

    fn pump_open(&mut self, i: usize) {
        let c = &mut self.conns[i];
        let id = c.id;
        let Phase::Open(open) = &mut c.phase else {
            return;
        };
        let mut dead = false;
        if let Some(play) = open.play.as_mut() {
            let mix = self.outs.mix_of(&mut self.mix, id);
            let room = mix.room(id);
            if room > 0 {
                match read_some(&mut c.sock, play.bytes_for(room)) {
                    Ok(Some(b)) => mix.push(id, &play.take(&b)),
                    Ok(None) => {}
                    Err(_) => dead = true,
                }
            }
        } else if read_some(&mut c.sock, 64).is_err() {
            // a recording client sends nothing; reading shows that it has gone
            dead = true;
        }
        if let Some(rec) = open.rec.as_mut() {
            dead |= rec.flush(&mut c.sock).is_err();
        }
        if dead {
            if c.voice {
                self.outs.mix_of(&mut self.mix, id).end(id);
            }
            c.phase = Phase::Closing;
        }
    }

    fn finish(&mut self) {
        let mut gone = std::mem::take(&mut self.finished);
        gone.extend(self.mix.reap());
        self.outs.reap(&mut gone);
        gone.sort_unstable();
        for id in &gone {
            if let Some(clip) = self.clips.remove(id) {
                self.events.push(Event::ClipDone {
                    request: clip.request,
                    ok: true,
                });
            }
        }
        self.conns.retain(|c| {
            !(matches!(c.phase, Phase::Closing) && (!c.voice || gone.binary_search(&c.id).is_ok()))
        });
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
