//! The call service on the bus: registers `call`, answers every request of the contract
//! (`ultar_bus::messages::call`) through the [`Session`] and publishes `call.state`
//! (retained) whenever it changed. Lines are polled every `tick` while waiting for requests.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use crate::buzz::Buzzer;
use crate::emergency;
use crate::mesh_relay::MeshRelay;
use crate::ring::{self, OpenSink, Ringer};
use crate::session::Session;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use ultar_bus::messages::call::{
    self as contract, Answer, Block, Blocked, BlockedReply, CallError, CallState, ClearLog,
    Decline, Dial, DialReply, Direction, Done, Dtmf, Emergency, Forget, Hangup, Hold, Log,
    LogReply, Mute, NextCamera, Phase, PhonePrefs, Prefs, PrefsReply, RingTest, RingTone, SendText,
    SetOutput, SetPrefs, SetVideo, Share, Snapshot, Way,
};
use ultar_bus::messages::power::Vibrate;
use ultar_bus::messages::settings::{Changed, Get, SettingValue};
use ultar_bus::messages::sysdialog::{
    AskPermission, Decision, Permission, CALL_TIMEOUT_MS, MAX_APP_NAME,
};
use ultar_bus::{
    BusError, Client, ErrorCode, IncomingRequest, ServiceEndpoint, Text, TextArg, TypedSubscription,
};

/// Poll interval of the lines while no request comes.
pub const DEFAULT_TICK: Duration = Duration::from_millis(50);
/// The setting "Do not disturb" (a ringing call then rings only as `call.prefs` says).
pub const DND_KEY: &str = "notifications.do_not_disturb";
/// How long a pulse of the vibration motor waits for the power service.
const MOTOR_WAIT: Duration = Duration::from_millis(150);

/// How calls ring here: the preferences, where they are kept, the ringer, "Do not disturb".
struct Ring {
    prefs: PhonePrefs,
    path: Option<PathBuf>,
    ringer: Ringer,
    /// The vibration of a ringing call (`power.vibrate`).
    buzzer: Buzzer,
    dnd: bool,
    /// The ringing call the ringer decided about (a new ringing call is decided again).
    call: Option<u32>,
}

/// The running service.
pub struct Service {
    session: Session,
    bus: Client,
    endpoint: ServiceEndpoint,
    tick: Duration,
    published: Option<CallState>,
    /// `emergency.number`, validated (the default until the settings service answers).
    emergency_number: String,
    /// The settings service answered at least once.
    settings_known: bool,
    /// `settings.changed`.
    settings_changes: Option<TypedSubscription<Changed>>,
    /// Throttle of the settings read until it answers (ticks).
    settings_try: u32,
    /// Calls between the person's devices (`--mesh-calls`).
    relay: Option<MeshRelay>,
    /// The system dialog's answers about sharing the screen (call id, yes).
    shares: (Sender<ShareAnswer>, Receiver<ShareAnswer>),
    /// The call the person is being asked about sharing the screen in.
    asking_share: Option<u32>,
    ring: Ring,
    /// Whose list of calls this is ([`Service::keep_below`]).
    whose: Option<person::Whose>,
}

#[path = "service_person.rs"]
mod person;

/// The system dialog's answer about sharing the screen: the call, and whether it is yes.
type ShareAnswer = (u32, bool);

/// The question whether the screen may be shared in the call `info` (OFFEN-PLAN 7.11): asked by
/// this service in the system dialog, for the phone app, naming who would see the screen.
pub fn share_question(info: &contract::CallInfo) -> AskPermission {
    let who = info.name.clone().unwrap_or_else(|| info.number.clone());
    AskPermission {
        app_id: "phone".to_owned(),
        app_name: "app.phone".to_owned(),
        permission: Permission::ScreenShare,
        reason: Some(
            Text::key("dialog.permission.call_share").with(TextArg::name(
                &who.chars().take(MAX_APP_NAME).collect::<String>(),
            )),
        ),
    }
}

fn code(e: CallError) -> ErrorCode {
    ErrorCode::Service(e.code())
}

/// Dials the emergency number on the mobile network: slot 1, else slot 2.
fn emergency_dial(s: &mut Session, number: &str) -> Result<u32, CallError> {
    let dial = |slot: u8| Dial {
        way: Way::Cellular(slot),
        number: number.to_owned(),
        video: false,
    };
    s.dial(&dial(1)).or_else(|_| s.dial(&dial(2)))
}

/// The vibration motor through the power service (`power.vibrate`): whether the device has
/// one, `None` when the power service did not answer.
fn motor(bus: &Client) -> impl FnMut(u32) -> Option<bool> + '_ {
    move |ms| {
        bus.call(&Vibrate { ms }, MOTOR_WAIT)
            .ok()
            .map(|r| r.present)
    }
}

/// Two states differ in something other than the clock.
fn differs(a: &CallState, b: &CallState) -> bool {
    let mut a = a.clone();
    a.clock_ms = b.clock_ms;
    a != *b
}

impl Service {
    /// Registers the service `call` on `bus`.
    pub fn new(bus: Client, session: Session, tick: Duration) -> Result<Service, BusError> {
        let endpoint = bus.register(contract::SERVICE)?;
        let settings_changes = bus.subscribe::<Changed>().ok();
        Ok(Service {
            session,
            bus,
            endpoint,
            tick,
            published: None,
            emergency_number: emergency::DEFAULT.to_owned(),
            settings_known: false,
            settings_changes,
            settings_try: 0,
            relay: None,
            shares: channel(),
            asking_share: None,
            ring: Ring {
                prefs: PhonePrefs::default(),
                path: None,
                ringer: Ringer::new(None),
                buzzer: Buzzer::default(),
                dnd: false,
                call: None,
            },
            whose: None,
        })
    }

    /// Rings through `open` (the sound server's stream; `None`: no sound) and keeps how calls
    /// ring in `prefs` (`None`: only until the service ends).
    pub fn with_ringer(mut self, open: Option<OpenSink>, prefs: Option<PathBuf>) -> Self {
        self.ring.prefs = prefs.as_deref().map(ring::load).unwrap_or_default();
        self.ring.path = prefs;
        self.ring.ringer = Ringer::new(open);
        self
    }

    /// How calls ring now.
    pub fn prefs(&self) -> PhonePrefs {
        self.ring.prefs
    }

    /// True while a ringtone plays (or would, without a sound server).
    pub fn ringing(&self) -> bool {
        self.ring.ringer.playing()
    }

    /// True while a ringing call vibrates (pulses go to the power service).
    pub fn buzzing(&self) -> bool {
        self.ring.buzzer.buzzing()
    }

    /// Lets the call be offered to, answered on and carried over the person's other devices.
    pub fn with_mesh_relay(mut self, relay: MeshRelay) -> Self {
        self.relay = Some(relay);
        self
    }

    /// The session (tests read the state through it).
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Publishes the state when it changed since the last publication.
    pub fn publish_if_changed(&mut self) -> Result<bool, BusError> {
        let state = self.session.state();
        if self
            .published
            .as_ref()
            .is_some_and(|old| !differs(old, &state))
        {
            return Ok(false);
        }
        self.bus.publish(&state)?;
        self.published = Some(state);
        Ok(true)
    }

    /// One step: wait up to one tick for a request, answer it, poll the lines, publish. Without a call
    /// the lines are polled every five ticks: it may ring a quarter of a second later then.
    pub fn step(&mut self) -> Result<(), BusError> {
        self.follow_settings();
        self.follow_person();
        // While a call is carried over the mesh the voice keeps its 20 ms beat.
        let wait = match &self.relay {
            Some(r) if r.busy() => self.tick.min(Duration::from_millis(10)),
            _ if self.ring.call.is_none() && self.session.state().calls.is_empty() => self.tick * 5,
            _ => self.tick,
        };
        match self.endpoint.recv_timeout(wait) {
            Ok(request) => self.handle(request),
            Err(BusError::Timeout) => {}
            Err(e) => return Err(e),
        }
        self.take_share_answers();
        self.session.pump();
        let now = Instant::now();
        self.ring_step(now);
        if let Some(relay) = self.relay.as_mut() {
            relay.step(&mut self.session, now, self.ring.prefs.other_devices);
        }
        self.publish_if_changed()?;
        Ok(())
    }

    /// Starts the ringtone for a new ringing call (when it may ring), stops it when no call
    /// rings any more, and makes the tone.
    fn ring_step(&mut self, now: Instant) {
        let calls = self.session.state().calls;
        let ringing = calls
            .iter()
            .find(|c| c.direction == Direction::Incoming && c.phase == Phase::Ringing);
        match ringing {
            Some(call) if self.ring.call != Some(call.id) => {
                self.ring.call = Some(call.id);
                let now_s = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64);
                let again = ring::repeated(&self.session.log(false), &call.number, now_s);
                if ring::rings(&self.ring.prefs, self.ring.dnd, again) {
                    self.ring.ringer.start(self.ring.prefs.tone, now, None);
                } else {
                    self.ring.ringer.stop();
                }
                if ring::vibrates(&self.ring.prefs, self.ring.dnd, again) {
                    self.ring.buzzer.start(now);
                } else {
                    self.ring.buzzer.stop(&mut motor(&self.bus));
                }
            }
            Some(_) => {}
            None => {
                self.ring.call = None;
                // a test plays on while no call is there
                if !self.ring.ringer.testing() || !calls.is_empty() {
                    self.ring.ringer.stop();
                }
                self.ring.buzzer.stop(&mut motor(&self.bus));
            }
        }
        self.ring.ringer.pump(now);
        self.ring.buzzer.pump(now, &mut motor(&self.bus));
    }

    /// `call.set_prefs`: kept at once; a ringing call keeps its tone.
    fn set_prefs(&mut self, prefs: PhonePrefs) -> Result<(), CallError> {
        if let Some(path) = &self.ring.path {
            ring::save(path, &prefs).map_err(|_| CallError::Backend)?;
        }
        if prefs.vibrate && !self.ring.prefs.vibrate {
            self.ring.buzzer.feedback(&mut motor(&self.bus));
        }
        self.ring.prefs = prefs;
        Ok(())
    }

    /// `call.ring_test`: plays `tone` for a few seconds while no call is there.
    fn ring_test(&mut self, tone: RingTone) {
        if self.session.state().calls.is_empty() {
            self.ring
                .ringer
                .start(tone, Instant::now(), Some(ring::TEST_LENGTH));
        }
    }

    /// `emergency.number`: read once at start (again until the settings service answers),
    /// then follow every change. Until then the default 112 is in effect. (The mono setting
    /// `accessibility.mono_audio` belongs to the sound server, ultar-audiod.)
    fn follow_settings(&mut self) {
        if self.settings_changes.is_none() {
            self.settings_changes = self.bus.subscribe::<Changed>().ok();
        }
        while let Some(Ok(Some(c))) = self.settings_changes.as_ref().map(|s| s.try_recv()) {
            if c.key == emergency::KEY {
                self.emergency_number = emergency::of(&c.value);
                self.settings_known = true;
            } else if c.key == DND_KEY {
                self.ring.dnd = c.value == SettingValue::Flag(true);
            }
        }
        self.settings_try = self.settings_try.wrapping_add(1);
        // About every two seconds (40 ticks of 50 ms), not every tick.
        if self.settings_try % 40 == 1 {
            self.read_settings();
        }
    }

    /// Asks the settings service for what it has not answered yet.
    fn read_settings(&mut self) {
        let read = |key: &str| {
            let get = Get {
                key: key.to_owned(),
            };
            self.bus.call(&get, Duration::from_millis(200)).ok()
        };
        if !self.settings_known {
            if let Some(reply) = read(emergency::KEY) {
                self.settings_known = true;
                if let Some(value) = reply.value {
                    self.emergency_number = emergency::of(&value);
                }
                // "Do not disturb" as it is at the start; then settings.changed follows it
                if let Some(value) = read(DND_KEY).and_then(|r| r.value) {
                    self.ring.dnd = value == SettingValue::Flag(true);
                }
            }
        }
    }

    /// Runs until the bus connection ends.
    pub fn run(mut self) -> Result<(), BusError> {
        self.publish_if_changed()?;
        loop {
            self.step()?;
        }
    }

    /// Asks the person on a thread of its own whether the screen may be shared in call `id`;
    /// one question at a time.
    fn ask_share(&mut self, id: u32) -> Result<(), CallError> {
        let state = self.session.state();
        let info = state
            .calls
            .iter()
            .find(|c| c.id == id)
            .ok_or(CallError::UnknownCall)?;
        if info.media.sharing || self.asking_share.is_some() {
            return Ok(());
        }
        let (ask, bus, tx) = (
            share_question(info),
            self.bus.clone(),
            self.shares.0.clone(),
        );
        let started = std::thread::Builder::new()
            .name("call-share-ask".into())
            .spawn(move || {
                let wait = Duration::from_millis(CALL_TIMEOUT_MS);
                let decision = bus.call(&ask, wait).ok().map(|r| r.decision);
                let yes = matches!(decision, Some(Decision::AllowOnce | Decision::AllowAlways));
                let _ = tx.send((id, yes));
            });
        if started.is_err() {
            return Err(CallError::Backend);
        }
        self.asking_share = Some(id);
        Ok(())
    }

    /// Takes the system dialog's answer: with a yes sharing starts, if the call is still there.
    pub fn take_share_answers(&mut self) {
        while let Ok((id, yes)) = self.shares.1.try_recv() {
            self.asking_share = None;
            if yes {
                let _ = self.session.share(id, true);
            }
        }
    }

    /// `call.share`: sharing starts only after the person said yes in the system dialog
    /// (OFFEN-PLAN 7.11): the request is answered at once, the question goes on beside the
    /// call, and `call.state` shows when sharing runs. Stopping needs no question.
    fn share(&mut self, request: IncomingRequest) -> Result<(), BusError> {
        let done = |r: Result<(), CallError>| r.map(|()| Done).map_err(code);
        match request.decode::<Share>() {
            Ok(v) if v.on => {
                let asked = self.ask_share(v.id);
                request.respond::<Share>(|_| done(asked))
            }
            _ => {
                let s = &mut self.session;
                request.respond::<Share>(|v| done(s.share(v.id, v.on)))
            }
        }
    }

    /// `call.blocked`, `call.prefs`, `call.set_prefs`, `call.ring_test`.
    fn ring_request(&mut self, request: IncomingRequest) -> Result<(), BusError> {
        let done = |r: Result<(), CallError>| r.map(|()| Done).map_err(code);
        match request.method() {
            "blocked" => {
                let numbers = self.session.blocked();
                request.respond::<Blocked>(|_| Ok(BlockedReply { numbers }))
            }
            "prefs" => {
                let prefs = self.ring.prefs;
                let can_vibrate = self.ring.buzzer.present(&mut motor(&self.bus));
                request.respond::<Prefs>(|_| Ok(PrefsReply { prefs, can_vibrate }))
            }
            "set_prefs" => match request.decode::<SetPrefs>() {
                Ok(p) => {
                    let r = self.set_prefs(p.prefs);
                    request.respond::<SetPrefs>(|_| done(r))
                }
                // answered as a bad payload by the bus
                Err(_) => request.respond::<SetPrefs>(|_| Ok(Done)),
            },
            _ => match request.decode::<RingTest>() {
                Ok(t) => {
                    self.ring_test(t.tone);
                    request.respond::<RingTest>(|_| Ok(Done))
                }
                Err(_) => request.respond::<RingTest>(|_| Ok(Done)),
            },
        }
    }

    fn handle(&mut self, request: IncomingRequest) {
        let s = &mut self.session;
        let done = |r: Result<(), CallError>| r.map(|()| Done).map_err(code);
        let outcome = match request.method() {
            "dial" => {
                request.respond::<Dial>(|d| s.dial(&d).map(|id| DialReply { id }).map_err(code))
            }
            // The lock screen's emergency call: the number is this service's own
            // (read from the settings, validated); the request carries none.
            "emergency" => {
                let number = self.emergency_number.clone();
                request.respond::<Emergency>(|_| {
                    emergency_dial(s, &number)
                        .map(|id| DialReply { id })
                        .map_err(code)
                })
            }
            "answer" => request.respond::<Answer>(|a| done(s.answer(a.id, a.others))),
            "decline" => request.respond::<Decline>(|d| done(s.decline(d.id))),
            "hangup" => request.respond::<Hangup>(|h| done(s.hangup(h.id))),
            "hold" => request.respond::<Hold>(|h| done(s.hold(h.id, h.on))),
            "mute" => request.respond::<Mute>(|m| done(s.mute(m.on))),
            "output" => request.respond::<SetOutput>(|o| done(s.set_output(o.output))),
            "dtmf" => request.respond::<Dtmf>(|d| done(s.dtmf(d.id, d.key))),
            "video" => request.respond::<SetVideo>(|v| done(s.set_video(v.id, v.on))),
            "camera" => request.respond::<NextCamera>(|c| done(s.next_camera(c.id))),
            "share" => self.share(request),
            "text" => request.respond::<SendText>(|t| done(s.send_text(&t))),
            "log" => request.respond::<Log>(|l| {
                Ok(LogReply {
                    entries: s.log(l.missed_only),
                })
            }),
            "forget" => request.respond::<Forget>(|f| done(s.forget(f.id))),
            "clear" => request.respond::<ClearLog>(|_| {
                s.clear_log();
                Ok(Done)
            }),
            "block" => request.respond::<Block>(|b| done(s.block(&b.number, b.on))),
            "blocked" | "prefs" | "set_prefs" | "ring_test" => self.ring_request(request),
            "snapshot" => request.respond::<Snapshot>(|_| Ok(s.state())),
            "mesh_mute" => match self.relay.as_mut() {
                Some(relay) => relay
                    .request(request)
                    .map_or(Ok(()), |r| r.fail(ErrorCode::UnknownMethod)),
                None => request.fail(ErrorCode::UnknownMethod),
            },
            _ => request.fail(ErrorCode::UnknownMethod),
        };
        // A failed answer concerns one request only (caller gone, hostile payload answered
        // with `BadPayload` by the bus); the service goes on.
        let _ = outcome;
    }
}
