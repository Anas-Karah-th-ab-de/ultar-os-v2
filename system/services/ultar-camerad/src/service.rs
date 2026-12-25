//! The bus side of the camera service: `camera.prepare`, and who is allowed.

use crate::engine::{self, Engine, Event, Shared};
use crate::grants::Grants;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::camera::{
    Apps, AppsReply, Forget, Forgotten, Prepare, PrepareReply, SERVICE,
};
use ultar_bus::messages::foreign::{Cameras, Changed};
use ultar_bus::messages::launcher::{AppStatus, List};
use ultar_bus::messages::sensor::CameraUse;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed as SettingChanged, Get, SettingValue};
use ultar_bus::messages::sysdialog::{AskPermission, Decision, Permission, CALL_TIMEOUT_MS};
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::person::forget_removed;
use ultar_svckit::{Bus, Service};

/// The launcher profile of apps from other systems.
pub const PROFILE: &str = "app.foreign";
/// How often the service looks whether somebody waits for the list.
pub const TICK: Duration = Duration::from_millis(250);
/// How old the list may get while somebody watches before it is asked for again.
pub const REFRESH: Duration = Duration::from_secs(2);
/// Without an answer for this long nobody is allowed any more.
pub const STALE: Duration = Duration::from_secs(10);
/// Longest wait for the launcher and for the service for apps from other systems.
const CALL_WAIT: Duration = Duration::from_secs(2);

/// The launcher profile of the system's own apps (the camera app): installed with the
/// system, signed by it; the launcher gives the socket's directory only to those that
/// declare the camera.
pub const NATIVE: &str = "app.system";

/// The user ids of the apps that may have pictures, each with its launcher id: the system's
/// own apps the person allowed the camera here (`grants`, asked in the system dialog), and
/// the installed apps from other systems the person allowed the camera (`cameras`: their
/// launcher ids, from the service that asked the person). An app of another profile is never
/// in it, whatever `cameras` names.
pub fn allowed(apps: &[AppStatus], cameras: &[String], grants: &Grants) -> Vec<(u32, String)> {
    let of = |a: &&AppStatus| {
        (a.profile == PROFILE && cameras.contains(&a.app))
            || (a.profile == NATIVE && grants.allows(&a.app))
    };
    apps.iter()
        .filter(of)
        .map(|a| (a.uid, a.app.clone()))
        .collect()
}

/// The services of `--allow-service`: `UID:NAME` entries, comma separated (`None`: not
/// that form – the service refuses to start rather than guess).
pub fn services(text: &str) -> Option<Vec<(u32, String)>> {
    text.split(',')
        .map(|entry| {
            let (uid, name) = entry.trim().split_once(':')?;
            let valid = !name.is_empty()
                && name.len() <= 64
                && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
            valid.then_some((uid.parse().ok()?, name.to_owned()))
        })
        .collect()
}

/// The global switch of the settings (`privacy.camera`, Privacy page): off, no app gets
/// pictures – also one the person allowed – until it is on again (OFFEN-PLAN 11.12).
pub const SWITCH: &str = "privacy.camera";

/// Whether a `settings.changed` event (or a read value) turns the camera on or off for every
/// app: `Some(on)` for [`SWITCH`] with a flag, `None` for anything else.
pub fn switch_of(key: &str, value: &SettingValue) -> Option<bool> {
    match (key, value) {
        (SWITCH, SettingValue::Flag(on)) => Some(*on),
        _ => None,
    }
}

/// Asks who is allowed (`None`: the launcher did not answer – then nobody is). The service for
/// apps from other systems is asked only while such an app is installed; no answer of it means
/// none of those apps, and says nothing about the system's own (before 24.12.2026 the camera app
/// had no picture either as long as that service was not there). With the global switch off
/// nobody is allowed, without asking.
fn ask(client: &Client, grants: &Grants, on: bool) -> Option<Vec<(u32, String)>> {
    if !on {
        return Some(Vec::new());
    }
    let apps = client.call(&List {}, CALL_WAIT).ok()?.apps;
    let foreign = apps.iter().any(|a| a.profile == PROFILE);
    let cameras = foreign
        .then(|| client.call(&Cameras {}, CALL_WAIT).ok())
        .flatten()
        .map_or_else(Vec::new, |r| r.apps);
    Some(allowed(&apps, &cameras, grants))
}

/// The launcher id of a system app's bus identity (`app.camera` → `camera`); `None` for a
/// service or anything else.
pub fn app_of_caller(caller: &str) -> Option<&str> {
    caller
        .strip_prefix("app.")
        .filter(|id| crate::grants::id_ok(id))
}

/// The camera service.
pub struct CameraService {
    shared: Arc<Shared>,
    engine: Option<Engine>,
    present: Box<dyn Fn() -> bool + Send>,
    /// A question for the list is on its way.
    asking: bool,
    /// When the list last arrived.
    listed: Option<Instant>,
    /// The apps that get pictures now, with their number of streams (`sensor.camera`).
    watching: std::collections::BTreeMap<String, usize>,
    /// What the person answered for the system's own apps.
    grants: Grants,
    /// The apps the person is being asked about right now.
    questions: Vec<String>,
    /// The global switch `privacy.camera` (on until the settings say otherwise).
    on: bool,
}

impl CameraService {
    /// The service around `engine` (not running yet), which shares `shared` with it;
    /// `present` says whether the device has a camera right now.
    pub fn new(engine: Engine, shared: Arc<Shared>, present: Box<dyn Fn() -> bool + Send>) -> Self {
        Self {
            shared,
            engine: Some(engine),
            present,
            asking: false,
            listed: None,
            watching: std::collections::BTreeMap::new(),
            grants: Grants::default(),
            questions: Vec::new(),
            on: true,
        }
    }

    /// With the person's answers for the system's own apps (`ultar-camerad --grants`).
    pub fn with_grants(mut self, grants: Grants) -> Self {
        self.grants = grants;
        self
    }

    /// The global switch changed: off takes the camera from every app at once (the list
    /// handed to the stream becomes empty), on asks for the list again.
    fn set_switch(&mut self, on: bool, bus: &Bus<'_, Self>) {
        if self.on == on {
            return;
        }
        self.on = on;
        bus.log(Record::new(Level::Info, "camerad.switch").flag("on", on));
        self.shared.ask();
        self.refresh(bus);
    }

    /// Whether the global switch lets apps have pictures.
    pub fn switched_on(&self) -> bool {
        self.on
    }

    /// Whether the system app `id` may have pictures now (the person said yes).
    pub fn granted(&self, id: &str) -> bool {
        self.grants.allows(id)
    }

    /// Keeps who watches and reports it when that changed (`sensor.camera`, the green
    /// recording mark of the shell): the service that hands out the camera is the one that
    /// knows.
    fn on_event(&mut self, event: &Event, bus: &Bus<'_, Self>) {
        Self::log_event(event, bus);
        if self.watch(event) {
            bus.retain(&CameraUse::of(self.watching.keys()));
        }
    }

    /// Follows one event; `true` when the set of watching apps changed.
    pub fn watch(&mut self, event: &Event) -> bool {
        match event {
            Event::Started { app, .. } => {
                let streams = self.watching.entry(app.clone()).or_default();
                *streams += 1;
                *streams == 1
            }
            Event::Ended { app, .. } => match self.watching.get_mut(app) {
                Some(streams) if *streams > 1 => {
                    *streams -= 1;
                    false
                }
                Some(_) => {
                    // "this time only" ends with the app's last stream
                    self.grants.ended(app);
                    self.watching.remove(app).is_some()
                }
                None => false,
            },
            Event::Refused { .. } => false,
        }
    }

    /// The apps that get pictures now.
    pub fn watching(&self) -> CameraUse {
        CameraUse::of(self.watching.keys())
    }

    fn log_event(event: &Event, bus: &Bus<'_, Self>) {
        let record = match event {
            Event::Started { app, mode, camera } => {
                Record::new(Level::Info, "camerad.stream_started")
                    .id_or_invalid("app", app)
                    .flag("full", *mode == crate::proto::Mode::Full)
                    .count("camera", u64::from(*camera) + 1)
            }
            Event::Ended { app, why } => Record::new(Level::Info, "camerad.stream_ended")
                .id_or_invalid("app", app)
                .word("why", why.word()),
            Event::Refused { uid, why } => Record::new(Level::Warn, "camerad.refused")
                .count("uid", u64::from(*uid))
                .word("why", why.word()),
        };
        bus.log(record);
    }

    /// Asks for the list on a helper thread (the loop stays free to answer calls: the
    /// service that is asked may be waiting for this one).
    fn refresh(&mut self, bus: &Bus<'_, Self>) {
        if self.asking {
            return;
        }
        let upto = self.shared.asked();
        let (grants, on) = (self.grants.clone(), self.on);
        self.asking = bus.later(move |client| {
            let list = ask(client, &grants, on);
            Box::new(move |s: &mut CameraService, bus: &Bus<'_, CameraService>| {
                s.refreshed(upto, list, bus);
            })
        });
    }

    fn refreshed(&mut self, upto: u64, list: Option<Vec<(u32, String)>>, bus: &Bus<'_, Self>) {
        self.asking = false;
        match list {
            Some(list) => {
                self.shared.answer(list, upto);
                self.listed = Some(Instant::now());
            }
            None => {
                // nobody new; who watches goes on until the list is too old (`STALE`)
                self.shared.no_answer(upto);
                bus.log(Record::new(Level::Warn, "camerad.list_not_answered"));
            }
        }
    }
}

impl Service for CameraService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(TICK)
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![
            Changed::TOPIC,
            SettingChanged::TOPIC,
            SessionState::TOPIC,
            RemovedAccounts::TOPIC,
        ]
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        // nobody watches yet: a mark left from an earlier run goes
        bus.retain(&self.watching());
        // the global switch as stored (on a helper: the settings service may be starting);
        // without an answer it stays on, the person's per-app answers still decide
        bus.later(|client: &Client| {
            let get = Get { key: SWITCH.into() };
            let on = client
                .call(&get, CALL_WAIT)
                .ok()
                .and_then(|r| r.value)
                .and_then(|v| switch_of(SWITCH, &v));
            Box::new(move |s: &mut CameraService, bus: &Bus<'_, CameraService>| {
                if let Some(on) = on {
                    s.set_switch(on, bus);
                }
            })
        });
        let Some(engine) = self.engine.take() else {
            return;
        };
        let poster = bus.poster();
        let post = move |event: Event| {
            poster.post(Box::new(move |s: &mut CameraService, bus| {
                s.on_event(&event, bus);
            }))
        };
        let started = std::thread::Builder::new()
            .name("camerad-stream".into())
            .spawn(move || engine::run(engine, post));
        if started.is_err() {
            bus.log(Record::new(Level::Error, "camerad.stream_not_started"));
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == Apps::METHOD {
            let apps = self.grants.always();
            let _ = request.respond::<Apps>(|_| Ok(AppsReply { apps }));
            return;
        }
        if request.method() == Forget::METHOD {
            self.forget(request, bus);
            return;
        }
        if request.method() != Prepare::METHOD {
            let _ = request.fail(ErrorCode::UnknownMethod);
            return;
        }
        if request.decode::<Prepare>().is_err() {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        }
        // a system app the person has not allowed yet: the person is asked first, and the
        // answer to the app waits for the decision (OFFEN-PLAN 7.10)
        let app = app_of_caller(request.caller()).map(str::to_owned);
        if let Some(app) = app.filter(|a| !self.grants.allows(a)) {
            if !self.questions.contains(&app) {
                return self.ask_person(request, app, bus);
            }
        }
        // an allowed app is coming: the list is asked for before it connects
        self.shared.ask();
        self.refresh(bus);
        // with the global switch off the camera is not there for any app
        let _ = request.reply(&PrepareReply {
            present: self.on && (self.present)(),
        });
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if event.topic == SettingChanged::TOPIC {
            if let Ok(changed) = event.decode::<SettingChanged>() {
                if let Some(on) = switch_of(&changed.key, &changed.value) {
                    self.set_switch(on, bus);
                }
            }
            return;
        }
        if forget_removed(self.grants.folder(), &event) {
            return;
        }
        if event.topic == SessionState::TOPIC {
            // somebody else is in front: their own answers count, an open question counts for
            // nobody (`decided` is told whom it asked)
            if event
                .decode::<SessionState>()
                .is_ok_and(|s| self.grants.follow(s))
            {
                self.questions.clear();
                self.shared.ask();
                self.refresh(bus);
            }
            return;
        }
        // the person changed something: taking the camera back must not wait
        if event.topic == Changed::TOPIC && self.shared.conns() > 0 {
            self.shared.ask();
            self.refresh(bus);
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        let now = Instant::now();
        let age = self.listed.map(|at| now.duration_since(at));
        if age.is_none_or(|a| a >= STALE) {
            self.shared.forget();
        }
        let watched = self.shared.conns() > 0 && age.is_none_or(|a| a >= REFRESH);
        if self.shared.waiting() || watched {
            self.refresh(bus);
        }
    }

    fn in_use(&self) -> bool {
        self.asking
            || !self.questions.is_empty()
            || self.shared.waiting()
            || self.shared.conns() > 0
    }
}

impl CameraService {
    /// `camera.forget`: the person takes the camera back in Settings (OFFEN-PLAN 7.10a);
    /// pictures the app gets now end with the new list.
    fn forget(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(asked) = request.decode::<Forget>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let ok = self.grants.forget(&asked.app);
        self.shared.ask();
        self.refresh(bus);
        bus.log(
            Record::new(Level::Info, "camerad.forgotten")
                .id_or_invalid("app", &asked.app)
                .flag("ok", ok),
        );
        let _ = request.reply(&Forgotten { ok });
    }

    /// Asks the person in the system dialog whether the system app `app` may use the camera
    /// (on a worker: the loop stays free), then answers its `camera.prepare`.
    fn ask_person(&mut self, request: IncomingRequest, app: String, bus: &Bus<'_, Self>) {
        let ask = AskPermission {
            app_id: app.clone(),
            // the dialog names the app from its own catalogue (`app.<id>`), never a text the
            // app chose
            app_name: format!("app.{app}"),
            permission: Permission::Camera,
            reason: None,
        };
        self.questions.push(app.clone());
        let present = (self.present)();
        let asked = self.grants.person().clone();
        let started = bus.later(move |client: &Client| {
            let decision = client
                .call(&ask, Duration::from_millis(CALL_TIMEOUT_MS))
                .ok()
                .map(|r| r.decision);
            Box::new(move |s: &mut CameraService, bus: &Bus<'_, CameraService>| {
                // (an answer that comes when somebody else is in front is not theirs)
                if *s.grants.person() == asked {
                    s.decided(&app, decision, bus);
                }
                let _ = request.reply(&PrepareReply { present });
            })
        });
        if !started {
            self.questions.pop();
            bus.log(Record::new(Level::Warn, "camerad.ask_refused_busy"));
        }
    }

    /// Takes the person's decision about `app`; with a yes the list is asked for afresh.
    pub fn decided(&mut self, app: &str, decision: Option<Decision>, bus: &Bus<'_, Self>) {
        self.questions.retain(|a| a != app);
        let yes = self.grants.decide(app, decision);
        bus.log(
            Record::new(Level::Info, "camerad.asked")
                .id_or_invalid("app", app)
                .flag("allowed", yes),
        );
        if yes {
            self.shared.ask();
            self.refresh(bus);
        }
    }
}

impl Drop for CameraService {
    fn drop(&mut self) {
        self.shared.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, uid: u32, profile: &str) -> AppStatus {
        AppStatus {
            app: id.into(),
            uid,
            profile: profile.into(),
            version: "1".into(),
            instances: Vec::new(),
            size_bytes: None,
        }
    }

    #[test]
    fn allowed_services_are_read_strictly() {
        assert_eq!(services("829:phone"), Some(vec![(829, "phone".to_owned())]));
        assert_eq!(
            services("829:phone, 830:video-call"),
            Some(vec![
                (829, "phone".to_owned()),
                (830, "video-call".to_owned())
            ])
        );
        for bad in ["phone", "x:phone", "829:", "829:Phone", "829:a b"] {
            assert_eq!(services(bad), None, "{bad}");
        }
    }

    /// Only `privacy.camera` with a flag is the global switch (OFFEN-PLAN 11.12).
    #[test]
    fn only_the_privacy_flag_is_the_switch() {
        assert_eq!(switch_of(SWITCH, &SettingValue::Flag(false)), Some(false));
        assert_eq!(switch_of(SWITCH, &SettingValue::Flag(true)), Some(true));
        assert_eq!(
            switch_of("privacy.microphone", &SettingValue::Flag(false)),
            None
        );
        assert_eq!(switch_of(SWITCH, &SettingValue::Text("off".into())), None);
    }

    #[test]
    fn who_watches_is_followed_per_stream() {
        use crate::proto::{Mode, Status};
        let engine_free = CameraService {
            shared: Arc::new(Shared::default()),
            engine: None,
            present: Box::new(|| true),
            asking: false,
            listed: None,
            watching: std::collections::BTreeMap::new(),
            grants: Grants::default(),
            questions: Vec::new(),
            on: true,
        };
        let mut s = engine_free;
        let started = |app: &str| Event::Started {
            app: app.into(),
            mode: Mode::Full,
            camera: 0,
        };
        let ended = |app: &str| Event::Ended {
            app: app.into(),
            why: Status::Ok,
        };
        s.grants.decide("camera", Some(Decision::AllowOnce));
        assert!(s.granted("camera"));
        assert!(s.watch(&started("camera")));
        assert!(s.watch(&ended("camera")));
        assert!(
            !s.granted("camera"),
            "this time only: over with the last stream"
        );
        assert!(s.watch(&started("foreign.apk-scan")));
        assert!(!s.watch(&started("foreign.apk-scan")), "a second stream");
        assert_eq!(s.watching().apps, ["foreign.apk-scan"]);
        assert!(
            !s.watch(&ended("foreign.apk-scan")),
            "one stream still runs"
        );
        assert!(s.watch(&ended("foreign.apk-scan")));
        assert!(!s.watching().in_use());
        assert!(!s.watch(&ended("foreign.apk-chat")));
    }

    #[test]
    fn only_the_system_apps_and_allowed_apps_from_other_systems_are_in_the_list() {
        let apps = [
            app("camera", 20_001, "app.system"),
            app("foreign.apk-scan", 20_007, PROFILE),
            app("foreign.apk-chat", 20_008, PROFILE),
            app("foreign.deb-cheese", 20_009, PROFILE),
        ];
        let named = ["foreign.apk-scan".to_owned(), "camera".to_owned()];
        let camera_app = (20_001, "camera".to_owned());
        let mut yes = Grants::default();
        assert_eq!(
            allowed(&apps, &named, &yes),
            vec![(20_007, "foreign.apk-scan".to_owned())],
            "the system's camera app only after the person said yes"
        );
        yes.decide("camera", Some(Decision::AllowAlways));
        assert_eq!(
            allowed(&apps, &named, &yes),
            vec![camera_app.clone(), (20_007, "foreign.apk-scan".to_owned())],
            "the system's camera app, and only the named app of another system"
        );
        assert_eq!(allowed(&apps, &[], &yes), vec![camera_app], "taken back");
        let standard = [app("game", 20_002, "app.standard")];
        let mut game = Grants::default();
        game.decide("game", Some(Decision::AllowAlways));
        assert!(
            allowed(&standard, &["game".to_owned()], &game).is_empty(),
            "never another profile"
        );
        assert!(allowed(&[], &named, &yes).is_empty(), "not installed");
    }

    #[test]
    fn only_a_system_app_is_asked_about() {
        assert_eq!(app_of_caller("app.camera"), Some("camera"));
        assert_eq!(app_of_caller("system.calld"), None);
        assert_eq!(app_of_caller("app."), None);
        assert_eq!(app_of_caller("app.a/b"), None);
    }
}
