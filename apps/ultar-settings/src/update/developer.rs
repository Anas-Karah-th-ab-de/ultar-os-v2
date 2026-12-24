//! Clicks of Sharing › Developer access (OFFEN-PLAN 7.6a): allow a key, take one back. The
//! service asks an administrator in the system dialog first; the page stays usable meanwhile
//! and shows the list anew once the person decided. The switch itself is the setting
//! `sharing.ssh` (a row of the panel, confirmed by the service as well).

use super::{ask, close, dialog_error, fields, Ctl, Outcome};
use crate::action::Act;
use crate::service::ssh::{looks_like_key, KeyChange};
use crate::service::Ports;
use crate::state::{DialogPurpose, State};
use ultar_bus::Text;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// The settings panel (and area) the page belongs to.
pub const PANEL: &str = "sharing";

/// Reads the switch's state and the keys (`None`: no such service).
pub fn load(state: &mut State, ports: &mut Ports) {
    let view = &mut state.more.developer;
    match ports.system.ssh().keys() {
        Ok((ssh, keys)) => (view.state, view.keys) = (Some(ssh), keys),
        Err(_) => (view.state, view.keys) = (None, Vec::new()),
    }
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::SshAdd | Act::SshRemove(_))
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if kind != ActionKind::Activated || c.state.more.developer.asking.is_some() {
        return Outcome::default();
    }
    match act {
        Act::SshAdd => ask(c.state, DialogPurpose::SshKey),
        Act::SshRemove(n) => match c.state.more.developer.keys.get(n).cloned() {
            Some(key) if !key.fixed => {
                let change = KeyChange::Remove(key.fingerprint);
                begin(c, change, "app.settings.developer.removed")
            }
            _ => Outcome::default(),
        },
        _ => Outcome::default(),
    }
}

/// Hands the change to the service and says that the system dialog waits.
fn begin(c: &mut Ctl<'_>, change: KeyChange, done: &'static str) -> Outcome {
    match c.ports.system.ssh().change(change) {
        Ok(()) => {
            c.state.more.developer.asking = Some(done);
            Outcome::rebuild()
        }
        Err(e) => Outcome::error(&e),
    }
}

/// "Allow" in the dialog: a line that is no public key is said there, with what was typed kept.
pub fn dialog_ok(c: &mut Ctl<'_>) -> Outcome {
    let line = fields(c).first().map(|f| f.trim().to_owned());
    let line = line.unwrap_or_default();
    if !looks_like_key(&line) {
        let bad = Text::key("app.settings.developer.error.bad_key");
        return dialog_error(c.state, bad);
    }
    close(c.state);
    let out = begin(c, KeyChange::Add(line), "app.settings.developer.added");
    Outcome {
        rebuild: true,
        dialog: true,
        ..out
    }
}

/// The answer to the change asked for, once the person decided.
pub fn poll(c: &mut Ctl<'_>) -> Option<Outcome> {
    let done = c.state.more.developer.asking?;
    let answer = c.ports.system.ssh().changed()?;
    c.state.more.developer.asking = None;
    load(c.state, c.ports);
    let toast = match answer {
        Ok(()) => (Tone::Success, Text::key(done)),
        Err(e) => (Tone::Danger, e.text()),
    };
    Some(Outcome {
        rebuild: true,
        toast: Some(toast),
        ..Outcome::default()
    })
}
