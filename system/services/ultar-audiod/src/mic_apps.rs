//! The microphone of the system's own apps that record only with the person's word: the camera
//! app records the sound of its videos (OFFEN-PLAN 4.1c, the owner's decision of 21.12.2026).
//!
//! Such an app has a socket of its own at the sound server (`app.<id>:launcher`) and in the bus
//! policy a rule `app.<id>.mic` with `audio.capture` – no program has that identity, it only says
//! that the app may record at all. The app itself never holds `audio.capture`. Before it records
//! it calls `audio.prepare_mic`; the first time the service asks the person in the system dialog
//! (`sysdialog.permission`, microphone; on a helper thread, the loop stays free). "Always" is kept
//! in a file below the service's state (one launcher id per line); "this time" lasts until the
//! app's streams have ended; "no" and no answer keep nothing, the app may ask at its next
//! recording. The answers are those of the person in front: each has a file of their own
//! ([`ultar_svckit::person`], OFFEN-PLAN 1.6). Until the yes the engine refuses the app's
//! recording stream ([`Members`] of its socket hold its user id only while it is allowed) –
//! whatever the app does.
//!
//! [`Members`]: crate::engine::Members

use crate::engine::Holder;
use crate::service::AudioService;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::audio::{
    AudioOutcome, AudioReply, ForgetMic, MicAllowed, MicApps, MicAppsReply, PrepareMic,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::sysdialog::{
    AskPermission, Decision, Permission, CALL_TIMEOUT_MS, REASON_VIDEO_SOUND,
};
use ultar_bus::{Client, IncomingRequest};
use ultar_service::log::{Level, Record};
use ultar_svckit::person::{own_file, InFront};
use ultar_svckit::Bus;

/// Most apps kept as "always".
pub const MAX_KEPT: usize = 64;
/// Longest launcher id kept.
const MAX_ID: usize = 64;

/// Whether `id` is a launcher id as the file keeps it (no line breaks, no path parts).
pub fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// The launcher id of a bus caller that is an app (`app.camera` → `camera`).
pub fn app_of_caller(caller: &str) -> Option<&str> {
    caller.strip_prefix("app.").filter(|id| id_ok(id))
}

/// The answers of the person in front for the system apps that ask for the microphone.
#[derive(Debug, Default, Clone)]
pub struct MicGrants {
    /// The file of the device as a whole, beside which everybody's own lies.
    device: Option<PathBuf>,
    /// Whose answers these are.
    front: InFront,
    /// Where "always" is kept (`None`: only while the service runs – tests).
    file: Option<PathBuf>,
    always: BTreeSet<String>,
    /// "This time": the app and whether it has held a stream since.
    once: BTreeMap<String, bool>,
}

impl MicGrants {
    /// The answers kept in `device`, nobody being in front yet.
    pub fn load(device: Option<PathBuf>) -> MicGrants {
        MicGrants::of(device, InFront::default())
    }

    /// Follows `session.state`; `true` when somebody else is in front now: from here on the
    /// answers are theirs, nothing of the person before counts, not even "this time".
    pub fn follow(&mut self, state: SessionState) -> bool {
        let changed = self.front.follow(state);
        if changed {
            *self = MicGrants::of(self.device.take(), self.front.clone());
        }
        changed
    }

    /// The answers of `front` (a missing file: nobody yet; lines that are no launcher id are
    /// left out).
    fn of(device: Option<PathBuf>, front: InFront) -> MicGrants {
        let file = device.as_deref().and_then(|d| own_file(d, front.user()));
        let always = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|text| {
                text.lines()
                    .map(str::trim)
                    .filter(|l| id_ok(l))
                    .take(MAX_KEPT)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        MicGrants {
            device,
            front,
            file,
            always,
            once: BTreeMap::new(),
        }
    }

    /// The apps allowed "always" (sorted).
    pub fn always(&self) -> Vec<String> {
        self.always.iter().cloned().collect()
    }

    /// Takes the microphone of `id` back ("always" and "this time"). `false`: not a launcher id.
    pub fn forget(&mut self, id: &str) -> bool {
        if !id_ok(id) {
            return false;
        }
        self.once.remove(id);
        if self.always.remove(id) {
            let _ = self.save();
        }
        true
    }

    /// Whether the app `id` may record now.
    pub fn allows(&self, id: &str) -> bool {
        self.always.contains(id) || self.once.contains_key(id)
    }

    /// Takes the person's `decision` for `id` (`None`: no answer). `true` when the app may
    /// record now.
    pub fn decide(&mut self, id: &str, decision: Option<Decision>) -> bool {
        if !id_ok(id) {
            return false;
        }
        match decision {
            Some(Decision::AllowAlways) if self.always.len() < MAX_KEPT => {
                self.always.insert(id.to_owned());
                // kept in memory even when the file cannot be written: the person said yes
                let _ = self.save();
                true
            }
            Some(Decision::AllowAlways | Decision::AllowOnce) => {
                self.once.insert(id.to_owned(), false);
                true
            }
            Some(Decision::Deny) | None => false,
        }
    }

    /// The apps that hold a stream now: "this time" ends for an app that has held one and
    /// holds none any more. `true` when an answer ended.
    pub fn streams(&mut self, holding: &[String]) -> bool {
        let before = self.once.len();
        for (app, seen) in &mut self.once {
            *seen |= holding.contains(app);
        }
        self.once
            .retain(|app, seen| !*seen || holding.contains(app));
        self.once.len() != before
    }

    /// Writes "always" whole (a new file, then renamed over the old one).
    fn save(&self) -> std::io::Result<()> {
        let Some(file) = self.file.as_deref() else {
            return Ok(());
        };
        let next = with_suffix(file);
        {
            let mut out = std::fs::File::create(&next)?;
            for id in &self.always {
                writeln!(out, "{id}")?;
            }
            out.sync_all()?;
        }
        std::fs::rename(&next, file)
    }
}

fn with_suffix(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".neu");
    PathBuf::from(name)
}

impl AudioService {
    /// `audio.prepare_mic`: answers at once for an app that is allowed or may not ask; else
    /// asks the person and answers with the decision.
    pub(crate) fn prepare_mic(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let app = app_of_caller(request.caller()).map(str::to_owned);
        // only an app whose socket records with the person's word (bus policy app.<id>.mic)
        let app = app.filter(|a| self.sound.as_ref().is_some_and(|s| s.has_app_mic(a)));
        // with the master switch off no answer of the person would help: nobody is asked
        let app = app.filter(|_| self.sound.as_ref().is_some_and(|s| s.mic_on));
        let Some(app) = app else {
            let _ = request.reply(&MicAllowed { allowed: false });
            return;
        };
        if self.mic_grants.allows(&app) {
            self.fill_app_mics();
            let _ = request.reply(&MicAllowed { allowed: true });
            return;
        }
        if self.mic_questions.contains(&app) {
            // one question per app at a time; this one is answered "not now"
            let _ = request.reply(&MicAllowed { allowed: false });
            return;
        }
        let ask = AskPermission {
            app_id: app.clone(),
            // the dialog names the app from its own catalogue (`app.<id>`), never a text the
            // app chose
            app_name: format!("app.{app}"),
            permission: Permission::Microphone,
            // the board CameraMic: "Record sound with the video", two answers
            reason: Some(ultar_bus::Text::key(REASON_VIDEO_SOUND)),
        };
        self.mic_questions.push(app.clone());
        let asked = self.mic_grants.front.clone();
        let started = bus.later(move |client: &Client| {
            let decision = client
                .call(&ask, Duration::from_millis(CALL_TIMEOUT_MS))
                .ok()
                .map(|r| r.decision);
            Box::new(move |s: &mut AudioService, bus: &Bus<'_, AudioService>| {
                // (an answer that comes when somebody else is in front is not theirs)
                let theirs = s.mic_grants.front == asked;
                let allowed = theirs && s.mic_decided(&app, decision, bus);
                let _ = request.reply(&MicAllowed { allowed });
            })
        });
        if !started {
            self.mic_questions.pop();
            bus.log(Record::new(Level::Warn, "audiod.ask_refused_busy"));
        }
    }

    /// Answers the microphone calls of system apps and Settings; any other request comes back.
    pub(crate) fn mic_request(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        use ultar_bus::Call;
        match request.method() {
            m if m == PrepareMic::METHOD => self.prepare_mic(request, bus),
            m if m == MicApps::METHOD => self.mic_apps(request),
            m if m == ForgetMic::METHOD => self.forget_mic(request, bus),
            _ => return Some(request),
        }
        None
    }

    /// `audio.mic_apps`: the apps allowed "always" (Settings › Apps).
    pub(crate) fn mic_apps(&self, request: IncomingRequest) {
        let apps = self.mic_grants.always();
        let _ = request.respond::<MicApps>(|_| Ok(MicAppsReply { apps }));
    }

    /// `audio.forget_mic`: the person takes the microphone back in Settings; a recording that
    /// runs ends (the engine closes a stream whose app is no member any more).
    pub(crate) fn forget_mic(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(c) = request.decode::<ForgetMic>() else {
            let _ = request.fail(ultar_bus::ErrorCode::BadPayload);
            return;
        };
        let outcome = if self.mic_grants.forget(&c.app) {
            self.fill_app_mics();
            bus.log(Record::new(Level::Info, "audiod.mic_forgotten").id_or_invalid("app", &c.app));
            AudioOutcome::Done
        } else {
            AudioOutcome::Invalid
        };
        let _ = request.reply(&AudioReply { outcome });
    }

    /// `session.state`: with somebody else in front their own answers count; an open question
    /// counts for nobody.
    pub(crate) fn mic_person(&mut self, state: SessionState) {
        if self.mic_grants.follow(state) {
            self.mic_questions.clear();
            self.fill_app_mics();
        }
    }

    /// Takes the person's decision about `app`; `true` when it may record now.
    pub fn mic_decided(
        &mut self,
        app: &str,
        decision: Option<Decision>,
        bus: &Bus<'_, Self>,
    ) -> bool {
        self.mic_questions.retain(|a| a != app);
        let yes = self.mic_grants.decide(app, decision);
        self.fill_app_mics();
        bus.log(
            Record::new(Level::Info, "audiod.mic_asked")
                .id_or_invalid("app", app)
                .flag("allowed", yes),
        );
        yes
    }

    /// Lets exactly the allowed system apps record.
    pub(crate) fn fill_app_mics(&self) {
        if let Some(s) = self.sound.as_ref() {
            s.fill_app_mics(|app| self.mic_grants.allows(app));
        }
    }

    /// The apps holding a stream changed: "this time" may have ended.
    pub(crate) fn mic_streams(&mut self, holders: &[Holder]) {
        let apps: Vec<String> = holders
            .iter()
            .filter_map(|h| match h {
                Holder::App(a) => Some(a.clone()),
                Holder::Uid(_) => None,
            })
            .collect();
        if self.mic_grants.streams(&apps) {
            self.fill_app_mics();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_is_kept_and_this_time_ends_with_the_streams() {
        let dir = std::env::temp_dir().join(format!("audiod-mic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mic-apps");
        let _ = std::fs::remove_file(&file);
        let mut g = MicGrants::load(Some(file.clone()));
        assert!(!g.allows("camera"), "nobody before the person said yes");
        assert!(!g.decide("camera", Some(Decision::Deny)));
        assert!(!g.decide("camera", None), "no answer is no");
        assert!(!g.allows("camera"));
        // this time: until the app's streams have come and gone
        assert!(g.decide("camera", Some(Decision::AllowOnce)));
        assert!(!g.streams(&[]), "not ended before it ever recorded");
        assert!(g.allows("camera"));
        assert!(!g.streams(&["camera".into()]));
        assert!(g.allows("camera"));
        assert!(g.streams(&[]), "its last stream ended");
        assert!(!g.allows("camera"));
        assert!(
            !MicGrants::load(Some(file.clone())).allows("camera"),
            "not kept"
        );
        // always: kept across restarts and streams
        assert!(g.decide("camera", Some(Decision::AllowAlways)));
        assert!(!g.streams(&[]));
        assert!(g.allows("camera"));
        assert!(MicGrants::load(Some(file.clone())).allows("camera"));
        assert_eq!(g.always(), ["camera"]);
        // taken back in Settings: gone, also after a restart
        assert!(g.forget("camera") && !g.allows("camera"));
        assert!(!MicGrants::load(Some(file.clone())).allows("camera"));
        assert!(!g.forget("../x"));
        assert!(g.decide("camera", Some(Decision::AllowAlways)));
        std::fs::write(&file, "camera\n../x\n\nA\n").unwrap();
        let read = MicGrants::load(Some(file));
        assert!(read.allows("camera") && !read.allows("../x") && !read.allows("A"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Everybody answers for themselves (OFFEN-PLAN 1.6).
    #[test]
    fn each_person_has_their_own_answers() {
        let front = |user: Option<&str>| SessionState {
            user: user.map(str::to_owned),
            signed_in: Vec::new(),
        };
        let dir = std::env::temp_dir().join(format!("audiod-people-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut g = MicGrants::load(Some(dir.join("mic-apps")));
        assert!(g.follow(front(Some("anna"))));
        assert!(g.decide("camera", Some(Decision::AllowAlways)));
        assert!(g.follow(front(None)) && !g.allows("camera"), "nobody there");
        assert!(g.follow(front(Some("bert"))));
        assert!(!g.allows("camera"), "bert was never asked");
        assert!(g.decide("camera", Some(Decision::AllowOnce)));
        assert!(g.follow(front(Some("anna"))) && g.allows("camera"));
        assert!(g.follow(front(Some("bert"))));
        assert!(!g.allows("camera"), "\"this time\" ended with his session");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_apps_are_callers_that_ask() {
        assert_eq!(app_of_caller("app.camera"), Some("camera"));
        for bad in ["system.voiced", "app.", "app.a/b", "app.Camera", "camera"] {
            assert_eq!(app_of_caller(bad), None, "{bad}");
        }
    }
}
