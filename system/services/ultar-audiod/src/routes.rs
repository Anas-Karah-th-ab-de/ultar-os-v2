//! The output and the microphone of calls and the outputs of single apps (`audio.routes`,
//! OFFEN-PLAN 8.2c T2): what the person chose, kept across restarts, and which of it holds now.
//! A card that is not plugged in makes no route, nor does the output in use; both keep their
//! place in the choice.

use crate::engine::{Holder, Routes as EngineRoutes};
use crate::service::AudioService;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ultar_bus::messages::app_set::MAX_APP_ID;
use ultar_bus::messages::audio::{
    AppOutput, AudioOutcome, AudioReply, Output, Routes, RoutesReply, SetAppOutput, SetCallDevice,
    MAX_APP_OUTPUTS,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_service::log::{Level, Record};
use ultar_svckit::{store, Bus};

/// What the person chose (the state file `audio-routes`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Chosen {
    /// The output of calls.
    pub call_output: Option<String>,
    /// The microphone of calls.
    pub call_input: Option<String>,
    /// App id and output id, sorted by app.
    pub apps: Vec<(String, String)>,
}

/// The choice, its file and what the engine was told last.
pub struct Kept {
    file: PathBuf,
    chosen: Chosen,
    told: Option<EngineRoutes>,
}

fn in_use(devices: &[Output]) -> Option<&str> {
    devices.iter().find(|d| d.active).map(|d| d.id.as_str())
}

fn there(devices: &[Output], id: &str) -> bool {
    devices.iter().any(|d| d.id == id)
}

impl Chosen {
    /// What of the choice holds with these outputs and microphones; `holders` names the
    /// streams of an app.
    pub fn now(
        &self,
        outputs: &[Output],
        inputs: &[Output],
        holders: impl Fn(&str) -> Vec<Holder>,
    ) -> EngineRoutes {
        let other = |id: &&String| there(outputs, id) && in_use(outputs) != Some(id.as_str());
        let call = self.call_output.as_ref().filter(other).cloned();
        // without a choice of its own the microphone follows the output of calls (a headset)
        let mic = self.call_input.as_ref().or(self.call_output.as_ref());
        let another = |id: &&String| there(inputs, id) && in_use(inputs) != Some(id.as_str());
        let call_mic = mic.filter(another).cloned();
        let apps = self.apps.iter().filter(|(_, output)| other(&output));
        EngineRoutes {
            call,
            call_mic,
            apps: apps
                .flat_map(|(app, output)| {
                    let of = holders(app).into_iter();
                    of.map(move |h| (h, output.clone()))
                })
                .collect(),
            gains: Vec::new(),
        }
    }

    fn reply(&self) -> RoutesReply {
        let apps = self.apps.iter().map(|(app, output)| AppOutput {
            app: app.clone(),
            output: output.clone(),
        });
        RoutesReply {
            call_output: self.call_output.clone(),
            call_input: self.call_input.clone(),
            apps: apps.collect(),
        }
    }

    /// Notes the devices of calls; one that is not there is refused.
    pub fn set_call(
        &mut self,
        wish: SetCallDevice,
        outputs: &[Output],
        inputs: &[Output],
    ) -> AudioOutcome {
        let bad = |id: &Option<String>, all: &[Output]| {
            id.as_ref().is_some_and(|id| !there(all, id.as_str()))
        };
        // a device chosen before and unplugged now may stay while the other one changes
        let output_new = wish.output != self.call_output;
        let input_new = wish.input != self.call_input;
        if (output_new && bad(&wish.output, outputs)) || (input_new && bad(&wish.input, inputs)) {
            return AudioOutcome::Invalid;
        }
        (self.call_output, self.call_input) = (wish.output, wish.input);
        AudioOutcome::Done
    }

    /// Notes the output of an app (`None`: the output in use).
    pub fn set_app(&mut self, wish: SetAppOutput, outputs: &[Output]) -> AudioOutcome {
        let known = self.apps.iter().any(|(a, _)| *a == wish.app);
        let bad_id = wish.app.is_empty() || wish.app.len() > MAX_APP_ID;
        let full = !known && self.apps.len() >= MAX_APP_OUTPUTS;
        let missing = wish.output.as_ref().is_some_and(|o| !there(outputs, o));
        if bad_id || missing || (full && wish.output.is_some()) {
            return AudioOutcome::Invalid;
        }
        self.apps.retain(|(a, _)| *a != wish.app);
        if let Some(output) = wish.output {
            self.apps.push((wish.app, output));
            self.apps.sort();
        }
        AudioOutcome::Done
    }
}

impl Kept {
    /// The choice kept in `file` (missing or damaged: none).
    pub fn load(file: PathBuf) -> Kept {
        Kept {
            chosen: store::load(&file).unwrap_or_default(),
            file,
            told: None,
        }
    }

    /// The routes to tell the engine, when they changed.
    pub(crate) fn due(&mut self, now: EngineRoutes) -> Option<EngineRoutes> {
        if self.told.as_ref() == Some(&now) {
            return None;
        }
        self.told = Some(now.clone());
        Some(now)
    }

    /// What the person chose.
    pub fn chosen(&self) -> &Chosen {
        &self.chosen
    }
}

impl AudioService {
    /// Answers `audio.routes` and its changes; any other request comes back.
    pub(crate) fn routes_request(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        let method = request.method();
        if method == Routes::METHOD {
            let reply = self.routes.chosen.reply();
            let _ = request.respond::<Routes>(|_| Ok(reply));
            return None;
        }
        let (outputs, inputs) = (self.output_list(), self.input_list());
        let chosen = &mut self.routes.chosen;
        let outcome = if method == SetCallDevice::METHOD {
            let wish = request.decode::<SetCallDevice>();
            wish.map(|w| chosen.set_call(w, &outputs, &inputs))
        } else if method == SetAppOutput::METHOD {
            let wish = request.decode::<SetAppOutput>();
            wish.map(|w| chosen.set_app(w, &outputs))
        } else {
            return Some(request);
        };
        let Ok(outcome) = outcome else {
            let _ = request.fail(ErrorCode::BadPayload);
            return None;
        };
        if outcome == AudioOutcome::Done {
            // kept before it is confirmed
            if store::save(&self.routes.file, &self.routes.chosen).is_err() {
                bus.log(Record::new(Level::Warn, "audiod.not_saved"));
            }
            self.send_routes();
        }
        let _ = request.reply(&AudioReply { outcome });
        None
    }

    /// Tells the engine what of the choice holds now, when that changed: a card came or went,
    /// another output is in use, an app has a new user id, a volume was turned.
    pub(crate) fn send_routes(&mut self) {
        let (outputs, inputs) = (self.output_list(), self.input_list());
        let gains = self.other_gains(&outputs);
        let Some(sound) = self.sound.as_mut() else {
            return;
        };
        let mut now = self
            .routes
            .chosen
            .now(&outputs, &inputs, |app| sound.holders_of(app));
        now.gains = gains;
        if let Some(routes) = self.routes.due(now) {
            sound.set_routes(routes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn devices(ids: &[&str], active: &str) -> Vec<Output> {
        let one = |id: &&str| Output {
            id: (*id).to_owned(),
            name: (*id).to_owned(),
            active: *id == active,
        };
        ids.iter().map(one).collect()
    }

    fn holder(app: &str) -> Vec<Holder> {
        vec![Holder::App(app.to_owned())]
    }

    fn wish(output: Option<&str>, input: Option<&str>) -> SetCallDevice {
        SetCallDevice {
            output: output.map(str::to_owned),
            input: input.map(str::to_owned),
        }
    }

    #[test]
    fn a_headset_for_calls_brings_its_microphone_unless_another_is_chosen() {
        let outputs = devices(&["card0", "usb0"], "card0");
        let inputs = devices(&["card0", "usb0", "mic1"], "mic1");
        let mut c = Chosen::default();
        assert_eq!(c.now(&outputs, &inputs, holder), EngineRoutes::default());
        assert_eq!(
            c.set_call(wish(Some("usb0"), None), &outputs, &inputs),
            AudioOutcome::Done
        );
        let now = c.now(&outputs, &inputs, holder);
        assert_eq!(now.call.as_deref(), Some("usb0"));
        assert_eq!(now.call_mic.as_deref(), Some("usb0"));
        // an output without a microphone (a screen): calls hear the one in use
        let no_mic = devices(&["card0", "mic1"], "mic1");
        assert_eq!(c.now(&outputs, &no_mic, holder).call_mic, None);
        assert_eq!(
            c.set_call(wish(Some("usb0"), Some("card0")), &outputs, &inputs),
            AudioOutcome::Done
        );
        let now = c.now(&outputs, &inputs, holder);
        assert_eq!(now.call_mic.as_deref(), Some("card0"));
        // the ones in use need no route
        let used = devices(&["card0", "usb0"], "usb0");
        let mic = devices(&["card0", "usb0"], "card0");
        assert_eq!(c.now(&used, &mic, holder), EngineRoutes::default());
    }

    #[test]
    fn an_unplugged_device_makes_no_route_and_keeps_its_place() {
        let both = devices(&["card0", "usb0"], "card0");
        let one = devices(&["card0"], "card0");
        let mut c = Chosen::default();
        assert_eq!(
            c.set_call(wish(Some("usb0"), None), &both, &both),
            AudioOutcome::Done
        );
        let app = |output: Option<&str>| SetAppOutput {
            app: "browser".into(),
            output: output.map(str::to_owned),
        };
        assert_eq!(c.set_app(app(Some("usb0")), &both), AudioOutcome::Done);
        assert_eq!(c.now(&one, &one, holder), EngineRoutes::default());
        assert_eq!(c.reply().call_output.as_deref(), Some("usb0"));
        // it may stay while the microphone changes, but is not chosen anew while it is gone
        assert_eq!(
            c.set_call(wish(Some("usb0"), Some("card0")), &one, &one),
            AudioOutcome::Done
        );
        assert_eq!(
            Chosen::default().set_call(wish(Some("usb0"), None), &one, &one),
            AudioOutcome::Invalid
        );
        assert_eq!(c.set_app(app(Some("usb9")), &both), AudioOutcome::Invalid);
        // plugged in again both hold
        let now = c.now(&both, &both, holder);
        assert_eq!(
            now.apps,
            [(holder("browser")[0].clone(), "usb0".to_owned())]
        );
        assert_eq!(c.set_app(app(None), &one), AudioOutcome::Done);
        assert!(c.reply().apps.is_empty());
    }

    #[test]
    fn the_choice_survives_a_restart_and_is_told_once() {
        let dir = std::env::temp_dir().join(format!("audiod-routes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("audio-routes");
        let both = devices(&["card0", "usb0"], "card0");
        let mut kept = Kept::load(file.clone());
        assert_eq!(kept.chosen(), &Chosen::default());
        kept.chosen.set_call(wish(Some("usb0"), None), &both, &both);
        store::save(&kept.file, &kept.chosen).unwrap();
        let mut again = Kept::load(file);
        assert_eq!(again.chosen().call_output.as_deref(), Some("usb0"));
        let now = again.chosen().now(&both, &both, holder);
        assert!(again.due(now.clone()).is_some());
        assert!(again.due(now).is_none(), "told already");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
