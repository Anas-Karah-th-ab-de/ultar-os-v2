//! Clicks of the Wi-Fi page and its password dialog, and "ask for an address again" of the
//! Network page. What a click on a network does, the password step and what the answer of
//! `net.join` means come from the Wi-Fi model shared with the desktop (`ultar-netui`); the
//! typed password goes from the dialog's field into the one `net.join` call and is never
//! kept in the state or written to the log.

use super::{ask, close, Ctl, Outcome};
use crate::action::Act;
use crate::areas::StatusKind;
use crate::service::connect::{ConnectPort, NetCall};
use crate::service::{PortError, PortResult, Ports};
use crate::state::{DialogPurpose, State};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::JoinOutcome;
use ultar_bus::Text;
use ultar_netui::{Joined, NetworkClick, WifiPage};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::{Label, Tone};

/// Reads the saved networks (they stay as they were when the service does not answer).
pub fn load_known(state: &mut State, ports: &mut Ports) {
    if let Ok(known) = ports.status.known() {
        state.status.wifi.set_known(known);
    }
}

/// After `net.state` was read: while the page has no list and the radio can list, starts
/// the search or takes its answer (the page shows that it searches until then; a failed
/// answer counts as "none around": the page offers to search again).
pub fn follow(state: &mut State, ports: &mut Ports) {
    let st = &mut state.status;
    if ultar_netui::wifi_page(st.net.as_ref(), &st.wifi) != WifiPage::Loading {
        return;
    }
    let networks = match ports.status.networks() {
        Ok(None) => return,
        Ok(Some(list)) => list,
        Err(_) => Vec::new(),
    };
    st.wifi.set_networks(networks);
    load_known(state, ports);
}

/// Reads everything again after a change: the state, a fresh list, the saved networks.
fn reload(state: &mut State, ports: &mut Ports) {
    state.status.wifi.networks = None;
    super::load_status(state, ports, StatusKind::Wifi);
    load_known(state, ports);
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::WifiRadio
            | Act::WifiDisconnect
            | Act::WifiJoin(_)
            | Act::WifiForget(_)
            | Act::WifiRescan
            | Act::WifiWired
            | Act::WifiRemember
            | Act::NetRenew(_)
    )
}

fn changed(c: &mut Ctl<'_>, result: PortResult<()>) -> Outcome {
    reload(c.state, c.ports);
    Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Toggled};
    match (act, kind) {
        (Act::WifiRadio, Toggled(on)) => {
            let result = c.ports.status.change_net(NetCall::SetWifi(on));
            changed(c, result)
        }
        (Act::WifiDisconnect, Activated) => {
            let result = c.ports.status.change_net(NetCall::Disconnect);
            changed(c, result)
        }
        (Act::WifiForget(n), Activated) => match c.state.status.wifi.known.get(n).cloned() {
            Some(ssid) => {
                let result = c.ports.status.change_net(NetCall::Forget(ssid));
                changed(c, result)
            }
            None => Outcome::default(),
        },
        (Act::WifiRescan, Activated) => changed(c, Ok(())),
        (Act::WifiJoin(n), Activated) => network(c, n),
        (Act::WifiWired, Activated) => match crate::areas::index_of("network") {
            Some(area) => super::open_area(c.state, c.ports, area),
            None => Outcome::default(),
        },
        (Act::WifiRemember, Toggled(on)) => {
            c.state.status.wifi.set_remember(on);
            Outcome::default()
        }
        (Act::NetRenew(n), Activated) => renew(c, n),
        _ => Outcome::default(),
    }
}

/// "Connect" of network `n` below the connected one: join an open or saved one at once,
/// ask for the password of another.
fn network(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let wifi = &c.state.status.wifi;
    let Some(ssid) = wifi.others().get(n).map(|n| n.ssid.clone()) else {
        return Outcome::default();
    };
    match wifi.click(&ssid) {
        NetworkClick::Join(ssid) => {
            let answer = c.ports.status.join(&ssid, None, true);
            joined(c, &ssid, answer)
        }
        NetworkClick::AskPassword(ssid, security) => {
            c.state.status.wifi.ask_password(&ssid, security);
            ask(c.state, DialogPurpose::WifiJoin)
        }
        NetworkClick::Disconnect => {
            let result = c.ports.status.change_net(NetCall::Disconnect);
            changed(c, result)
        }
        NetworkClick::Nothing => Outcome::default(),
    }
}

/// The password dialog: Cancel closes it; Connect (or Enter in the field) joins with the
/// typed password.
pub fn dialog(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if act == Act::DialogCancel || kind == ActionKind::Closed {
        c.state.status.wifi.cancel_join();
        return close(c.state);
    }
    let field = c.view.dialog_fields.first().copied();
    let typed = field
        .and_then(|f| c.ui.text(f).ok())
        .map(str::to_owned)
        .unwrap_or_default();
    let secret = Secret::new(typed);
    let Some((ssid, remember)) = c.state.status.wifi.begin_join(!secret.is_empty()) else {
        if let Some(f) = field {
            let _ =
                c.ui.set_error(f, Some(Label::key("app.settings.wifi.join.empty")));
        }
        return Outcome::default();
    };
    let answer = c.ports.status.join(&ssid, Some(secret), remember);
    joined(c, &ssid, answer)
}

/// What the answer of `net.join` changes: connected - the dialog closes and the page shows
/// the network on top; failed - the reason at the field, the typed text stays, the button
/// says "type again" when the password was the cause; a saved network whose password no
/// longer fits - the dialog opens.
fn joined(c: &mut Ctl<'_>, ssid: &str, answer: PortResult<JoinOutcome>) -> Outcome {
    let port_error = answer.as_ref().err().map(PortError::text);
    match c.state.status.wifi.joined(ssid, answer.ok()) {
        Joined::Connected => {
            reload(c.state, c.ports);
            let dialog = c.state.dialog.is_some();
            c.state.dialog = None;
            Outcome {
                rebuild: true,
                dialog,
                ..Outcome::default()
            }
        }
        Joined::Failed => {
            show_failure(c, port_error);
            Outcome::default()
        }
        Joined::AskPassword => ask(c.state, DialogPurpose::WifiJoin),
        Joined::Unexpected => {
            let text = port_error.unwrap_or_else(|| Text::key("app.settings.wifi.join.failed"));
            Outcome {
                toast: Some((Tone::Danger, text)),
                ..Outcome::default()
            }
        }
    }
}

/// The reason at the password field (in place: the typed text stays) and the button's words.
fn show_failure(c: &mut Ctl<'_>, port_error: Option<Text>) {
    let Some(j) = c.state.status.wifi.joining.clone() else {
        return;
    };
    let reason = match (port_error, j.failed) {
        (Some(text), _) => crate::i18n::label(&text, c.ui.translator()),
        (None, Some(outcome)) => Label::key(crate::view::wifi::join_error_key(outcome)),
        (None, None) => return,
    };
    if let Some(f) = c.view.dialog_fields.first().copied() {
        let _ = c.ui.set_error(f, Some(reason));
        let _ = c.ui.focus(f);
    }
    if let (true, Some(ok)) = (j.type_again(), c.view.node(Act::DialogOk)) {
        let _ =
            c.ui.set_label(ok, Label::key("app.settings.wifi.join.again"));
    }
}

/// "Ask for an address again" of wired interface `n`.
fn renew(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let net = c.state.status.net.as_ref();
    let Some(name) = net.and_then(|s| s.ethernet.get(n)).map(|l| l.name.clone()) else {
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
