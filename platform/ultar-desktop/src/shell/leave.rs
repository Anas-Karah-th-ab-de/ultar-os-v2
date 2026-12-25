//! Signing out and switching users (`docs/archiv/architecture/adr-personen.md`, OFFEN-PLAN 1.6): one
//! person at a time, so the apps of whoever leaves end. The shell names the open ones and asks
//! first; with none open it happens at once. The session service locks the screen, gives every
//! app its time to save and lets the next person sign in.

use super::{Effect, Outcome, Shell};
use crate::model::services::Call;
use crate::model::state::Leaving;
use crate::model::{Desktop, Open};
use crate::view::Target;
use ultar_ui::event::ActionKind;
use ultar_ui::icon::IconId;
use ultar_ui::widgets::Label;

/// The apps that show a window, each once: icon and name.
pub fn open_apps(d: &Desktop) -> Vec<(IconId, Label)> {
    let tiles = d.bar_apps();
    let open = tiles.iter().filter(|t| !t.windows.is_empty());
    open.map(|t| (t.app.icon, t.app.label())).collect()
}

fn leaves(s: &mut Shell, how: Leaving) -> Outcome {
    s.d.open = Open::None;
    Outcome::effect_and_close(Effect::Service(match how {
        Leaving::SignOut => Call::SignOut,
        Leaving::SwitchUser => Call::SwitchUser,
    }))
}

/// "Sign out" or "Switch user" was chosen.
pub(super) fn asked(s: &mut Shell, how: Leaving) -> Outcome {
    if open_apps(&s.d).is_empty() {
        return leaves(s, how);
    }
    s.d.open = Open::Leave(how);
    Outcome::surfaces()
}

/// The answer to the question.
pub(super) fn on_popup(s: &mut Shell, target: &Target, kind: &ActionKind) -> Option<Outcome> {
    let Open::Leave(how) = s.d.open else {
        return None;
    };
    match (target, kind) {
        (Target::LeaveConfirm, ActionKind::Activated) => Some(leaves(s, how)),
        (Target::LeaveCancel, ActionKind::Activated) => Some(s.close()),
        _ => None,
    }
}
