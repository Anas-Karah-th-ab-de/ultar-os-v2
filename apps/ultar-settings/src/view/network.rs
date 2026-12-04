//! Settings › Network (the cable; plan UI-UMBAU N4): the internet and whether the
//! connection is metered on top, then one card per wired interface with a cable in (name,
//! speed, address, router, DNS, "ask for a new address" when DHCP gave it) – the connected
//! one first – and the interfaces without cable quietly below, one line each. With several
//! cards (eth0 without cable, eth1 connected) it is clear which one carries the traffic.

use super::{k, muted, section, status, Cx};
use crate::action::Act;
use ultar_bus::messages::net::{AddressMethod, LinkState, NetLink, NetState};
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Card, InfoBar, Label, Row, Switch, Text, Tone};

/// The order of the cards: connected, getting an address, without cable, off.
fn rank(l: &NetLink) -> u8 {
    match l.state {
        LinkState::Connected => 0,
        LinkState::Connecting => 1,
        LinkState::NoCarrier => 2,
        LinkState::Off => 3,
    }
}

fn up(l: &NetLink) -> bool {
    matches!(l.state, LinkState::Connected | LinkState::Connecting)
}

fn name(l: &NetLink) -> Label {
    match &l.driver {
        Some(d) if !l.name.is_empty() => Label::data(&format!("{} ({d})", l.name)),
        _ => Label::data(&l.name),
    }
}

/// Builds the page below its title (`net.state` was read).
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId, net: &NetState) -> Result<(), UiError> {
    trial(cx, content)?;
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    if net.airplane_possible {
        let row =
            Row::new(k("app.settings.net.airplane")).sublabel(k("app.settings.net.airplane.sub"));
        let row = cx.ui.add(card, row)?;
        let switch = Switch::new(k("app.settings.net.airplane"), net.airplane);
        cx.act(row, switch, Act::NetAirplane)?;
    }
    let mut rows = vec![
        ("app.settings.status.net.internet", status::internet(net)),
        (
            "app.settings.status.net.metered",
            status::yes_no(net.metered),
        ),
    ];
    if net.ethernet.is_empty() {
        rows.push((
            "app.settings.status.net.interface",
            k("app.settings.status.net.no_wired_adapter"),
        ));
    }
    for (key, value) in rows {
        let row = cx.ui.add(card, Row::new(k(key)))?;
        cx.ui
            .add(row, Text::new(value).color(ColorRole::TextMuted))?;
    }
    let mut order: Vec<usize> = (0..net.ethernet.len()).collect();
    order.sort_by_key(|&i| rank(&net.ethernet[i]));
    for &i in order.iter().filter(|&&i| up(&net.ethernet[i])) {
        connected(cx, content, &net.ethernet[i], i)?;
    }
    let rest: Vec<usize> = order
        .into_iter()
        .filter(|&i| !up(&net.ethernet[i]))
        .collect();
    if rest.is_empty() {
        return Ok(());
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.net.others"),
        None,
    )?;
    for i in rest {
        let l = &net.ethernet[i];
        let mut row = Row::new(name(l));
        if !l.mac.is_empty() {
            row = row.sublabel(Label::data(&l.mac));
        }
        let row = cx.ui.add(card, row)?;
        let state = Text::new(status::link_state(l)).color(ColorRole::TextMuted);
        cx.ui.add(row, state)?;
    }
    Ok(())
}

/// One interface with a cable in: its rows and, for a DHCP address, "ask again".
fn connected(cx: &mut Cx<'_>, content: NodeId, l: &NetLink, i: usize) -> Result<(), UiError> {
    let speed = l.speed_mbit.map(|m| Label::data(&format!("{m} Mbit/s")));
    let (card, _) = section(cx.ui, content, Sizing::AUTO, name(l), speed)?;
    let mut rows = Vec::new();
    status::link_rows(l, &mut rows);
    for (key, value) in rows {
        let row = cx.ui.add(card, Row::new(k(key)))?;
        cx.ui
            .add(row, Text::new(value).color(ColorRole::TextMuted))?;
    }
    if l.method == AddressMethod::Dhcp {
        let row = Row::new(k("app.settings.net.renew")).sublabel(k("app.settings.net.renew.sub"));
        let row = cx.ui.add(card, row)?;
        let button = Button::new(k("app.settings.net.renew.button"));
        cx.act(row, button, Act::NetRenew(i))?;
    } else {
        muted(cx.ui, card, k("app.settings.net.fixed"))?;
    }
    address(cx, card, l, i)
}

/// A fixed address for the interface, or back to DHCP – both on trial.
fn address(cx: &mut Cx<'_>, card: NodeId, l: &NetLink, i: usize) -> Result<(), UiError> {
    let fixed = l.method == AddressMethod::Static;
    let sub = if fixed {
        "app.settings.net.ipv4.sub.fixed"
    } else {
        "app.settings.net.ipv4.sub"
    };
    let row = Row::new(k("app.settings.net.ipv4")).sublabel(k(sub));
    let row = cx.ui.add(card, row.last())?;
    let row = super::controls(cx, row)?;
    if fixed {
        let dhcp = Button::new(k("app.settings.net.ipv4.dhcp")).variant(ButtonVariant::Quiet);
        cx.act(row, dhcp, Act::NetDhcp(i))?;
    }
    let edit = Button::new(k("app.settings.net.ipv4.edit"));
    cx.act(row, edit, Act::NetIpv4(i)).map(|_| ())
}

/// The bar of an address that waits for "Keep" (the service takes it back after 15 s).
fn trial(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(name) = cx.state.status.lines.trial_of().map(str::to_owned) else {
        return Ok(());
    };
    let message = Label::key_with("app.settings.net.trial.text", &[("name", &name)]);
    let bar = InfoBar::new(Tone::Warning, k("app.settings.net.trial")).message(message);
    cx.ui.add(content, bar)?;
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let row = cx
        .ui
        .add(card, Row::new(k("app.settings.net.trial.ask")).last())?;
    let back = Button::new(k("app.settings.net.trial.revert"));
    cx.act(row, back, Act::NetRevert)?;
    let keep = Button::new(k("app.settings.net.trial.keep")).variant(ButtonVariant::Primary);
    cx.act(row, keep, Act::NetKeep).map(|_| ())
}
