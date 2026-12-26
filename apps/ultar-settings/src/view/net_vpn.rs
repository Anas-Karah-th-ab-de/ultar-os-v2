//! Network › VPN (board *SettingsNetworkVpn*): the saved WireGuard tunnels with their state, a
//! switch for each (one at a time), "Remove", and "Add from a file". The quick setting VPN of the
//! desktop leads here while no tunnel is saved. Names and servers are data.

use super::dialog::{plain, Spec};
use super::{controls, k, pages, section, Cx};
use crate::action::{Act, NetAct};
use crate::state::{State, SubPage};
use ultar_bus::messages::vpn::{VpnProfile, VpnState, VpnStatus, VpnUnavailable, MAX_PROFILES};
use ultar_ui::icon::IconId;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, InfoBar, Label, Row, Switch, Tone};

/// What the VPN is doing.
pub fn state_line(vpn: &VpnState) -> Label {
    let name = vpn.active.clone().unwrap_or_default();
    let name = [("name", name.as_str())];
    match (vpn.available, vpn.profiles.is_empty(), vpn.status) {
        (false, ..) => k("app.settings.net.vpn.unavailable"),
        (_, true, _) => k("app.settings.net.vpn.none"),
        (_, _, VpnStatus::Off) => k("app.settings.net.vpn.off"),
        (_, _, VpnStatus::Connecting) => Label::key_seen("app.settings.net.vpn.connecting", &name),
        (_, _, VpnStatus::Up) => Label::key_seen("app.settings.net.vpn.up", &name),
        (_, _, VpnStatus::Failed) => Label::key_seen("app.settings.net.vpn.failed", &name),
    }
}

/// The row on the Network page (nothing without the service).
pub(crate) fn entry(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(vpn) = cx.state.status.lines.more.vpn.clone() else {
        return Ok(());
    };
    pages::entry(
        cx,
        content,
        ("app.settings.net.vpn", "app.settings.net.vpn.entry.sub"),
        ("app.settings.net.vpn.open", state_line(&vpn)),
        SubPage::NetVpn,
    )
}

fn tunnel(
    cx: &mut Cx<'_>,
    card: NodeId,
    n: usize,
    (vpn, profile): (&VpnState, &VpnProfile),
) -> Result<(), UiError> {
    let on = vpn.active.as_ref() == Some(&profile.name);
    let way = if profile.full_tunnel {
        "app.settings.net.vpn.all"
    } else {
        "app.settings.net.vpn.some"
    };
    let sub = if on {
        state_line(vpn)
    } else {
        Label::key_with(way, &[("server", &profile.endpoint)])
    };
    let mut row = Row::new(Label::name(&profile.name)).sublabel(sub);
    if n + 1 == vpn.profiles.len() {
        row = row.last();
    }
    let row = cx.ui.add(card, row)?;
    let end = controls(cx, row)?;
    let who = [("name", profile.name.as_str())];
    let switch = Switch::new(Label::key_seen("app.settings.net.vpn.switch", &who), on);
    let switch = cx.act(end, switch, Act::Net(NetAct::VpnSwitch(n)))?;
    cx.ui.set_disabled(switch, !vpn.available)?;
    let remove = Button::new(k("app.settings.net.vpn.remove")).variant(ButtonVariant::Danger);
    let remove = cx.act(end, remove, Act::Net(NetAct::VpnRemove(n)))?;
    let name = Label::key_seen("app.settings.net.vpn.remove.name", &who);
    cx.ui.set_accessible_name(remove, Some(name))
}

/// "Remove this tunnel?"
pub(super) fn dialog(state: &State, n: usize) -> Spec {
    let vpn = state.status.lines.more.vpn.as_ref();
    let name = vpn.and_then(|v| v.profiles.get(n));
    let name = name.map_or("", |p| p.name.as_str());
    let text = Label::key_seen("app.settings.net.vpn.remove.text", &[("name", name)]);
    let title = "app.settings.net.vpn.remove.title";
    plain(title, text, "app.settings.net.vpn.remove", &[], true)
}

/// Builds the page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let title = k("app.settings.net.vpn");
    pages::head(cx, content, title, k("app.settings.net.vpn.sub"))?;
    let Some(vpn) = cx.state.status.lines.more.vpn.clone() else {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.net.vpn.no_service"));
        return cx.ui.add(content, bar).map(|_| ());
    };
    if let Some(why) = vpn.unavailable.filter(|_| !vpn.available) {
        let why = match why {
            VpnUnavailable::NoTun => "app.settings.net.vpn.no_tun",
            VpnUnavailable::NoRight => "app.settings.net.vpn.no_right", // physical: a right
        };
        let bar = InfoBar::new(Tone::Warning, k("app.settings.net.vpn.unavailable"));
        cx.ui.add(content, bar.message(k(why)))?;
    }
    let (card, header) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.net.vpn.tunnels"),
        Some(k("app.settings.net.vpn.tunnels.sub")),
    )?;
    let add = Button::new(k("app.settings.net.vpn.import"))
        .icon(IconId::Plus)
        .variant(ButtonVariant::Primary);
    let add = cx.act(header, add, Act::Net(NetAct::VpnImport))?;
    cx.ui
        .set_disabled(add, vpn.profiles.len() >= MAX_PROFILES)?;
    if vpn.profiles.is_empty() {
        let none = Row::new(k("app.settings.net.vpn.none"));
        let none = none.sublabel(k("app.settings.net.vpn.none.sub"));
        cx.ui.add(card, none.last())?;
    }
    for (n, profile) in vpn.profiles.iter().enumerate() {
        tunnel(cx, card, n, (&vpn, profile))?;
    }
    shut_off(cx, content, &vpn)
}

/// A tunnel for everything that could not start lets nothing out until it is switched off: without this
/// the device just has no internet.
fn shut_off(cx: &mut Cx<'_>, content: NodeId, vpn: &VpnState) -> Result<(), UiError> {
    let full = |p: &&VpnProfile| p.full_tunnel && vpn.active.as_ref() == Some(&p.name);
    if vpn.status != VpnStatus::Failed || !vpn.profiles.iter().any(|p| full(&p)) {
        return Ok(());
    }
    let bar = InfoBar::new(Tone::Warning, k("app.settings.net.vpn.shut"));
    let bar = bar.message(k("app.settings.net.vpn.shut.text"));
    cx.ui.add(content, bar).map(|_| ())
}
