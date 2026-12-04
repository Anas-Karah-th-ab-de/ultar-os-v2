//! Clicks of the Sound page: the output, the volume, mute and the microphone - each one call
//! of the sound service (`audio.set_output`, `set_volume`, `set_mute`, `set_input`).

use super::{Ctl, Outcome};
use crate::action::Act;
use crate::areas::StatusKind;
use crate::service::connect::{AudioCall, ConnectPort};
use crate::service::{PortResult, Ports};
use crate::state::State;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Reads the outputs and the microphones (`None` each: the service does not list them).
pub fn load(state: &mut State, ports: &mut Ports) {
    state.status.sound_devices = (
        ports.status.devices(false).ok(),
        ports.status.devices(true).ok(),
    );
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::SoundOutput | Act::SoundVolume | Act::SoundMute | Act::SoundInput
    )
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    use ActionKind::{Selected, Toggled, ValueChanged};
    let devices = &c.state.status.sound_devices;
    let call = match (act, kind) {
        (Act::SoundOutput, Selected(i)) => match devices.0.as_ref().and_then(|o| o.get(i)) {
            Some(o) => AudioCall::Output(o.id.clone()),
            None => return Outcome::default(),
        },
        (Act::SoundInput, Selected(0)) => AudioCall::Input(String::new()),
        (Act::SoundInput, Selected(i)) => match devices.1.as_ref().and_then(|o| o.get(i - 1)) {
            Some(o) => AudioCall::Input(o.id.clone()),
            None => return Outcome::default(),
        },
        (Act::SoundVolume, ValueChanged(v)) => {
            let percent = v.round().clamp(0.0, 100.0) as u8;
            return in_place(c, AudioCall::Volume(percent));
        }
        (Act::SoundMute, Toggled(on)) => return in_place(c, AudioCall::Mute(on)),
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
    if result.is_ok() {
        if let Some(a) = c.state.status.audio.as_mut() {
            match call {
                AudioCall::Volume(p) => a.volume_percent = p,
                AudioCall::Mute(on) => a.muted = on,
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
