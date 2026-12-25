//! The bus side of the audio service.

use crate::engine::{Engine, Event};
use crate::mixer::{Mixer, Saved};
use crate::sound::{is_sound_call, Sound};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::audio::{
    AppStreams, AppStreamsReply, AudioOutcome, AudioReply, AudioState, Inputs, InputsReply,
    Outputs, OutputsReply, SetAppVolume, SetInput, SetMute, SetOutput, SetVolume, WatchLevel,
    SERVICE,
};
use ultar_bus::messages::foreign::Microphones;
use ultar_bus::messages::launcher::List;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed, Get, SettingValue};
use ultar_bus::messages::voice::{AudioDone, Capture, Play};
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_hal_linux::CardControls;
use ultar_service::log::{Level, Record};
use ultar_svckit::person::forget_removed;
use ultar_svckit::{store, Bus, Service};

/// How often the cards are looked at again (hot-plug, changes by other programs).
pub const TICK: Duration = Duration::from_secs(5);

/// The setting that puts both channels into every speaker.
const MONO_KEY: &str = "accessibility.mono_audio";

/// The master switch of the Privacy page: off, no app hears the microphone (OFFEN-PLAN 11.12).
pub const MIC_KEY: &str = "privacy.microphone";

fn flag_of(value: &SettingValue) -> Option<bool> {
    match value {
        SettingValue::Flag(on) => Some(*on),
        _ => None,
    }
}

/// The audio service.
pub struct AudioService {
    mono_known: bool,
    /// The settings service said whether the microphone is on.
    mic_known: bool,
    mixer: Mixer,
    state_file: PathBuf,
    last: Option<AudioState>,
    pub(crate) sound: Option<Sound>,
    /// The output and the microphone in use as the sound server was told.
    told: (Option<String>, Option<String>),
    /// Volume and mute are applied by the sound server, not by the card.
    software_volume: bool,
    /// The default sound node and the chosen microphone (the Ultar kernel's nodes only).
    inputs: Option<(PathBuf, crate::inputs::Choice)>,
    /// Where the volume of each app is kept.
    apps_file: PathBuf,
    /// The devices of calls and the outputs of apps (`audio.routes`).
    pub(crate) routes: crate::routes::Kept,
    /// The person's answers for system apps that record only with their word (`mic_apps`).
    pub(crate) mic_grants: crate::mic_apps::MicGrants,
    /// The apps whose question is in the system dialog now.
    pub(crate) mic_questions: Vec<String>,
}

impl AudioService {
    /// A service over `hal`, keeping its choices below `state_dir` (a damaged file is
    /// ignored: the driver defaults stay).
    pub fn new(hal: Box<dyn CardControls>, state_dir: PathBuf) -> Self {
        let state_file = state_dir.join("audio");
        let apps_file = state_dir.join("audio-apps");
        let mic_grants = crate::mic_apps::MicGrants::load(Some(state_dir.join("mic-apps")));
        let routes = crate::routes::Kept::load(state_dir.join("audio-routes"));
        let saved = Saved::load(&state_file);
        Self {
            mono_known: false,
            mic_known: false,
            mixer: Mixer::new(hal, saved),
            state_file,
            last: None,
            sound: None,
            told: (None, None),
            software_volume: false,
            inputs: None,
            apps_file,
            routes,
            mic_grants,
            mic_questions: Vec::new(),
        }
    }

    /// The microphone can be chosen apart from the output: `node` is the default sound node,
    /// `choice` is shared with the card opener.
    /// The microphone chosen before the restart comes back; whether it is plugged in is asked
    /// each time it is used (`inputs::active`), so a missing one falls back to the default.
    pub fn with_inputs(mut self, node: PathBuf, choice: crate::inputs::Choice) -> Self {
        if let Some(id) = self.mixer.saved().input.clone() {
            choice.set(Some(id));
        }
        self.inputs = Some((node, choice));
        self
    }

    /// The id of the output in use if it is not the default card.
    fn other_output(&self) -> Option<String> {
        let active = self.mixer.outputs().into_iter().find(|o| o.active)?;
        (active.id != crate::nodecards::BUILT_IN).then_some(active.id)
    }

    /// The outputs, the one in use marked.
    pub(crate) fn output_list(&self) -> Vec<ultar_bus::messages::audio::Output> {
        self.mixer.outputs()
    }

    /// Volume and mute as a gain for the outputs beside the one in use, where the sound server
    /// applies them.
    pub(crate) fn other_gains(
        &self,
        outputs: &[ultar_bus::messages::audio::Output],
    ) -> Vec<(String, u16)> {
        let gain = |id: &str| {
            let (percent, muted) = self.mixer.level_of(id)?;
            Some((id.to_owned(), crate::nodecards::master_gain(percent, muted)))
        };
        let others = outputs.iter().filter(|o| self.software_volume && !o.active);
        others.filter_map(|o| gain(&o.id)).collect()
    }

    pub(crate) fn input_list(&self) -> Vec<ultar_bus::messages::audio::Output> {
        match &self.inputs {
            Some((node, choice)) => {
                crate::inputs::list(node, choice, self.other_output().as_deref())
            }
            None => Vec::new(),
        }
    }

    fn set_input(&mut self, id: &str) -> ultar_bus::messages::audio::AudioOutcome {
        use ultar_bus::messages::audio::AudioOutcome;
        let Some((node, choice)) = &self.inputs else {
            return AudioOutcome::NoDevice;
        };
        if !id.is_empty() && !crate::inputs::ids(node).iter().any(|i| i == id) {
            return AudioOutcome::Invalid;
        }
        let chosen = (!id.is_empty()).then(|| id.to_owned());
        choice.set(chosen.clone());
        // kept in the state file by `request` (`save`) before the answer goes out
        self.mixer.set_input(chosen);
        AudioOutcome::Done
    }

    /// The cards have no volume control of their own (the Ultar kernel's sound nodes): the
    /// sound server applies volume and mute to what it plays.
    pub fn with_software_volume(mut self) -> Self {
        self.software_volume = true;
        self
    }

    /// Makes the service the sound server: it takes `engine` (the one holder of the card).
    pub fn with_sound(mut self, engine: Engine) -> Self {
        let mut sound = Sound::new(engine);
        // the output chosen before the restart
        if let Some(id) = self.mixer.saved().output.clone() {
            sound.set_output(Some(id));
        }
        // the volume of each app as the person left it
        for (app, percent) in store::load::<Vec<(String, u8)>>(&self.apps_file).unwrap_or_default()
        {
            let _ = sound.set_app_volume(&app, percent);
        }
        self.sound = Some(sound);
        self
    }

    /// The master switch `privacy.microphone` as the settings have it (`None`: no flag).
    fn set_mic_on(&mut self, on: Option<bool>, bus: &Bus<'_, Self>) {
        let (Some(on), Some(sound)) = (on, self.sound.as_mut()) else {
            return;
        };
        self.mic_known = true;
        if sound.mic_on != on {
            sound.set_mic_on(on);
            bus.log(Record::new(Level::Info, "audiod.mic_switch").flag("on", on));
        }
    }

    /// Asks for the switch until the settings service has answered once; later changes come
    /// as `settings.changed`. Asked on a helper thread: the settings may be starting.
    fn learn_mic_switch(&mut self, bus: &Bus<'_, Self>) {
        if self.mic_known || self.sound.is_none() {
            return;
        }
        bus.later(|client: &ultar_bus::Client| {
            let get = Get {
                key: MIC_KEY.to_owned(),
            };
            let reply = client.call(&get, Duration::from_secs(2)).ok();
            Box::new(move |s: &mut AudioService, bus: &Bus<'_, AudioService>| {
                // a change that came meanwhile is newer than this answer
                if let Some(reply) = reply.filter(|_| !s.mic_known) {
                    s.set_mic_on(reply.value.as_ref().and_then(flag_of), bus);
                    s.mic_known = true;
                }
            })
        });
    }

    /// An event of the engine thread (runs on the service loop).
    pub fn sound_event(&mut self, event: Event, bus: &Bus<'_, Self>) {
        if let Event::Streams(holders) = &event {
            self.mic_streams(holders);
        }
        if let Some(s) = self.sound.as_mut() {
            s.event(event, bus);
        }
    }

    fn sound_call(&mut self, request: IncomingRequest) {
        let method = request.method().to_owned();
        let caller = request.caller().to_owned();
        if method == Capture::METHOD {
            let Ok(c) = request.decode::<Capture>() else {
                let _ = request.fail(ErrorCode::BadPayload);
                return;
            };
            let ok = self
                .sound
                .as_mut()
                .is_some_and(|s| s.set_capture(&caller, c.on));
            let _ = request.reply(&AudioDone { ok });
        } else {
            let Ok(p) = request.decode::<Play>() else {
                let _ = request.fail(ErrorCode::BadPayload);
                return;
            };
            match self.sound.as_mut() {
                Some(s) => s.play(request, p),
                None => {
                    let _ = request.reply(&AudioDone { ok: false });
                }
            }
        }
    }

    /// The calls of Settings › Sound: the apps' volumes and the level; `None`: not one.
    fn settings_call(
        &mut self,
        request: &IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<AudioOutcome> {
        let method = request.method();
        if method == WatchLevel::METHOD {
            let on = request.decode::<WatchLevel>().ok()?.on;
            let caller = request.caller().to_owned();
            let sound = self.sound.as_mut();
            let ok = sound.is_some_and(|s| s.watch_level(&caller, on, Instant::now()));
            return Some(if ok {
                AudioOutcome::Done
            } else {
                AudioOutcome::NoDevice
            });
        }
        if method != SetAppVolume::METHOD {
            return None;
        }
        let c = request.decode::<SetAppVolume>().ok()?;
        let Some(sound) = self.sound.as_mut() else {
            return Some(AudioOutcome::NoDevice);
        };
        let outcome = sound.set_app_volume(&c.app, c.percent);
        if store::save(&self.apps_file, &sound.app_volumes()).is_err() {
            bus.log(Record::new(Level::Warn, "audiod.not_saved"));
        }
        Some(outcome)
    }

    /// Answers the calls of Settings › Sound; any other request comes back.
    fn settings_request(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        let method = request.method().to_owned();
        if method == AppStreams::METHOD {
            let streams = self.sound.as_ref().map(Sound::app_streams);
            let streams = streams.unwrap_or_default();
            let _ = request.respond::<AppStreams>(|_| Ok(AppStreamsReply { streams }));
            return None;
        }
        if method != WatchLevel::METHOD && method != SetAppVolume::METHOD {
            return Some(request);
        }
        let _ = match self.settings_call(&request, bus) {
            Some(outcome) => request.reply(&AudioReply { outcome }),
            None => request.fail(ErrorCode::BadPayload),
        };
        None
    }

    /// The sound goes to the output the state names and comes from the microphone in use: the
    /// chosen ones as soon as they are there (a headset plugged in again, or after the start),
    /// what is there instead while they are not.
    fn follow(&mut self, output: Option<&String>) {
        let input = self.input_list().into_iter().find(|i| i.active);
        let now = (output.cloned(), input.map(|i| i.id));
        let Some(sound) = self.sound.as_mut().filter(|_| self.told != now) else {
            return;
        };
        if self.told.0 == now.0 {
            sound.reopen();
        } else {
            sound.set_output(now.0.clone());
        }
        self.told = now;
    }

    fn publish(&mut self, bus: &Bus<'_, Self>) {
        let now = self.mixer.state();
        self.follow(now.output_id.as_ref());
        self.send_routes();
        if self.last.as_ref() != Some(&now) {
            if let (true, Some(sound)) = (self.software_volume, self.sound.as_mut()) {
                let gain = crate::nodecards::master_gain(now.volume_percent, now.muted);
                // nothing chosen yet (no card): leave the sound as it is
                sound.set_master(if now.present { gain } else { 1000 });
            }
            bus.retain(&now);
            self.last = Some(now);
        }
    }

    fn save(&self, bus: &Bus<'_, Self>) {
        if store::save(&self.state_file, self.mixer.saved()).is_err() {
            bus.log(Record::new(Level::Warn, "audiod.not_saved"));
        }
    }
}

impl Service for AudioService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(TICK)
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        self.mixer.rescan();
        if let Some(s) = self.sound.as_mut() {
            s.start(bus);
        }
        if self.mixer.state().present {
            bus.log(Record::new(Level::Info, "audiod.device"));
        } else {
            bus.log(Record::new(Level::Info, "audiod.no_device"));
        }
        self.publish(bus);
        // the switch as stored, before anybody records
        self.learn_mic_switch(bus);
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if is_sound_call(request.method()) {
            self.sound_call(request);
            return;
        }
        let request = self
            .mic_request(request, bus)
            .and_then(|r| self.settings_request(r, bus))
            .and_then(|r| self.routes_request(r, bus));
        let Some(request) = request else {
            return;
        };
        let outcome = match request.method() {
            m if m == Outputs::METHOD => {
                let outputs = self.mixer.outputs();
                let _ = request.respond::<Outputs>(|_| Ok(OutputsReply { outputs }));
                return;
            }
            m if m == Inputs::METHOD => {
                let inputs = self.input_list();
                let _ = request.respond::<Inputs>(|_| Ok(InputsReply { inputs }));
                return;
            }
            m if m == SetInput::METHOD => {
                request.decode::<SetInput>().map(|c| self.set_input(&c.id))
            }
            m if m == SetVolume::METHOD => request
                .decode::<SetVolume>()
                .map(|c| self.mixer.set_volume(c.percent)),
            m if m == SetMute::METHOD => request
                .decode::<SetMute>()
                .map(|c| self.mixer.set_mute(c.on)),
            // (the sound follows the choice in `publish`)
            m if m == SetOutput::METHOD => request
                .decode::<SetOutput>()
                .map(|c| self.mixer.set_output(&c.id)),
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
                return;
            }
        };
        match outcome {
            Ok(outcome) => {
                // Kept before it is confirmed: a crash right after the answer loses nothing.
                self.save(bus);
                let _ = request.reply(&AudioReply { outcome });
                self.publish(bus);
            }
            Err(_) => {
                let _ = request.fail(ErrorCode::BadPayload);
            }
        }
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![Changed::TOPIC, SessionState::TOPIC, RemovedAccounts::TOPIC]
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if forget_removed(self.apps_file.parent(), &event) {
            return;
        }
        if event.topic == SessionState::TOPIC {
            if let Ok(state) = event.decode::<SessionState>() {
                self.mic_person(state);
            }
            return;
        }
        if event.topic != Changed::TOPIC {
            return;
        }
        if let Ok(c) = event.decode::<Changed>() {
            if c.key == MONO_KEY {
                if let (Some(on), Some(s)) = (flag_of(&c.value), self.sound.as_mut()) {
                    s.set_mono(on);
                }
                self.mono_known = true;
            } else if c.key == MIC_KEY {
                self.set_mic_on(flag_of(&c.value), bus);
            }
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        if let Some(s) = self.sound.as_mut() {
            s.expire(Instant::now());
        }
        let now = Instant::now();
        if self.sound.as_ref().is_some_and(|s| s.apps_due(now)) {
            // the apps' user ids (the browser's sound socket is the browser's, by user id)
            if let Ok(reply) = bus.call(&List {}, Duration::from_millis(500)) {
                // who of the apps from other systems may record: no answer is nobody
                let asks = self.sound.as_ref().is_some_and(Sound::asks_recorders);
                let recorders = asks
                    .then(|| bus.call(&Microphones {}, Duration::from_millis(500)).ok())
                    .flatten()
                    .map_or_else(Vec::new, |r| r.apps);
                if let Some(s) = self.sound.as_mut() {
                    s.apps_listed(now, &reply.apps, &recorders);
                }
                // a camera app's user id may be new: its microphone follows the person's answer
                self.fill_app_mics();
            }
            // no answer (the launcher is not up yet): asked again at the next tick
        }
        self.learn_mic_switch(bus);
        if !self.mono_known && self.sound.is_some() {
            // until the settings service answers, mono is off
            let get = Get {
                key: MONO_KEY.to_owned(),
            };
            if let Ok(reply) = bus.call(&get, Duration::from_millis(200)) {
                self.mono_known = true;
                if let (Some(on), Some(s)) =
                    (reply.value.as_ref().and_then(flag_of), self.sound.as_mut())
                {
                    s.set_mono(on);
                }
            }
        }
        self.mixer.rescan();
        self.publish(bus);
    }
}

#[cfg(test)]
mod input_choice_tests {
    use super::*;
    use ultar_hal::HalResult;
    use ultar_hal_linux::Card;

    struct NoCards;
    impl CardControls for NoCards {
        fn cards(&self) -> Vec<Card> {
            Vec::new()
        }
        fn volume(&self, _: &Card) -> HalResult<u8> {
            Ok(0)
        }
        fn set_volume(&self, _: &Card, _: u8) -> HalResult<()> {
            Ok(())
        }
        fn muted(&self, _: &Card) -> HalResult<bool> {
            Ok(false)
        }
        fn set_muted(&self, _: &Card, _: bool) -> HalResult<()> {
            Ok(())
        }
    }

    fn nodes(dir: &std::path::Path) -> PathBuf {
        let snd = dir.join("snd");
        std::fs::create_dir_all(&snd).unwrap();
        let node = snd.join("pcm");
        std::fs::write(&node, b"").unwrap();
        std::fs::write(snd.join("mic-usb1"), b"").unwrap();
        node
    }

    #[test]
    fn a_chosen_microphone_survives_a_restart() {
        let dir = tempdir();
        let node = nodes(&dir);
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let choice = crate::inputs::Choice::default();
        let mut s = AudioService::new(Box::new(NoCards), state.clone())
            .with_inputs(node.clone(), choice.clone());
        assert_eq!(s.set_input(crate::nodecards::BUILT_IN), AudioOutcome::Done);
        store::save(&s.state_file, s.mixer.saved()).unwrap();

        // restart: a fresh choice gets the saved one, not the plugged-in microphone
        let again = crate::inputs::Choice::default();
        let _s =
            AudioService::new(Box::new(NoCards), state).with_inputs(node.clone(), again.clone());
        assert_eq!(again.get().as_deref(), Some(crate::nodecards::BUILT_IN));
        assert_eq!(
            crate::inputs::active(&node, &again, None).as_deref(),
            Some(crate::nodecards::BUILT_IN)
        );
    }

    #[test]
    fn no_saved_choice_leaves_the_service_to_choose() {
        let dir = tempdir();
        let node = nodes(&dir);
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        // a file of the old form (without `input`) still reads, levels and output included
        #[derive(serde::Serialize)]
        struct Old {
            output: Option<String>,
            levels: std::collections::BTreeMap<String, (u8, bool)>,
        }
        let old = Old {
            output: Some("usb1".into()),
            levels: [("usb1".to_owned(), (40u8, true))].into_iter().collect(),
        };
        store::save(&state.join("audio"), &old).unwrap();
        let choice = crate::inputs::Choice::default();
        let mut s = AudioService::new(Box::new(NoCards), state.clone())
            .with_inputs(node.clone(), choice.clone());
        assert_eq!(choice.get(), None);
        assert_eq!(s.mixer.saved().output.as_deref(), Some("usb1"));
        assert_eq!(s.mixer.saved().levels.get("usb1"), Some(&(40, true)));
        // the microphone-only device wins without a choice
        assert_eq!(
            crate::inputs::active(&node, &choice, None).as_deref(),
            Some("mic1")
        );
        // an unknown id is refused and not kept
        assert_eq!(s.set_input("mic9"), AudioOutcome::Invalid);
        assert_eq!(s.mixer.saved().input, None);
        // the empty id hands the choice back to the service and is kept as such
        assert_eq!(s.set_input("mic1"), AudioOutcome::Done);
        assert_eq!(s.set_input(""), AudioOutcome::Done);
        assert_eq!(s.mixer.saved().input, None);
    }

    fn tempdir() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!(
            "audiod-input-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}
