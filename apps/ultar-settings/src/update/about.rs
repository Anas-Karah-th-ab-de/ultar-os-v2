//! Clicks of the About page: copying the device code (docs/DEVICE-IDENTITY.md §12).

use super::{Ctl, Outcome};
use crate::action::Act;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    act == Act::AboutCopy
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    match (act, kind) {
        (Act::AboutCopy, ActionKind::Activated) => copy(c),
        _ => Outcome::default(),
    }
}

fn copy(c: &mut Ctl<'_>) -> Outcome {
    let code = c.state.more.identity.code.clone();
    match code.map(|code| c.ports.clipboard.copy(&code)) {
        Some(Ok(())) => Outcome::toast(Tone::Success, "app.settings.about.code.copied"),
        Some(Err(e)) => Outcome::error(&e),
        None => Outcome::default(),
    }
}
