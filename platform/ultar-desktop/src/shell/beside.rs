//! The free half beside a docked window (`windows.snap_suggest`, OFFEN-PLAN 11.12, draft board
//! *WindowBeside*): the person docked a window to one half, and in the middle of the other one
//! stand the windows that could fill it. The chosen one does; Escape or a click elsewhere
//! leaves the half free.

use super::{Effect, Outcome, Shell};
use crate::model::beside::{candidates, Half};
use crate::model::Open;
use crate::view::Target;
use ultar_ui::event::ActionKind;

/// The compositor says that a half is free. Without another window there is nothing to ask.
pub(super) fn free(s: &mut Shell, half: Half) -> Outcome {
    if candidates(&s.d, half.beside).is_empty() {
        return Outcome::none();
    }
    s.d.open = Open::Beside(half);
    Outcome::surfaces()
}

/// A window was chosen.
pub(super) fn on_popup(s: &mut Shell, target: &Target, kind: &ActionKind) -> Option<Outcome> {
    match (s.d.open, target, kind) {
        (Open::Beside(half), Target::Window(id), ActionKind::Activated) => {
            s.d.open = Open::None;
            Some(Outcome::effect_and_close(Effect::Beside(*id, half.beside)))
        }
        _ => None,
    }
}
