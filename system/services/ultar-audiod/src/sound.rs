//! The sound server's seam to the bus: the engine runs on a thread of its own (it must
//! never wait for the bus), the service loop hands it commands and takes its events.
//!
//! * `audio.capture` (voice control): a lease per caller - the caller asks again within
//!   [`LEASE`] or the microphone goes off, so a program that crashed never leaves it on;
//! * `audio.play`: a short clip, answered when it has been played out;
//! * `audio.mic`: the microphone as chunks of 20 ms at 16 kHz, while somebody leases it;
//! * `audio.mic_state`: who records, for the mark in the shell.

use crate::cards::Nodes;
use crate::conn::Rights;
use crate::ends::Follower;
use crate::engine::{known_uid, Engine, Event, ListenerSpec, Members, Uid, NO_UID};
use crate::service::AudioService;
use std::collections::{BTreeMap, HashMap};
use std::os::fd::AsFd;
use std::os::unix::net::UnixListener;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use ultar_audio_stream::{MAX_RATE, MIN_RATE};
use ultar_bus::messages::audio::{InputLevel, MicState};
use ultar_bus::messages::launcher::AppStatus;
use ultar_bus::messages::voice::{
    AudioDone, Capture, MicChunk, Play, MAX_CHUNK_SAMPLES, SAMPLE_RATE,
};
use ultar_bus::{Call, Identity, IncomingRequest, Policy};
use ultar_hal_linux::kernel::wait_readable;
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Poster};

/// How long a microphone request of the bus counts without being renewed.
pub const LEASE: Duration = Duration::from_secs(60);
/// How often the launcher is asked for the user ids of apps (they change when apps are
/// installed or removed); until all are known, at every tick.
pub const APPS_EVERY: Duration = Duration::from_secs(60);
/// How often the launcher is asked for the apps of a profile (apps from other systems).
pub const PROFILE_EVERY: Duration = Duration::from_secs(5);
/// Clips waiting to be played at most.
const MAX_PENDING: usize = 8;
/// How often the engine thread looks while it has something to do, and while it has not: then a
/// command or a knock at one of its sockets ([`door_loop`]) wakes it, and the look is for the card.
const BUSY: Duration = Duration::from_millis(5);
const IDLE: Duration = Duration::from_secs(1);
/// The time the engine thread gets to let a program in before the sockets are watched again.
const LET_IN: Duration = Duration::from_millis(20);

/// What the service tells the engine thread.
pub enum Cmd {
    /// A program is at one of the sockets.
    Knock,
    /// The person's master switch for the microphone.
    MicOn(bool),
    /// Who has the microphone over the bus now.
    Capture(Vec<String>),
    /// `accessibility.mono_audio` changed.
    Mono(bool),
    /// The sound goes to another output.
    Output(Option<String>),
    /// Another microphone was chosen: open the card anew.
    Reopen,
    /// Volume and mute as a gain in per mille.
    Master(u16),
    /// Who watches the microphone's level now.
    Level(Vec<String>),
    /// The volume of an app (its holders) in per mille.
    AppVolume(Vec<crate::engine::Holder>, u16),
    /// The outputs and the microphone beside the ones in use.
    Routes(crate::engine::Routes),
    /// Play a clip.
    Clip {
        /// The number the answer carries.
        request: u64,
        /// Sample rate of the clip.
        rate: u32,
        /// The clip (mono).
        samples: Vec<i16>,
    },
}

/// The rights of an identity, from the bus policy: `audio.play`, `audio.ring`,
/// `audio.call` and `audio.capture`.
pub fn rights_of(policy: &Policy, identity: &str) -> Rights {
    let Ok(id) = Identity::new(identity) else {
        return Rights::default();
    };
    let may = |method: &str| policy.may_call(&id, ultar_bus::messages::audio::SERVICE, method);
    Rights {
        play: may("play"),
        ring: may("ring"),
        call: may("call"),
        capture: may("capture"),
    }
}

/// The sockets of a list of identities: `identity`, `identity:uid` or `app.<id>:launcher`,
/// below `dir`. The uid is the user the identity runs as (`rootfs/etc/ultar/ids.toml`);
/// `launcher` (apps only) asks the launcher for it at run time (apps get their user id when
/// they are installed); without anything the identity is the service's own user (tests,
/// development).
pub fn listeners(
    dir: &std::path::Path,
    list: &str,
    policy: &Policy,
) -> Result<Vec<ListenerSpec>, String> {
    let mut specs = Vec::new();
    for item in list.split(',').filter(|s| !s.is_empty()) {
        let mut profile = None;
        let (identity, uid, app) = match item.split_once(':') {
            Some((i, "launcher")) => {
                let id = i.strip_prefix("app.").filter(|a| !a.is_empty());
                let id = id.ok_or_else(|| format!("app of {item}"))?;
                (i, known_uid(NO_UID), Some(id.to_owned()))
            }
            // every installed app of a launcher profile (apps from other systems)
            Some((i, "profile")) => {
                if !i.starts_with("app.") {
                    return Err(format!("profile of {item}"));
                }
                profile = Some((i.to_owned(), Members::default()));
                (i, known_uid(NO_UID), None)
            }
            Some((i, u)) => (
                i,
                known_uid(u.parse::<u32>().map_err(|_| format!("user id of {item}"))?),
                None,
            ),
            None => (item, known_uid(own_uid()?), None),
        };
        Identity::new(identity).map_err(|_| format!("identity {identity}"))?;
        if specs.iter().any(|s: &ListenerSpec| s.identity == identity) {
            return Err(format!("identity {identity} twice"));
        }
        // a profile's socket lies in a directory of its own: the launcher binds that
        // directory into the cells of the profile, and nothing else of the sound server
        let path = match &profile {
            Some(_) => dir.join(identity).join("sound.sock"),
            None => dir.join(format!("{identity}.sock")),
        };
        // the microphone of a profile's apps, or of one system app that records only with the
        // person's word (the camera, `audio.prepare_mic`): possible only if the policy names it
        // (`<identity>.mic`), and then only while the person allows it
        let mic = (profile.is_some() || app.is_some())
            .then_some(())
            .filter(|()| rights_of(policy, &format!("{identity}.mic")).capture)
            .map(|()| Members::default());
        specs.push(ListenerSpec {
            path,
            profile,
            mic,
            identity: identity.to_owned(),
            rights: rights_of(policy, identity),
            uid,
            app,
            // everybody may connect; the peer credentials decide who it is
            mode: Some(0o666),
        });
    }
    Ok(specs)
}

/// The user id this process runs as, as the kernel reports it for a socket pair.
fn own_uid() -> Result<u32, String> {
    let (a, _b) = std::os::unix::net::UnixStream::pair().map_err(|e| e.to_string())?;
    ultar_service::peercred::peer_credentials(&a)
        .map(|c| c.uid)
        .map_err(|e| e.to_string())
}

/// The sound server inside the service.
pub struct Sound {
    tx: Sender<Cmd>,
    rx: Option<Receiver<Cmd>>,
    engine: Option<Engine>,
    pending: HashMap<u64, IncomingRequest>,
    next: u64,
    leases: BTreeMap<String, Instant>,
    card: bool,
    mic: MicState,
    /// Apps whose user id the launcher tells, and when it was asked last.
    apps: Vec<(String, Uid)>,
    /// Launcher profiles whose members the launcher tells.
    profiles: Vec<(String, Members)>,
    /// Who records only with the person's word.
    mics: AskedMics,
    apps_asked: Option<Instant>,
    /// `audio.streams`: which apps hold a stream, as last told, and the apps' volumes.
    streams: crate::streams::Told,
    /// Who watches the microphone's level (`audio.watch_level`), and until when.
    level: BTreeMap<String, Instant>,
    /// The person's master switch (`privacy.microphone`); on until the settings say otherwise.
    pub(crate) mic_on: bool,
}

/// Who records only with the person's word.
struct AskedMics {
    /// Profiles whose apps ask, and who has the word.
    profiles: Vec<(String, Members)>,
    /// System apps that ask: app id, user id, who may record.
    apps: Vec<(String, Uid, Members)>,
}

/// Puts the user ids the launcher listed into the slots of the apps that wait for one; an
/// app that is not installed (any more) gets none, so nobody is let in as it.
pub fn fill_slots(slots: &[(String, Uid)], apps: &[AppStatus]) {
    for (id, slot) in slots {
        let uid = apps.iter().find(|a| &a.app == id).map_or(NO_UID, |a| a.uid);
        slot.store(uid, Ordering::Relaxed);
    }
}

/// Puts the user ids of the installed apps of each profile into its members: an app that
/// was removed is no member any more.
pub fn fill_members(profiles: &[(String, Members)], apps: &[AppStatus]) {
    for (profile, members) in profiles {
        let uids: Vec<u32> = apps
            .iter()
            .filter(|a| &a.profile == profile)
            .map(|a| a.uid)
            .collect();
        *members
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = uids;
    }
}

/// Puts into each profile's recorders the user ids of its installed apps the person allowed
/// the microphone (`allowed`: their launcher ids, from the service that asked the person).
pub fn fill_mics(mics: &[(String, Members)], apps: &[AppStatus], allowed: &[String]) {
    for (profile, members) in mics {
        let of = |a: &&AppStatus| &a.profile == profile && allowed.contains(&a.app);
        let uids: Vec<u32> = apps.iter().filter(of).map(|a| a.uid).collect();
        *members
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = uids;
    }
}

impl Sound {
    /// A sound server around `engine` (not running yet).
    pub fn new(engine: Engine) -> Self {
        let (tx, rx) = channel();
        let apps = engine.app_slots();
        let profiles = engine.profile_slots();
        Self {
            apps,
            mics: AskedMics {
                profiles: engine.mic_slots(),
                apps: engine.app_mic_slots(),
            },
            profiles,
            apps_asked: None,
            streams: crate::streams::Told::default(),
            tx,
            rx: Some(rx),
            engine: Some(engine),
            pending: HashMap::new(),
            next: 1,
            leases: BTreeMap::new(),
            card: false,
            mic: MicState::default(),
            level: BTreeMap::new(),
            mic_on: true,
        }
    }

    /// Whether the launcher has to be asked for the user ids of apps now.
    pub fn apps_due(&self, now: Instant) -> bool {
        // apps of a profile come and go: asked often enough that a new app has sound soon
        if !self.profiles.is_empty() {
            return self
                .apps_asked
                .is_none_or(|at| now.duration_since(at) >= PROFILE_EVERY);
        }
        if self.apps.is_empty() {
            return false;
        }
        let unknown = self
            .apps
            .iter()
            .any(|(_, s)| s.load(Ordering::Relaxed) == NO_UID);
        match self.apps_asked {
            None => true,
            Some(at) => unknown || now.duration_since(at) >= APPS_EVERY,
        }
    }

    /// The launcher's list of apps arrived.
    /// `recorders`: the apps from other systems the person allowed the microphone.
    pub fn apps_listed(&mut self, now: Instant, apps: &[AppStatus], recorders: &[String]) {
        self.apps_asked = Some(now);
        self.streams.listed(apps);
        // an app's user id may be new: its volume goes to it as well
        self.send_volumes();
        fill_slots(&self.apps, apps);
        fill_members(&self.profiles, apps);
        fill_mics(&self.mics.profiles, apps, recorders);
    }

    /// Whether anybody's microphone depends on the person's word (then it is asked for).
    pub fn asks_recorders(&self) -> bool {
        !self.mics.profiles.is_empty()
    }

    /// Whether the system app `app` records only with the person's word (`audio.prepare_mic`).
    pub fn has_app_mic(&self, app: &str) -> bool {
        self.mics.apps.iter().any(|(id, _, _)| id == app)
    }

    /// Lets the system apps the person allowed record (`allows`), and nobody else: an app whose
    /// user id is not known yet records nothing.
    pub fn fill_app_mics(&self, allows: impl Fn(&str) -> bool) {
        for (app, uid, members) in &self.mics.apps {
            let uid = uid.load(Ordering::Relaxed);
            let who = if allows(app) && uid != NO_UID {
                vec![uid]
            } else {
                Vec::new()
            };
            *members
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = who;
        }
    }

    /// Starts the engine thread; on a card of `nodes` it looks where that plays as well.
    pub fn start(&mut self, bus: &Bus<'_, AudioService>, nodes: Option<Nodes>) {
        bus.retain(&self.mic);
        self.streams.tell(bus);
        let (Some(engine), Some(rx)) = (self.engine.take(), self.rx.take()) else {
            return;
        };
        for identity in engine.failed() {
            // its socket could not be made: this identity has no sound, everybody else has
            let record = Record::new(Level::Error, "audiod.socket_not_made");
            bus.log(record.id_or_invalid("identity", identity));
        }
        let poster = bus.poster();
        let follower = nodes.map(Follower::new);
        let (doors, tx) = (engine.doors(), self.tx.clone());
        let named = |name: &str| std::thread::Builder::new().name(name.into());
        let started = named("audiod-door")
            .spawn(move || door_loop(&doors, &tx))
            .and_then(|_| {
                let run = move || engine_loop(engine, &rx, &poster, follower);
                named("audiod-engine").spawn(run)
            });
        if started.is_err() {
            bus.log(Record::new(Level::Error, "audiod.engine_not_started"));
        }
    }

    fn send_users(&self) {
        let _ = self
            .tx
            .send(Cmd::Capture(self.leases.keys().cloned().collect()));
    }

    /// `audio.capture` of `caller`; `false` when there is no card.
    pub fn set_capture(&mut self, caller: &str, on: bool) -> bool {
        if on && !(self.card && self.mic_on) {
            return false;
        }
        if on {
            self.leases
                .insert(caller.to_owned(), Instant::now() + LEASE);
        } else {
            self.leases.remove(caller);
        }
        self.send_users();
        self.card || !on
    }

    /// Ends the leases that were not renewed.
    pub fn expire(&mut self, now: Instant) {
        let before = self.leases.len();
        self.leases.retain(|_, until| *until > now);
        if self.leases.len() != before {
            self.send_users();
        }
        self.expire_level(now);
    }

    /// The sound goes to the output `id` (`None`: the default card).
    pub fn set_output(&mut self, id: Option<String>) {
        let _ = self.tx.send(Cmd::Output(id));
    }

    /// The microphone choice changed: the card is opened anew.
    pub fn reopen(&mut self) {
        let _ = self.tx.send(Cmd::Reopen);
    }

    /// Volume and mute of the output as a gain in per mille (cards without a control).
    pub fn set_master(&mut self, per_mille: u16) {
        let _ = self.tx.send(Cmd::Master(per_mille));
    }

    /// The master switch `privacy.microphone`: off, nobody records (no lease, no level, no
    /// stream) until it is on again.
    pub fn set_mic_on(&mut self, on: bool) {
        if !on {
            self.leases.clear();
            self.level.clear();
        }
        self.mic_on = on;
        let _ = self.tx.send(Cmd::MicOn(on));
    }

    /// Both channels in every speaker (`accessibility.mono_audio`).
    pub fn set_mono(&mut self, on: bool) {
        let _ = self.tx.send(Cmd::Mono(on));
    }

    /// Plays a clip as a prompt; the request is answered when it was played out.
    pub fn play(&mut self, request: IncomingRequest, play: Play) {
        let rate_ok = (MIN_RATE..=MAX_RATE).contains(&play.rate);
        if !self.card
            || !rate_ok
            || play.samples.is_empty()
            || play.samples.len() > MAX_CHUNK_SAMPLES
            || self.pending.len() >= MAX_PENDING
        {
            let _ = request.reply(&AudioDone { ok: false });
            return;
        }
        let id = self.next;
        self.next += 1;
        self.pending.insert(id, request);
        let _ = self.tx.send(Cmd::Clip {
            request: id,
            rate: play.rate,
            samples: play.samples,
        });
    }

    /// The microphone state to publish now, if it changed.
    pub fn mic(&self) -> &MicState {
        &self.mic
    }

    /// Handles what the engine reports.
    pub fn event(&mut self, ev: Event, bus: &Bus<'_, AudioService>) {
        match ev {
            Event::Streams(holders) => {
                self.streams.held(holders);
                self.streams.tell(bus);
            }
            Event::Mic(users) => {
                self.mic = MicState {
                    in_use: !users.is_empty(),
                    users,
                };
                bus.retain(&self.mic);
                bus.log(
                    Record::new(Level::Info, "audiod.mic")
                        .word("in_use", if self.mic.in_use { "yes" } else { "no" }),
                );
            }
            Event::Level(percent) => bus.publish(&InputLevel { percent }),
            Event::Chunk(samples) => bus.publish(&MicChunk {
                rate: SAMPLE_RATE,
                samples,
            }),
            Event::ClipDone { request, ok } => {
                if let Some(r) = self.pending.remove(&request) {
                    let _ = r.reply(&AudioDone { ok });
                }
            }
            Event::Card(present) => {
                self.card = present;
                if !present {
                    self.leases.clear();
                    self.level.clear();
                }
                bus.log(Record::new(
                    Level::Info,
                    if present {
                        "audiod.card"
                    } else {
                        "audiod.card_gone"
                    },
                ));
            }
        }
    }
}

/// The method names the service answers for the sound server.
pub fn is_sound_call(method: &str) -> bool {
    method == Capture::METHOD || method == Play::METHOD
}

fn apply(eng: &mut Engine, cmd: Cmd) {
    match cmd {
        Cmd::Knock => eng.knock(), // the step after every command lets it in
        Cmd::Capture(users) => eng.set_bus_capture(users),
        Cmd::MicOn(on) => eng.set_mic_on(on),
        Cmd::Mono(on) => eng.set_mono(on),
        Cmd::Output(id) => eng.set_output(id),
        Cmd::Reopen => eng.reopen(),
        Cmd::Master(gain) => eng.set_master(gain),
        Cmd::Level(users) => eng.set_level_watch(users),
        Cmd::AppVolume(holders, gain) => eng.set_app_volume(&holders, gain),
        Cmd::Routes(routes) => eng.set_routes(routes),
        Cmd::Clip {
            request,
            rate,
            samples,
        } => eng.play_clip(request, rate, &samples),
    }
}

/// Tells the engine thread when a program is at one of its sockets, until it is gone.
fn door_loop(doors: &[UnixListener], tx: &Sender<Cmd>) {
    let fds: Vec<_> = doors.iter().map(AsFd::as_fd).collect();
    while !fds.is_empty() {
        if wait_readable(&fds, -1).contains(&true) && tx.send(Cmd::Knock).is_err() {
            return;
        }
        std::thread::sleep(LET_IN);
    }
}

fn engine_loop(
    mut eng: Engine,
    rx: &Receiver<Cmd>,
    poster: &Poster<AudioService>,
    mut follower: Option<Follower>,
) {
    loop {
        let wait = if eng.idle() { IDLE } else { BUSY };
        match rx.recv_timeout(wait) {
            Ok(cmd) => apply(&mut eng, cmd),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(cmd) = rx.try_recv() {
            apply(&mut eng, cmd);
        }
        eng.step(Instant::now());
        // headphones plugged in while something plays: their volume must not wait for the next look
        let follower = follower.as_mut().filter(|_| !eng.idle());
        if follower.is_some_and(|f| f.moved(Instant::now())) {
            poster.post(Box::new(|s: &mut AudioService, bus| s.look(bus)));
        }
        for ev in eng.drain_events() {
            let posted = poster.post(Box::new(move |s: &mut AudioService, bus| {
                s.sound_event(ev, bus)
            }));
            if !posted {
                return;
            }
        }
    }
}

#[cfg(test)]
#[path = "sound_tests.rs"]
mod tests;

#[path = "sound_apps.rs"]
mod apps;
