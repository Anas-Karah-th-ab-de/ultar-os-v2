//! Clicks of the About page: copying the device code or the IMEI (docs/archiv/DEVICE-IDENTITY.md §12).

use super::{Ctl, Outcome};
use crate::action::Act;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::AboutCopy | Act::AboutCopyImei)
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    match (act, kind) {
        (Act::AboutCopy, ActionKind::Activated) => {
            let code = c.state.more.identity.code.clone();
            copy(c, code, "app.settings.about.code.copied")
        }
        (Act::AboutCopyImei, ActionKind::Activated) => {
            let imei = c.state.more.identity.imei.clone();
            copy(c, imei, "app.settings.about.imei.copied")
        }
        _ => Outcome::default(),
    }
}

fn copy(c: &mut Ctl<'_>, text: Option<String>, done: &'static str) -> Outcome {
    match text.map(|text| c.ports.clipboard.copy(&text)) {
        Some(Ok(())) => Outcome::toast(Tone::Success, done),
        Some(Err(e)) => Outcome::error(&e),
        None => Outcome::default(),
    }
}
