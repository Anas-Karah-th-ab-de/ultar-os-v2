//! Clicks of the section "Set up the helper" on Settings › Assistant: install a pack, remove
//! an installed one (`model.remove`; the service asks an administrator), look at the drives
//! again.

use super::{Ctl, Outcome};
use crate::action::Act;
use crate::service::{PortResult, Ports};
use crate::state::State;
use ultar_bus::messages::model::Pack;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Reads the state (`None`: no model-pack service on this device).
pub fn load(state: &mut State, ports: &mut Ports) {
    state.status.models = ports.assistant.models.state().ok();
}

/// `true` for the actions of this section.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::ModelInstall(_) | Act::ModelScan | Act::ModelRemove(_)
    )
}

/// The packs in the order the section shows them.
pub fn shown(state: &State) -> Vec<Pack> {
    state
        .status
        .models
        .as_ref()
        .map(|m| m.packs.clone())
        .unwrap_or_default()
}

fn done(c: &mut Ctl<'_>, result: PortResult<()>, said: &str) -> Outcome {
    load(c.state, c.ports);
    let toast = match result {
        Ok(()) => (Tone::Success, ultar_bus::Text::key(said)),
        Err(e) => (Tone::Danger, e.text()),
    };
    Outcome {
        rebuild: true,
        toast: Some(toast),
        ..Outcome::default()
    }
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    let lang = c.ui.env().lang;
    match (act, kind) {
        (Act::ModelInstall(i), ActionKind::Activated) => match shown(c.state).get(i) {
            Some(pack) => {
                let result = c.ports.assistant.models.install(&pack.id, lang);
                done(c, result, "app.settings.models.asked")
            }
            None => Outcome::default(),
        },
        (Act::ModelRemove(i), ActionKind::Activated) => match shown(c.state).get(i) {
            Some(pack) if pack.installed => {
                let result = c.ports.assistant.models.remove(&pack.id, lang);
                done(c, result, "app.settings.models.remove.asked")
            }
            _ => Outcome::default(),
        },
        (Act::ModelScan, ActionKind::Activated) => {
            let result = c.ports.assistant.models.scan();
            done(c, result, "app.settings.models.scanned")
        }
        _ => Outcome::default(),
    }
}
