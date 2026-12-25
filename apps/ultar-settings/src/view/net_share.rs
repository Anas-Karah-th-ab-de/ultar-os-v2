//! Sharing the internet on Settings › Network (draft board *SettingsNetworkShare*, OFFEN-PLAN 8.1):
//! other devices use this one's connection, behind a cable or as guests of its Wi-Fi. The switch
//! says where it stands and what is in the way; below it are the port the guests are at, whether
//! they may reach this device's own network, and who is there. A Wi-Fi port has a name, a password
//! and a band beside.

use super::{k, section, Cx};
use crate::action::Act;
use ultar_bus::messages::net::{
    Hotspot, HotspotBand, HotspotGuest, HotspotPhase, HotspotProblem as Problem,
};
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Row, Select, Switch, Text};

/// The bands in the order of the choice.
pub const BANDS: [HotspotBand; 3] = [HotspotBand::Auto, HotspotBand::Ghz24, HotspotBand::Ghz5];

/// What the switch says: how it stands, or why it cannot be.
pub fn state_key(h: &Hotspot) -> &'static str {
    match (h.phase, h.problem.unwrap_or(Problem::NoCard)) {
        (HotspotPhase::Off, _) => "app.settings.net.share.off",
        (HotspotPhase::Starting, _) => "app.settings.net.share.starting",
        (HotspotPhase::On, _) if !h.internet => "app.settings.net.share.offline",
        (HotspotPhase::On, _) if h.settings.lan => "app.settings.net.share.on.lan",
        (HotspotPhase::On, _) => "app.settings.net.share.on",
        (HotspotPhase::Waiting, Problem::NoCard) => "app.settings.net.share.no_card",
        (HotspotPhase::Waiting, Problem::InUse) => "app.settings.net.share.in_use",
        (HotspotPhase::Waiting, Problem::OtherRouter) => "app.settings.net.share.other_router",
        (HotspotPhase::Waiting, Problem::NoCable) => "app.settings.net.share.no_cable",
        (HotspotPhase::Waiting, Problem::RadioOff) => "app.settings.net.share.radio_off",
        (HotspotPhase::Waiting, Problem::NoAccessPoint) => "app.settings.net.share.no_access_point",
        (HotspotPhase::Waiting, Problem::Refused) => "app.settings.net.share.refused",
    }
}

/// The ports to choose from, and whether each is Wi-Fi: those the service names, and the chosen one
/// when it is none of them just now (`None`: unplugged, or it carries the internet).
pub fn ports(h: &Hotspot) -> Vec<(String, Option<bool>)> {
    let named = h
        .cards
        .iter()
        .map(|c| (c.interface.clone(), Some(c.wireless)));
    let mut all: Vec<_> = named.collect();
    if let Some(name) = h.settings.interface.as_ref() {
        if !all.iter().any(|(n, _)| n == name) {
            all.push((name.clone(), None));
        }
    }
    all
}

/// The place of the chosen port among [`ports`]: the first until the person has chosen.
pub fn chosen(h: &Hotspot) -> usize {
    let name = h.settings.interface.as_deref();
    ports(h)
        .iter()
        .position(|(n, _)| Some(n.as_str()) == name)
        .unwrap_or(0)
}

fn port_label((name, wireless): &(String, Option<bool>)) -> Label {
    let key = match wireless {
        Some(true) => "app.settings.net.share.port.wifi",
        Some(false) => "app.settings.net.share.port.cable",
        None => return Label::data(name),
    };
    Label::key_with(key, &[("interface", name)])
}

fn switch(cx: &mut Cx<'_>, row: NodeId, key: &str, on: bool, act: Act) -> Result<(), UiError> {
    cx.act(row, Switch::new(k(key), on), act).map(|_| ())
}

fn row_of(key: &str, sub: &str) -> Row {
    Row::new(k(key)).sublabel(k(sub))
}

/// Name, password and band of the guests' Wi-Fi.
fn wifi(cx: &mut Cx<'_>, card: NodeId, h: &Hotspot) -> Result<(), UiError> {
    let named = [h.network.as_deref(), Some(h.settings.ssid.as_str())];
    let name = named.into_iter().flatten().find(|n| !n.is_empty());
    let name = name.map_or_else(|| k("app.settings.net.share.wifi.default"), Label::name);
    let row = cx.ui.add(
        card,
        Row::new(k("app.settings.net.share.wifi")).sublabel(name),
    )?;
    let row = super::controls(cx, row)?;
    let shown = cx.state.status.lines.hotspot_password.clone();
    let show = match shown {
        Some(_) => "app.settings.net.share.wifi.hide",
        None => "app.settings.net.share.wifi.show",
    };
    let show = Button::new(k(show)).variant(ButtonVariant::Quiet);
    cx.act(row, show, Act::NetSharePassword)?;
    cx.act(
        row,
        Button::new(k("app.settings.net.share.wifi.edit")),
        Act::NetShareWifi,
    )?;
    if let Some(password) = shown {
        let row = cx
            .ui
            .add(card, Row::new(k("app.settings.wifi.join.password")))?;
        cx.ui.add(row, Text::new(Label::data(password.expose())))?;
    }
    let title = "app.settings.net.share.band";
    let words = ["auto", "ghz24", "ghz5"]
        .map(|b| k(&format!("{title}.{b}")))
        .to_vec();
    let at = BANDS
        .iter()
        .position(|b| *b == h.settings.band)
        .unwrap_or(0);
    let row = cx.ui.add(card, Row::new(k(title)))?;
    cx.act(
        row,
        Select::new(k(title), words).selected(at),
        Act::NetShareBand,
    )
    .map(|_| ())
}

fn guest(cx: &mut Cx<'_>, card: NodeId, g: &HotspotGuest, last: bool) -> Result<(), UiError> {
    let name = g.name.as_deref().filter(|n| !n.is_empty());
    let name = name.map_or_else(|| k("app.settings.net.share.guest"), Label::name);
    let row = Row::new(name).sublabel(Label::data(&g.mac));
    let row = cx.ui.add(card, if last { row.last() } else { row })?;
    let address = Text::new(Label::data(&g.address)).color(ColorRole::TextMuted);
    cx.ui.add(row, address).map(|_| ())
}

/// Builds the section (nothing where the service does not share).
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(h) = cx.state.status.lines.hotspot.clone() else {
        return Ok(());
    };
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.net.share"),
        Some(k("app.settings.net.share.sub")),
    )?;
    let ports = ports(&h);
    let on = h.phase != HotspotPhase::Off;
    if ports.is_empty() && !on {
        let none = Row::new(k("app.settings.net.share.no_card")).last();
        return cx.ui.add(card, none).map(|_| ());
    }
    let title = "app.settings.net.share.switch";
    let row = cx.ui.add(card, row_of(title, state_key(&h)))?;
    switch(cx, row, title, on, Act::NetShare)?;
    if let Some(port) = ports.get(chosen(&h)) {
        let title = "app.settings.net.share.port";
        let words = ports.iter().map(port_label).collect();
        let row = cx
            .ui
            .add(card, row_of(title, "app.settings.net.share.port.sub"))?;
        cx.act(
            row,
            Select::new(k(title), words).selected(chosen(&h)),
            Act::NetSharePort,
        )?;
        if port.1 == Some(true) {
            wifi(cx, card, &h)?;
        }
    }
    let title = "app.settings.net.share.lan";
    let row = cx
        .ui
        .add(card, row_of(title, "app.settings.net.share.lan.sub"))?;
    switch(cx, row, title, h.settings.lan, Act::NetShareLan)?;
    let title = "app.settings.net.share.start";
    let row = row_of(title, "app.settings.net.share.start.sub");
    let shared = h.phase == HotspotPhase::On;
    let row = cx.ui.add(card, if shared { row } else { row.last() })?;
    switch(cx, row, title, h.settings.at_start, Act::NetShareStart)?;
    if shared && h.guests.is_empty() {
        let nobody = Row::new(k("app.settings.net.share.nobody")).last();
        cx.ui.add(card, nobody)?;
    }
    let guests = h.guests.iter().filter(|_| shared).enumerate();
    for (i, g) in guests {
        guest(cx, card, g, i + 1 == h.guests.len())?;
    }
    Ok(())
}
