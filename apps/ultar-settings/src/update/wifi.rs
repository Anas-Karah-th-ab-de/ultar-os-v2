//! Clicks of the Wi-Fi page and its password dialog. What a click on a network does, the
//! password step and what the answer of `net.join` means come from the Wi-Fi model shared
//! with the desktop (`ultar-netui`); the typed password goes from the dialog's field into the
//! one join call and is never kept in the state or written to the log. A join takes up to
//! half a minute: it runs on its own ([`ConnectPort::begin_join`]), the window stays usable,
//! the Connect button shows that it works, and the answer is taken at the next look
//! ([`poll_join`]).
//!
//! [`ConnectPort::begin_join`]: crate::service::connect::ConnectPort::begin_join

use super::{ask, close, Ctl, Outcome};
use crate::action::Act;
use crate::areas::StatusKind;
use crate::service::connect::{JoinCall, NetCall};
use crate::service::{PortError, PortResult, Ports};
use crate::state::{DialogPurpose, State};
use std::time::Instant;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{JoinOutcome, NetCode};
use ultar_bus::Text;
use ultar_netui::{Joined, NetworkClick, WifiPage, HIDDEN_SECURITY};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::{Label, Tone};

#[path = "wifi_hidden.rs"]
mod hidden;
pub use hidden::hidden_dialog;

/// Reads the saved networks with their choices (they stay as they were when the service does
/// not answer).
pub fn load_known(state: &mut State, ports: &mut Ports) {
    if let Ok(saved) = ports.status.saved() {
        let status = &mut state.status;
        status.wifi.set_saved(saved);
        let rows = status.wifi.known.clone();
        status.lines.forget.show(rows, Instant::now());
    }
}

/// After `net.state` was read: while the page has no list, or wants a new one, and the radio can
/// list, starts the search or takes its answer (the page shows that it searches until then; a
/// failed answer counts as "none around": the page offers to search again).
pub fn follow(state: &mut State, ports: &mut Ports) {
    let st = &mut state.status;
    match ultar_netui::wifi_page(st.net.as_ref(), &st.wifi) {
        WifiPage::Loading => {}
        WifiPage::Ready | WifiPage::Empty if st.wifi.again => {}
        _ => return,
    }
    let networks = match ports.status.networks() {
        Ok(None) => return,
        Ok(Some(list)) => list,
        Err(_) => Vec::new(),
    };
    st.wifi.set_networks(networks);
    load_known(state, ports);
}

/// Reads everything again after a change: the state, the saved networks, a fresh list (the one
/// shown stays until it is there).
pub(super) fn reload(state: &mut State, ports: &mut Ports) {
    load_known(state, ports);
    let net = ports.status.net().ok();
    let connected = net.as_ref().and_then(ultar_netui::connected_name);
    state.status.wifi.ask_again(connected);
    super::load_status(state, ports, StatusKind::Wifi);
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
            | Act::WifiHidden
            | Act::WifiHiddenSecurity
            | Act::WifiAuto(_)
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
    use ActionKind::{Activated, Selected, Toggled};
    match (act, kind) {
        (Act::WifiRadio, Toggled(on)) => {
            let result = c.ports.status.change_net(NetCall::SetWifi(on));
            // (what was around before the radio was off says nothing)
            c.state.status.wifi.networks = None;
            changed(c, result)
        }
        (Act::WifiDisconnect, Activated) => {
            let result = c.ports.status.change_net(NetCall::Disconnect);
            changed(c, result)
        }
        (Act::WifiForget(n), Activated) => match c.state.status.wifi.known.get(n).cloned() {
            Some(ssid) if c.state.status.lines.may_forget(&ssid) => {
                let result = c.ports.status.change_net(NetCall::Forget(ssid));
                changed(c, result)
            }
            _ => Outcome::default(),
        },
        (Act::WifiAuto(n), Toggled(on)) => match c.state.status.wifi.known.get(n).cloned() {
            Some(ssid) => {
                let result = c.ports.status.change_net(NetCall::AutoConnect(ssid, on));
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
        (Act::WifiHidden, Activated) => {
            c.state.status.wifi.ask_hidden();
            ask(c.state, DialogPurpose::WifiHidden)
        }
        (Act::WifiHiddenSecurity, Selected(i)) => {
            if let Some(&security) = HIDDEN_SECURITY.get(i) {
                c.state.status.wifi.set_hidden_security(security);
            }
            Outcome::default()
        }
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
            if !c.state.status.wifi.begin_direct(&ssid) {
                return Outcome::toast(Tone::Info, "app.settings.wifi.join.busy");
            }
            let join = JoinCall {
                ssid,
                secret: None,
                remember: true,
                hidden: None,
            };
            start(c, join)
        }
        NetworkClick::AskPassword(ssid, security) => {
            c.state.status.wifi.ask_password(&ssid, security);
            ask(c.state, DialogPurpose::WifiJoin)
        }
        NetworkClick::AskSignIn(ssid) => super::net_sign_in::begin(c.state, Some(ssid)),
        NetworkClick::Disconnect => {
            let result = c.ports.status.change_net(NetCall::Disconnect);
            changed(c, result)
        }
        NetworkClick::Nothing => Outcome::default(),
    }
}

/// A network of a code the camera read: the dialog asks the person about it, with its name and
/// security filled in (the password goes into the field, `App::offer_network`).
pub fn offer(state: &mut State, net: &NetCode) -> Outcome {
    if !state.status.wifi.ask_offered(net) {
        return Outcome::toast(Tone::Info, "app.settings.wifi.join.busy");
    }
    let purpose = if net.hidden {
        DialogPurpose::WifiHidden
    } else {
        DialogPurpose::WifiJoin
    };
    ask(state, purpose)
}

/// Sends a join; a fast answer is taken at once, a slow one at a later look ([`poll_join`]).
/// Meanwhile the page says that it connects and stays usable.
fn start(c: &mut Ctl<'_>, join: JoinCall) -> Outcome {
    let ssid = join.ssid.clone();
    if let Err(e) = c.ports.status.begin_join(join) {
        return joined(c, &ssid, Err(e));
    }
    match c.ports.status.join_answer() {
        Some(answer) => joined(c, &ssid, answer),
        None => {
            busy(c, true);
            Outcome {
                rebuild: c.state.dialog.is_none(),
                ..Outcome::default()
            }
        }
    }
}

/// The Connect button of an open dialog shows that the join runs (or no more).
fn busy(c: &mut Ctl<'_>, on: bool) {
    if let Some(ok) = c.view.node(Act::DialogOk) {
        let _ = c.ui.set_loading(ok, on);
    }
}

/// The answer of a running join, once it is there (`None`: none runs, or not yet).
pub fn poll_join(c: &mut Ctl<'_>) -> Option<Outcome> {
    let ssid = c.state.status.wifi.join_running()?.to_owned();
    let answer = c.ports.status.join_answer()?;
    Some(joined(c, &ssid, answer))
}

/// The password dialog: Cancel closes it; Connect (or Enter in the field) joins with the
/// typed password – an open network, which a code named, without one.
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
    let open = field.is_none();
    let secret = Secret::new(typed);
    let wifi = &mut c.state.status.wifi;
    let Some((ssid, remember)) = wifi.begin_join(open || !secret.is_empty()) else {
        if let (Some(f), false) = (field, c.state.status.wifi.join_running().is_some()) {
            let _ =
                c.ui.set_error(f, Some(Label::key("app.settings.wifi.join.empty")));
        }
        return Outcome::default();
    };
    let join = JoinCall {
        ssid,
        secret: (!open).then_some(secret),
        remember,
        hidden: None,
    };
    start(c, join)
}

/// What the answer of a join changes: connected - the dialog closes and the page shows the
/// network on top; failed - the reason at the field, the typed text stays, the button says
/// "type again" when the password was the cause (the question about an open network has no
/// field: it is built again with the reason); a saved network whose password no longer fits -
/// the dialog opens.
fn joined(c: &mut Ctl<'_>, ssid: &str, answer: PortResult<JoinOutcome>) -> Outcome {
    let port_error = answer.as_ref().err().map(PortError::text);
    busy(c, false);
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
        Joined::Failed if c.view.dialog_fields.is_empty() => Outcome::dialog(),
        Joined::Failed => {
            show_failure(c, port_error);
            Outcome::default()
        }
        // a company's network: its sign-in is asked for anew, not a password alone
        Joined::AskPassword if c.state.status.wifi.asks_sign_in(ssid) => {
            c.state.status.wifi.cancel_join();
            super::net_sign_in::begin(c.state, Some(ssid.to_owned()))
        }
        Joined::AskPassword => ask(c.state, DialogPurpose::WifiJoin),
        Joined::Unexpected => {
            let text = port_error.unwrap_or_else(|| Text::key("app.settings.wifi.join.failed"));
            Outcome {
                rebuild: true,
                toast: Some((Tone::Danger, text)),
                ..Outcome::default()
            }
        }
    }
}

/// The reason at the field it is about (in place: the typed text stays) and the button's
/// words: the password field, or for a hidden network that was not found its name.
fn show_failure(c: &mut Ctl<'_>, port_error: Option<Text>) {
    let Some(j) = c.state.status.wifi.joining.clone() else {
        return;
    };
    let reason = match (port_error, j.failed) {
        (Some(text), _) => crate::i18n::label(&text, c.ui.translator()),
        (None, Some(outcome)) => Label::key(crate::view::wifi::join_error_key(outcome)),
        (None, None) => return,
    };
    let at = usize::from(j.hidden && j.type_again());
    if let Some(f) = c.view.dialog_fields.get(at).copied() {
        let _ = c.ui.set_error(f, Some(reason));
        let _ = c.ui.focus(f);
    }
    if let (true, Some(ok)) = (j.type_again(), c.view.node(Act::DialogOk)) {
        let _ =
            c.ui.set_label(ok, Label::key("app.settings.wifi.join.again"));
    }
}
