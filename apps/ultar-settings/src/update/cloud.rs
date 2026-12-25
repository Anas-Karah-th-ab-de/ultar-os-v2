//! Clicks of the sections on Settings › Assistant – forget what the helper did, and the
//! cloud model: choose the provider (with
//! its address when it needs one) and the model, enter the key, forget it.

use super::{ask, close, dialog_error, fields, Ctl, Outcome};
use crate::action::Act;
use crate::service::{PortResult, Ports};
use crate::state::{DialogPurpose, State};
use crate::view::cloud_limits::{choices, REQUESTS, TOKENS};
use ultar_bus::messages::llm_cloud::{Configure, Limits};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// The panel the section belongs to.
pub const PANEL: &str = "assistant";

/// Reads the state (`None`: no cloud-model service on this device).
pub fn load(state: &mut State, ports: &mut Ports) {
    state.status.cloud = ports.assistant.cloud.state().ok();
    state.status.helper.brain = ports.assistant.cloud.brain();
    state.status.helper.activity = ports.assistant.cloud.activity();
}

/// `true` for the actions of this section.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::CloudKey
            | Act::CloudClear
            | Act::CloudProvider
            | Act::CloudModel
            | Act::CloudAddress
            | Act::CloudRequests
            | Act::CloudTokens
            | Act::HelperForget
    )
}

fn done(c: &mut Ctl<'_>, result: PortResult<()>) -> Outcome {
    load(c.state, c.ports);
    Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}

/// Another provider: one with a fixed address is chosen at once, one of the person's own
/// choice asks for its address first.
fn provider(c: &mut Ctl<'_>, index: usize) -> Outcome {
    let cloud = c.state.status.cloud.clone().unwrap_or_default();
    let Some(chosen) = cloud.providers.get(index) else {
        return Outcome::default();
    };
    if chosen.id == cloud.provider {
        return Outcome::default();
    }
    if chosen.needs_endpoint {
        return ask(c.state, DialogPurpose::CloudAddress);
    }
    let choice = Configure {
        provider: chosen.id.clone(),
        ..Configure::default()
    };
    let result = c.ports.assistant.cloud.configure(choice);
    done(c, result)
}

fn model(c: &mut Ctl<'_>, index: usize) -> Outcome {
    let cloud = c.state.status.cloud.clone().unwrap_or_default();
    let Some(chosen) = cloud.models.get(index) else {
        return Outcome::default();
    };
    let choice = Configure {
        provider: cloud.provider,
        endpoint: cloud.endpoint,
        model: chosen.id.clone(),
    };
    let result = c.ports.assistant.cloud.configure(choice);
    done(c, result)
}

/// Another limit for the person's own key: choice `index` of the row `act`.
fn limit(c: &mut Ctl<'_>, act: Act, index: usize) -> Outcome {
    let now = c.state.status.cloud.clone().unwrap_or_default().limits;
    let mut limits = now;
    if act == Act::CloudRequests {
        let offered = choices(&REQUESTS, now.day_requests);
        limits.day_requests = offered.get(index).copied().unwrap_or(now.day_requests);
    } else {
        let offered = choices(&TOKENS, now.month_tokens);
        limits.month_tokens = offered.get(index).copied().unwrap_or(now.month_tokens);
    }
    if limits == now {
        return Outcome::default();
    }
    set_limits(c, limits)
}

fn set_limits(c: &mut Ctl<'_>, limits: Limits) -> Outcome {
    let result = c.ports.assistant.cloud.set_limits(limits);
    let saved = result.is_ok();
    let mut out = done(c, result);
    if saved {
        let said = ultar_bus::Text::key("app.settings.cloud.limit.saved");
        out.toast = Some((Tone::Success, said));
    }
    out
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    match (act, kind) {
        (Act::CloudKey, ActionKind::Activated) => ask(c.state, DialogPurpose::CloudKey),
        (Act::CloudClear, ActionKind::Activated) => ask(c.state, DialogPurpose::CloudClear),
        (Act::CloudAddress, ActionKind::Activated) => ask(c.state, DialogPurpose::CloudAddress),
        (Act::HelperForget, ActionKind::Activated) => ask(c.state, DialogPurpose::HelperForget),
        (Act::CloudProvider, ActionKind::Selected(i)) => provider(c, i),
        (Act::CloudModel, ActionKind::Selected(i)) => model(c, i),
        (Act::CloudRequests | Act::CloudTokens, ActionKind::Selected(i)) => limit(c, act, i),
        _ => Outcome::default(),
    }
}

/// The address typed for the provider of the person's own choice.
fn address(c: &mut Ctl<'_>) -> PortResult<()> {
    let endpoint = fields(c).first().map(|f| f.trim().to_owned());
    let cloud = c.state.status.cloud.clone().unwrap_or_default();
    let own = cloud.providers.iter().find(|p| p.needs_endpoint);
    let choice = Configure {
        provider: own.map_or_else(String::new, |p| p.id.clone()),
        endpoint: endpoint.unwrap_or_default(),
        model: String::new(),
    };
    c.ports.assistant.cloud.configure(choice)
}

/// The primary button of one of the section's dialogs.
pub fn dialog_ok(c: &mut Ctl<'_>, purpose: DialogPurpose) -> Outcome {
    let (result, said) = match purpose {
        DialogPurpose::CloudKey => {
            let key = fields(c).first().map(|f| f.trim().to_owned());
            let stored = c
                .ports
                .assistant
                .cloud
                .set_key(key.as_deref().unwrap_or(""));
            (stored, "app.settings.cloud.saved")
        }
        DialogPurpose::CloudAddress => (address(c), "app.settings.cloud.address.saved"),
        DialogPurpose::HelperForget => (
            c.ports.assistant.cloud.clear_activity(),
            "app.settings.helper.forgotten",
        ),
        _ => (
            c.ports.assistant.cloud.clear_key(),
            "app.settings.cloud.cleared",
        ),
    };
    if let Err(e) = result {
        return dialog_error(c.state, e.text());
    }
    close(c.state);
    load(c.state, c.ports);
    Outcome {
        rebuild: true,
        dialog: true,
        toast: Some((Tone::Success, ultar_bus::Text::key(said))),
        ..Outcome::default()
    }
}
