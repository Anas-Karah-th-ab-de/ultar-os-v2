//! Clicks of the Network page: "ask for an address again", airplane mode, and a fixed IPv4
//! address (or back to DHCP) on trial (plan UI-UMBAU R6): the network service sets it at
//! once and takes it back after 15 s unless "Keep" is pressed (`net.try_ipv4`,
//! `net.keep_ipv4`, `net.revert_ipv4`); the page shows that it waits, and says so when the
//! service took it back. The form is checked field by field (the rules of `ultar-netui`)
//! before anything is sent.

use super::{ask, close, Ctl, Outcome};
use crate::action::Act;
use crate::areas::StatusKind;
use crate::service::connect::NetCall;
use crate::service::{PortResult, Ports};
use crate::state::{DialogPurpose, State};
use ultar_bus::messages::net::{Ipv4Config, NetLink};
use ultar_bus::Text;
use ultar_netui::ipv4::IPV4_FIELDS;
use ultar_netui::{static_config, Ipv4Form, Ipv4Problem};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::{Label, Tone};

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::NetRenew(_)
            | Act::NetAirplane
            | Act::NetIpv4(_)
            | Act::NetDhcp(_)
            | Act::NetKeep
            | Act::NetRevert
    )
}

/// Reads which address waits for "keep" (the Network page and its look every second).
pub fn load_trial(state: &mut State, ports: &mut Ports) {
    state.status.lines.trial = ports.status.ipv4_trial().ok();
}

/// While the Network page is open: the service took an address back that was not kept –
/// the page is drawn again and says so.
pub fn poll_trial(state: &mut State, ports: &mut Ports) -> Option<Outcome> {
    if state.page() != crate::areas::PageKind::Status(StatusKind::Network) {
        return None;
    }
    let waited = state.status.lines.trial_of().is_some();
    load_trial(state, ports);
    let lines = &state.status.lines;
    let back = waited && lines.trial_of().is_none() && lines.trial.as_ref()?.reverted;
    back.then(|| Outcome {
        rebuild: true,
        toast: Some((Tone::Warning, Text::key("app.settings.net.trial.reverted"))),
        ..Outcome::default()
    })
}

fn link(state: &State, n: usize) -> Option<NetLink> {
    state.status.net.as_ref()?.ethernet.get(n).cloned()
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Toggled};
    let call = match (act, kind) {
        (Act::NetRenew(n), Activated) => return renew(c, n),
        (Act::NetAirplane, Toggled(on)) => NetCall::Airplane(on),
        (Act::NetIpv4(n), Activated) if link(c.state, n).is_some() => {
            return ask(c.state, DialogPurpose::NetIpv4(n))
        }
        (Act::NetDhcp(n), Activated) => match link(c.state, n) {
            Some(l) => NetCall::TryIpv4(l.name, Ipv4Config::Dhcp),
            None => return Outcome::default(),
        },
        (Act::NetKeep | Act::NetRevert, Activated) => {
            let Some(name) = c.state.status.lines.trial_of().map(str::to_owned) else {
                return Outcome::default();
            };
            if act == Act::NetKeep {
                NetCall::KeepIpv4(name)
            } else {
                NetCall::RevertIpv4(name)
            }
        }
        _ => return Outcome::default(),
    };
    let result = c.ports.status.change_net(call);
    changed(c, result)
}

/// Reads the page again after a change; a refusal is said in a notice.
fn changed(c: &mut Ctl<'_>, result: PortResult<()>) -> Outcome {
    super::load_status(c.state, c.ports, StatusKind::Network);
    load_trial(c.state, c.ports);
    Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}

/// "Ask for an address again" of wired interface `n`.
fn renew(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let Some(name) = link(c.state, n).map(|l| l.name) else {
        return Outcome::default();
    };
    let result = c.ports.status.change_net(NetCall::Renew(name));
    super::load_status(c.state, c.ports, StatusKind::Network);
    Outcome {
        rebuild: true,
        toast: Some(match result {
            Ok(()) => (Tone::Success, Text::key("app.settings.net.renew.done")),
            Err(e) => (Tone::Danger, e.text()),
        }),
        ..Outcome::default()
    }
}

/// Catalog key of what is wrong at a field.
pub fn problem_key(p: Ipv4Problem) -> &'static str {
    match p {
        Ipv4Problem::Missing => "app.settings.net.ipv4.missing",
        Ipv4Problem::Malformed => "app.settings.net.ipv4.malformed",
        Ipv4Problem::NotUsable => "app.settings.net.ipv4.not_usable",
        Ipv4Problem::OtherNetwork => "app.settings.net.ipv4.other_network",
    }
}

/// The fixed-address dialog of interface `n`: Cancel closes it; Save checks every field
/// (the reason at each wrong one, the typed text stays) and sends the address on trial.
pub fn ipv4_dialog(c: &mut Ctl<'_>, n: usize, act: Act, kind: ActionKind) -> Outcome {
    if act == Act::DialogCancel || kind == ActionKind::Closed {
        return close(c.state);
    }
    let Some(l) = link(c.state, n) else {
        return close(c.state);
    };
    let mut form = Ipv4Form::default();
    let fields = c.view.dialog_fields.clone();
    for (text, f) in form.texts.iter_mut().zip(&fields) {
        *text = c.ui.text(*f).unwrap_or_default().to_owned();
        let _ = c.ui.set_error(*f, None);
    }
    let config = match static_config(&form) {
        Ok(config) => config,
        Err(problems) => {
            for (field, problem) in problems {
                let at = IPV4_FIELDS.iter().position(|x| *x == field);
                if let Some(f) = at.and_then(|i| fields.get(i)) {
                    let _ = c.ui.set_error(*f, Some(Label::key(problem_key(problem))));
                }
            }
            return Outcome::default();
        }
    };
    let result = c.ports.status.change_net(NetCall::TryIpv4(l.name, config));
    c.state.dialog = None;
    Outcome {
        dialog: true,
        ..changed(c, result)
    }
}
