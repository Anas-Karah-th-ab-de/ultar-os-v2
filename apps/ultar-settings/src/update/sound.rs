//! Clicks of the Sound page: the output, the volume, mute, the microphone and the volume of
//! each app that plays - each one call of the sound service (`audio.set_output`,
//! `set_volume`, `set_mute`, `set_input`, `set_app_volume`). While the page is open it
//! watches the microphone's level (`audio.watch_level`) and draws it in place.

use super::{Ctl, Outcome};
use crate::action::Act;
use crate::areas::StatusKind;
use crate::service::connect::AudioCall;
use crate::service::{PortResult, Ports};
use crate::state::lines::SoundView;
use crate::state::State;
use crate::view::sound_routes::{app_ids, picked};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Reads the outputs, the microphones and the apps that play (`None` each: the service does
/// not list them).
pub fn load(state: &mut State, ports: &mut Ports) {
    let sound = &mut state.status.sound;
    let outputs = ports.status.sound_outputs().ok();
    sound.output_automatic = outputs.as_ref().is_some_and(|r| r.automatic);
    sound.outputs = outputs.map(|r| r.outputs);
    sound.inputs = ports.status.microphones().ok();
    sound.apps = ports.status.app_streams().ok();
    sound.routes = ports.status.sound_routes().ok();
}

/// The devices plugged in or pulled out and the apps that began or stopped playing while the
/// page is open (what the service does not answer now stays as it was).
pub fn follow(state: &mut State, ports: &mut Ports) {
    let sound = &mut state.status.sound;
    if let Ok(reply) = ports.status.sound_outputs() {
        sound.output_automatic = reply.automatic;
        sound.outputs = Some(reply.outputs);
    }
    if let Ok(inputs) = ports.status.microphones() {
        sound.inputs = Some(inputs);
    }
    if let Ok(routes) = ports.status.sound_routes() {
        sound.routes = Some(routes);
    }
    if let Ok(apps) = ports.status.app_streams() {
        sound.apps = Some(apps);
    }
}

/// The device chosen for calls or for an app: entry `i` of its list.
fn route(sound: &SoundView, act: Act, i: usize) -> Option<AudioCall> {
    let routes = sound.routes.clone().unwrap_or_default();
    let outputs = sound.outputs.as_deref().unwrap_or_default();
    let inputs = sound.inputs.as_ref();
    let inputs = inputs.map_or(&[][..], |r| r.inputs.as_slice());
    Some(match act {
        Act::SoundCallOutput => {
            let output = picked(outputs, routes.call_output.as_deref(), i);
            AudioCall::CallDevice(output, routes.call_input)
        }
        Act::SoundCallInput => {
            let input = picked(inputs, routes.call_input.as_deref(), i);
            AudioCall::CallDevice(routes.call_output, input)
        }
        Act::SoundAppOutput(n) => {
            let app = app_ids(sound).get(n)?.clone();
            let given = routes.apps.iter().find(|a| a.app == app);
            let output = picked(outputs, given.map(|a| a.output.as_str()), i);
            AudioCall::AppOutput(app, output)
        }
        _ => return None,
    })
}

/// The level on the Sound page (watched while it is open, in place); elsewhere the watch ends.
pub fn poll_level(c: &mut Ctl<'_>) {
    let open = c.state.page() == crate::areas::PageKind::Status(StatusKind::Sound);
    let level = c.ports.status.level(open);
    if let (Some(meter), true) = (c.view.node(Act::SoundLevel), open) {
        let _ =
            c.ui.set_progress(meter, Some(f32::from(level.unwrap_or(0)) / 100.0));
    }
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::SoundOutput
            | Act::SoundVolume
            | Act::SoundMute
            | Act::SoundInput
            | Act::SoundApp(_)
            | Act::SoundCallOutput
            | Act::SoundCallInput
            | Act::SoundAppOutput(_)
    )
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    use ActionKind::{Selected, Toggled, ValueChanged};
    let sound = &c.state.status.sound;
    let (outputs, mics) = (sound.outputs.as_ref(), sound.inputs.as_ref());
    let call = match (act, kind) {
        (Act::SoundOutput, Selected(0)) => AudioCall::Output(String::new()),
        (Act::SoundOutput, Selected(i)) => match outputs.and_then(|o| o.get(i - 1)) {
            Some(o) => AudioCall::Output(o.id.clone()),
            None => return Outcome::default(),
        },
        (Act::SoundInput, Selected(0)) => AudioCall::Input(String::new()),
        (Act::SoundInput, Selected(i)) => match mics.and_then(|r| r.inputs.get(i - 1)) {
            Some(o) => AudioCall::Input(o.id.clone()),
            None => return Outcome::default(),
        },
        (Act::SoundVolume, ValueChanged(v)) => {
            let percent = v.round().clamp(0.0, 100.0) as u8;
            return in_place(c, AudioCall::Volume(percent));
        }
        (Act::SoundMute, Toggled(on)) => return in_place(c, AudioCall::Mute(on)),
        (Act::SoundApp(n), ValueChanged(v)) => match sound.apps.as_ref().and_then(|a| a.get(n)) {
            Some(a) => {
                let (app, percent) = (a.app.clone(), v.round().clamp(0.0, 100.0) as u8);
                return in_place(c, AudioCall::AppVolume(app, percent));
            }
            None => return Outcome::default(),
        },
        (_, Selected(i)) => match route(sound, act, i) {
            Some(call) => call,
            None => return Outcome::default(),
        },
        _ => return Outcome::default(),
    };
    let result = c.ports.status.change_audio(call);
    super::load_status(c.state, c.ports, StatusKind::Sound);
    load(c.state, c.ports);
    done(result, true)
}

/// Volume and mute change in place (the slider keeps the pointer, the switch its focus);
/// the state follows so the next look at the service finds nothing new.
fn in_place(c: &mut Ctl<'_>, call: AudioCall) -> Outcome {
    let result = c.ports.status.change_audio(call.clone());
    if let (Ok(()), AudioCall::AppVolume(app, p)) = (&result, &call) {
        for a in c.state.status.sound.apps.iter_mut().flatten() {
            if a.app == *app {
                a.percent = *p;
            }
        }
    }
    if result.is_ok() {
        if let Some(a) = c.state.status.audio.as_mut() {
            match &call {
                AudioCall::Volume(p) => a.volume_percent = *p,
                AudioCall::Mute(on) => a.muted = *on,
                _ => {}
            }
        }
    }
    let failed = result.is_err();
    if failed {
        super::load_status(c.state, c.ports, StatusKind::Sound);
    }
    done(result, failed)
}

fn done(result: PortResult<()>, rebuild: bool) -> Outcome {
    Outcome {
        rebuild,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}
