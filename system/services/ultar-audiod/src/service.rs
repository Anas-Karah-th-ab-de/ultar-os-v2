//! The bus side of the audio service.

use crate::engine::{Engine, Event};
use crate::mixer::{Mixer, Saved};
use crate::sound::{is_sound_call, Sound};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::audio::{
    AppStreams, AppStreamsReply, AudioOutcome, AudioReply, AudioState, ForgetMic, Inputs,
    InputsReply, MicApps, Outputs, OutputsReply, PrepareMic, SetAppVolume, SetInput, SetMute,
    SetOutput, SetVolume, WatchLevel, SERVICE,
};
use ultar_bus::messages::foreign::Microphones;
use ultar_bus::messages::launcher::List;
use ultar_bus::messages::settings::{Changed, Get, SettingValue};
use ultar_bus::messages::voice::{AudioDone, Capture, Play};
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_hal_linux::CardControls;
use ultar_service::log::{Level, Record};
use ultar_svckit::{store, Bus, Service};

/// How often the cards are looked at again (hot-plug, changes by other programs).
pub const TICK: Duration = Duration::from_secs(5);

/// The setting that puts both channels into every speaker.
const MONO_KEY: &str = "accessibility.mono_audio";

fn mono_of(value: &SettingValue) -> Option<bool> {
    match value {
        SettingValue::Flag(on) => Some(*on),
        _ => None,
    }
}

/// The audio service.
pub struct AudioService {
    mono_known: bool,
    mixer: Mixer,
    state_file: PathBuf,
    last: Option<AudioState>,
    pub(crate) sound: Option<Sound>,
    /// Volume and mute are applied by the sound server, not by the card.
    software_volume: bool,
    /// The default sound node and the chosen microphone (the Ultar kernel's nodes only).
    inputs: Option<(PathBuf, crate::inputs::Choice)>,
    /// Where the volume of each app is kept.
    apps_file: PathBuf,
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
        let saved = store::load::<Saved>(&state_file).unwrap_or_default();
        Self {
            mono_known: false,
            mixer: Mixer::new(hal, saved),
            state_file,
            last: None,
            sound: None,
            software_volume: false,
            inputs: None,
            apps_file,
            mic_grants,
            mic_questions: Vec::new(),
        }
    }

    /// The microphone can be chosen apart from the output: `node` is the default sound node,
    /// `choice` is shared with the card opener.
    pub fn with_inputs(mut self, node: PathBuf, choice: crate::inputs::Choice) -> Self {
        self.inputs = Some((node, choice));
        self
    }

    /// The id of the output in use if it is not the default card.
    fn other_output(&self) -> Option<String> {
        let active = self.mixer.outputs().into_iter().find(|o| o.active)?;
        (active.id != crate::nodecards::BUILT_IN).then_some(active.id)
    }

    fn input_list(&self) -> Vec<ultar_bus::messages::audio::Output> {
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
        choice.set((!id.is_empty()).then(|| id.to_owned()));
        if let Some(s) = self.sound.as_mut() {
            s.reopen();
        }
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

    fn publish(&mut self, bus: &Bus<'_, Self>) {
        let now = self.mixer.state();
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
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if is_sound_call(request.method()) {
            self.sound_call(request);
            return;
        }
        match request.method() {
            m if m == PrepareMic::METHOD => return self.prepare_mic(request, bus),
            m if m == MicApps::METHOD => return self.mic_apps(request),
            m if m == ForgetMic::METHOD => return self.forget_mic(request, bus),
            _ => {}
        }
        let Some(request) = self.settings_request(request, bus) else {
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
            m if m == SetOutput::METHOD => request.decode::<SetOutput>().map(|c| {
                let outcome = self.mixer.set_output(&c.id);
                // the stream follows the choice, not only volume and mute
                if let (ultar_bus::messages::audio::AudioOutcome::Done, Some(s)) =
                    (outcome, self.sound.as_mut())
                {
                    s.set_output(Some(c.id));
                }
                outcome
            }),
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
        vec![Changed::TOPIC]
    }

    fn event(&mut self, event: RawEvent, _bus: &Bus<'_, Self>) {
        if event.topic != Changed::TOPIC {
            return;
        }
        if let Ok(c) = event.decode::<Changed>() {
            if c.key == MONO_KEY {
                if let (Some(on), Some(s)) = (mono_of(&c.value), self.sound.as_mut()) {
                    s.set_mono(on);
                }
                self.mono_known = true;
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
        if !self.mono_known && self.sound.is_some() {
            // until the settings service answers, mono is off
            let get = Get {
                key: MONO_KEY.to_owned(),
            };
            if let Ok(reply) = bus.call(&get, Duration::from_millis(200)) {
                self.mono_known = true;
                if let (Some(on), Some(s)) =
                    (reply.value.as_ref().and_then(mono_of), self.sound.as_mut())
                {
                    s.set_mono(on);
                }
            }
        }
        self.mixer.rescan();
        self.publish(bus);
    }
}
