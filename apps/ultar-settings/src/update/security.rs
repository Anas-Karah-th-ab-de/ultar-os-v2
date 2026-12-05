//! Privacy & security above its rows (UI plan §3.3, rule R8): the overview of what the
//! system proved – a line is green only when proven, a line that needs the person has its
//! button – and the change history of settingsd with "Take back" (UI plan L6a, S17).

use super::{load_panels, open_area, Ctl, Outcome};
use crate::action::Act;
use crate::service::Ports;
use crate::state::State;
use ultar_bus::messages::security::{SecurityInputs, UpdateHint};
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::settings_history::{Subject, UndoOutcome};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// The page this belongs to (settingsd panel and area id).
pub const PANEL: &str = "privacy";
/// The setting whose "on" lets packages without a signature in.
pub const UNSIGNED: &str = "privacy.allow_unsigned_packages";

/// The updater's last state as the overview needs it (`None`: unknown or working).
pub fn update_hint(progress: Option<&(String, Option<String>)>) -> Option<UpdateHint> {
    let (phase, error) = progress?;
    if error.is_some() {
        return Some(UpdateHint::Failed);
    }
    match phase.as_str() {
        "update.state.idle" => Some(UpdateHint::Current),
        "update.state.reboot_required" => Some(UpdateHint::RestartNeeded),
        "update.state.available" | "update.state.staged" | "update.state.paused" => {
            Some(UpdateHint::Available)
        }
        _ => None,
    }
}

/// Reads the facts, the updater's state and the history.
pub fn load(state: &mut State, ports: &mut Ports) {
    let view = &mut state.more.security;
    view.facts = ports.settings.security().ok();
    view.update = update_hint(ports.update.progress().as_ref());
    match ports.settings.history() {
        Ok(history) => (view.history, view.history_error) = (history, None),
        Err(e) => (view.history, view.history_error) = (Vec::new(), Some(e.text())),
    }
}

/// What the overview is built from: the facts, the setting as settingsd lists it, the
/// updater.
pub fn inputs(state: &State) -> SecurityInputs {
    let unsigned = state
        .panel(PANEL)
        .and_then(|p| p.items.iter().find(|i| i.key == UNSIGNED))
        .and_then(|i| match i.value {
            SettingValue::Flag(on) => Some(on),
            _ => None,
        });
    SecurityInputs {
        facts: state.more.security.facts,
        unsigned_allowed: unsigned,
        update: state.more.security.update,
    }
}

/// `true` for the actions of this part.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::HistoryUndo(_) | Act::ForbidUnsigned | Act::OpenUpdates
    )
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if kind != ActionKind::Activated {
        return Outcome::default();
    }
    match act {
        Act::OpenUpdates => match crate::areas::AREAS.iter().position(|a| a.id == "updates") {
            Some(area) => open_area(c.state, c.ports, area),
            None => Outcome::default(),
        },
        Act::ForbidUnsigned => {
            let result = c.ports.settings.set(UNSIGNED, SettingValue::Flag(false));
            reload(c, result.err().map(|e| e.text()))
        }
        Act::HistoryUndo(n) => {
            let Some(entry) = c.state.more.security.history.get(n).cloned() else {
                return Outcome::default();
            };
            if !crate::view::security::can_undo(&entry) {
                return Outcome::default();
            }
            if let Subject::Permission { app } = &entry.subject {
                // a right is taken back where it is managed, with Settings' own right
                let error = c.ports.system.app_revoke(app, &entry.key).err();
                return reload(c, error.map(|e| e.text()));
            }
            let error = match c.ports.settings.undo(entry.id) {
                Ok(UndoOutcome::Done) => None,
                Ok(UndoOutcome::Stale) => Some(ultar_bus::Text::key("app.settings.history.stale")),
                Ok(UndoOutcome::Unknown) => Some(ultar_bus::Text::key("app.settings.history.gone")),
                Err(e) => Some(e.text()),
            };
            reload(c, error)
        }
        _ => Outcome::default(),
    }
}

/// Reads the rows and this part again; a refusal becomes a message.
fn reload(c: &mut Ctl<'_>, error: Option<ultar_bus::Text>) -> Outcome {
    load_panels(c.state, c.ports);
    load(c.state, c.ports);
    Outcome {
        rebuild: true,
        toast: error.map(|e| (Tone::Danger, e)),
        ..Outcome::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_updaters_phase_becomes_a_hint() {
        let p = |phase: &str, error: Option<&str>| (phase.to_owned(), error.map(str::to_owned));
        assert_eq!(update_hint(None), None);
        assert_eq!(
            update_hint(Some(&p("update.state.idle", None))),
            Some(UpdateHint::Current)
        );
        assert_eq!(
            update_hint(Some(&p("update.state.idle", Some("update.error.x")))),
            Some(UpdateHint::Failed)
        );
        assert_eq!(
            update_hint(Some(&p("update.state.reboot_required", None))),
            Some(UpdateHint::RestartNeeded)
        );
        assert_eq!(update_hint(Some(&p("update.state.checking", None))), None);
    }
}
