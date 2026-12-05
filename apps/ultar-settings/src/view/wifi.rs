//! Settings › Wi-Fi (plan UI-UMBAU B1, DESKTOP-ENTWURF §8): the radio switch, the connected
//! network on top with "Disconnect", the link's details (protocol, security, band, address, adapter), the networks
//! around with "Connect", the saved networks with "Forget"; every state says what it is and
//! the way out (searching, none around, radio off, no adapter → the cable, no service), a
//! hidden network added by name, and for each saved network whether it connects by itself.
//! A join that runs shows it on its button; the page stays usable. The decisions come from
//! the Wi-Fi model shared with the desktop (`ultar-netui`); network names are data from the
//! air.

use super::{k, section, Cx};
use crate::action::Act;
use ultar_bus::messages::net::{JoinOutcome, LinkState, NetState, NetworkInfo, WifiSecurity};
use ultar_netui::wifi::{network_line, shown_name, NetworkLine};
use ultar_netui::WifiPage;
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, InfoBar, Label, Progress, Row, Switch, Text, Tone,
};

/// Catalog key of the reason at the password field (or in a notice) for a join that did
/// not connect.
pub fn join_error_key(outcome: JoinOutcome) -> &'static str {
    match outcome {
        JoinOutcome::Connected => "app.settings.status.connected",
        JoinOutcome::NoDevice => "app.settings.wifi.join.no_device",
        JoinOutcome::RadioOff => "app.settings.wifi.join.radio_off",
        JoinOutcome::NotFound => "app.settings.wifi.join.not_found",
        JoinOutcome::PasswordNeeded => "app.settings.wifi.join.password_needed",
        JoinOutcome::BadPassword => "app.settings.wifi.join.bad_password",
        JoinOutcome::WrongPassword => "app.settings.wifi.join.wrong_password",
        JoinOutcome::Unsupported => "app.settings.wifi.join.unsupported",
        JoinOutcome::Refused => "app.settings.wifi.join.refused",
        JoinOutcome::Timeout => "app.settings.wifi.join.timeout",
        JoinOutcome::Busy => "app.settings.wifi.join.busy",
        JoinOutcome::Failed => "app.settings.wifi.join.failed",
    }
}

/// Catalog key of a network's security.
pub fn security_key(security: WifiSecurity) -> &'static str {
    match security {
        WifiSecurity::Open => "app.settings.wifi.sec.open",
        WifiSecurity::Wpa2Personal => "app.settings.wifi.sec.wpa2",
        WifiSecurity::Wpa2Wpa3Personal => "app.settings.wifi.sec.wpa2_wpa3",
        WifiSecurity::Wpa3Personal => "app.settings.wifi.sec.wpa3",
        WifiSecurity::Enterprise => "app.settings.wifi.sec.enterprise",
        WifiSecurity::Legacy => "app.settings.wifi.sec.legacy",
        WifiSecurity::Other => "app.settings.wifi.sec.other",
    }
}

fn line(n: &NetworkInfo) -> Label {
    let key = match network_line(n) {
        NetworkLine::Connected => "app.settings.wifi.line.connected",
        NetworkLine::Unsupported => "app.settings.wifi.line.unsupported",
        NetworkLine::SavedOpen => "app.settings.wifi.line.saved_open",
        NetworkLine::Open => "app.settings.wifi.line.open",
        NetworkLine::Saved => "app.settings.wifi.line.saved",
        NetworkLine::Secured => "app.settings.wifi.line.secured",
    };
    let signal = n.signal_percent.min(100).to_string();
    Label::key_with(key, &[("signal", &signal)])
}

/// Builds the page below its title.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let st = &cx.state.status;
    let page = ultar_netui::wifi_page(st.net.as_ref(), &st.wifi);
    let net = match (page, st.net.clone(), &st.error) {
        (WifiPage::NoService, ..) | (_, None, _) | (_, _, Some(_)) => {
            return no_service(cx, content)
        }
        (WifiPage::NoAdapter, ..) => return no_adapter(cx, content),
        (_, Some(net), None) => net,
    };
    radio(cx, content, page)?;
    if matches!(page, WifiPage::Off | WifiPage::Blocked) {
        return saved(cx, content);
    }
    connected(cx, content, &net)?;
    details(cx, content, &net)?;
    around(cx, content, page)?;
    if page != WifiPage::NoList {
        hidden(cx, content)?;
    }
    saved(cx, content)
}

/// "Add a hidden network": a network that does not send its name, typed by name.
fn hidden(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let row = Row::new(k("app.settings.wifi.hidden")).sublabel(k("app.settings.wifi.hidden.sub"));
    let row = cx.ui.add(card, row.last())?;
    let add = Button::new(k("app.settings.wifi.hidden.add"));
    cx.act(row, add, Act::WifiHidden).map(|_| ())
}

fn no_service(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let error = cx.state.status.error.clone();
    let error = error.unwrap_or_else(|| ultar_bus::Text::key("app.settings.error.unavailable"));
    let bar = InfoBar::new(Tone::Warning, k("app.settings.status.unavailable"))
        .message(crate::i18n::label(&error, cx.tr));
    cx.ui.add(content, bar).map(|_| ())
}

/// No adapter: says so and leads to the cable (Settings › Network).
fn no_adapter(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let bar = InfoBar::new(Tone::Info, k("app.settings.status.net.no_wifi_adapter"))
        .message(k("app.settings.status.net.no_wifi_adapter.detail"));
    cx.ui.add(content, bar)?;
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let row = Row::new(k("app.settings.wifi.cable")).sublabel(k("app.settings.wifi.cable.sub"));
    let row = cx.ui.add(card, row.last())?;
    cx.act(
        row,
        Button::new(k("app.settings.wifi.cable.open")),
        Act::WifiWired,
    )?;
    Ok(())
}

/// The radio: a switch, or (blocked by a hardware switch) only the reason.
fn radio(cx: &mut Cx<'_>, content: NodeId, page: WifiPage) -> Result<(), UiError> {
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let sub = match page {
        WifiPage::Blocked => "app.settings.wifi.blocked",
        WifiPage::Off => "app.settings.wifi.off",
        _ => "app.settings.wifi.on",
    };
    let row = Row::new(k("app.settings.wifi.radio")).sublabel(k(sub));
    let row = cx.ui.add(card, row.last())?;
    if page != WifiPage::Blocked {
        let on = page != WifiPage::Off;
        cx.act(
            row,
            Switch::new(k("app.settings.wifi.radio"), on),
            Act::WifiRadio,
        )?;
    }
    Ok(())
}

/// The connected network: its name with the signal and "Disconnect". Only while the Wi-Fi link
/// itself is up - a name left over from an earlier connection is not shown.
fn connected(cx: &mut Cx<'_>, content: NodeId, net: &NetState) -> Result<(), UiError> {
    let up = net
        .wifi_link
        .as_ref()
        .is_some_and(|l| matches!(l.state, LinkState::Connected | LinkState::Connecting));
    let Some(ssid) = net.ssid.as_deref().filter(|s| up && !s.is_empty()) else {
        return Ok(());
    };
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.wifi.connected"),
        None,
    )?;
    let sub = match net.signal_percent {
        Some(s) => Label::key_with(
            "app.settings.wifi.connected.signal",
            &[("signal", &s.min(100).to_string())],
        ),
        None => k("app.settings.status.connected"),
    };
    let row = cx
        .ui
        .add(card, Row::new(Label::data(&shown_name(ssid))).sublabel(sub))?;
    let leave = Button::new(k("app.settings.wifi.disconnect"));
    cx.act(row, leave, Act::WifiDisconnect).map(|_| ())
}

/// The details of the Wi-Fi link, card by card ([`super::status::wifi_groups`]): the
/// connection (protocol, security, band, speed, signal) and its IPv4 settings only while it is
/// up, the adapter always. The radio switch above already says whether Wi-Fi is on.
fn details(cx: &mut Cx<'_>, content: NodeId, net: &NetState) -> Result<(), UiError> {
    for group in super::status::wifi_groups(net).unwrap_or_default() {
        let rows: Vec<_> = group
            .rows
            .into_iter()
            .filter(|(key, _)| *key != "app.settings.status.net.wifi_on")
            .collect();
        if rows.is_empty() {
            continue;
        }
        let card = match group.title {
            Some(title) => section(cx.ui, content, Sizing::AUTO, title, None)?.0,
            None => cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?,
        };
        for (key, value) in rows {
            let row = cx.ui.add(card, Row::new(k(key)))?;
            cx.ui
                .add(row, Text::new(value).color(ColorRole::TextMuted))?;
        }
    }
    Ok(())
}

/// The networks around: searching, none (with "search again"), or the list with "Connect".
fn around(cx: &mut Cx<'_>, content: NodeId, page: WifiPage) -> Result<(), UiError> {
    let (card, header) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.wifi.available"),
        None,
    )?;
    match page {
        WifiPage::NoList => {
            return super::muted(cx.ui, card, k("app.settings.wifi.no_list")).map(|_| ());
        }
        WifiPage::Loading => {
            return cx
                .ui
                .add(card, Progress::new(k("app.settings.wifi.searching")))
                .map(|_| ());
        }
        _ => {}
    }
    let again = Button::new(k("app.settings.wifi.rescan")).variant(ButtonVariant::Quiet);
    cx.act(header, again, Act::WifiRescan)?;
    let others: Vec<NetworkInfo> = cx.state.status.wifi.others().into_iter().cloned().collect();
    if others.is_empty() {
        return cx
            .ui
            .add(card, Text::new(k("app.settings.wifi.none")))
            .map(|_| ());
    }
    let last = others.len() - 1;
    for (i, n) in others.iter().enumerate() {
        let mut row = Row::new(Label::data(&shown_name(&n.ssid))).sublabel(line(n));
        if i == last {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        if n.joinable {
            let connect = Button::new(k("app.settings.wifi.connect"));
            let button = cx.act(row, connect, Act::WifiJoin(i))?;
            if cx.state.status.wifi.connecting.as_deref() == Some(n.ssid.as_str()) {
                cx.ui.set_loading(button, true)?;
            }
        }
    }
    Ok(())
}

/// The saved networks with "connect automatically" (when in range) and "Forget".
fn saved(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let known = cx.state.status.wifi.known.clone();
    if known.is_empty() {
        return Ok(());
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.wifi.saved"),
        Some(k("app.settings.wifi.saved.sub")),
    )?;
    let last = known.len() - 1;
    for (i, ssid) in known.iter().enumerate() {
        let mut row = Row::new(Label::data(&shown_name(ssid)));
        if i == last {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let row = super::controls(cx, row)?;
        let on = cx.state.status.wifi.auto_connect(ssid);
        let name = shown_name(ssid);
        let label = Label::key_with("app.settings.wifi.auto", &[("name", &name)]);
        let auto = Switch::new(label, on);
        cx.act(row, auto, Act::WifiAuto(i))?;
        let forget = Button::new(k("app.settings.wifi.forget")).variant(ButtonVariant::Danger);
        cx.act(row, forget, Act::WifiForget(i))?;
    }
    Ok(())
}
