//! IPv6 on Settings › Network (draft board *SettingsNetworkIpv6*, OFFEN-PLAN 3.18): the switch
//! (`network.ipv6`, off as delivered), and while it is on the addresses, the router and the
//! name servers of each interface with where every address is from; a wired interface can be
//! given a fixed address. Nothing is shown where the kernel cannot speak IPv6.

use super::{k, muted, section, Cx};
use crate::action::Act;
use ultar_bus::messages::net::{Ipv6Address, Ipv6Link, Ipv6Origin, Ipv6State, NetState};
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Row, Text};

/// The setting of the switch.
pub const KEY: &str = "network.ipv6";

/// Where an address is from, or that another device has it.
pub fn origin_key(a: &Ipv6Address) -> &'static str {
    if a.duplicate {
        return "app.settings.net.ipv6.origin.duplicate";
    }
    match a.origin {
        Ipv6Origin::Auto => "app.settings.net.ipv6.origin.auto",
        Ipv6Origin::Dhcp => "app.settings.net.ipv6.origin.dhcp",
        Ipv6Origin::Static => "app.settings.net.ipv6.origin.fixed",
        Ipv6Origin::LinkLocal => "app.settings.net.ipv6.origin.link",
    }
}

fn value(cx: &mut Cx<'_>, card: NodeId, row: Row, text: &str) -> Result<(), UiError> {
    let row = cx.ui.add(card, row)?;
    let text = Text::new(Label::data(text)).color(ColorRole::TextMuted);
    cx.ui.add(row, text).map(|_| ())
}

/// One interface: its addresses, router and name servers.
fn link(cx: &mut Cx<'_>, card: NodeId, l: &Ipv6Link) -> Result<(), UiError> {
    if l.addresses.is_empty() {
        let none = Row::new(Label::data(&l.interface)).sublabel(k("app.settings.net.ipv6.waiting"));
        return cx.ui.add(card, none).map(|_| ());
    }
    for a in &l.addresses {
        let row = Row::new(Label::data(&l.interface)).sublabel(k(origin_key(a)));
        value(cx, card, row, &a.address)?;
    }
    if let Some(router) = &l.gateway {
        let row = Row::new(k("app.settings.status.net.gateway"));
        value(cx, card, row, router)?;
    }
    if !l.dns.is_empty() {
        let row = Row::new(k("app.settings.status.net.dns"));
        value(cx, card, row, &l.dns.join(" · "))?;
    }
    Ok(())
}

/// The fixed address of wired interface `n`, or back to automatic.
fn fixed(cx: &mut Cx<'_>, card: NodeId, l: &Ipv6Link, n: usize) -> Result<(), UiError> {
    let sub = if l.fixed {
        "app.settings.net.ipv6.fixed.on"
    } else {
        "app.settings.net.ipv6.fixed.off"
    };
    let title = Label::key_with(
        "app.settings.net.ipv6.fixed",
        &[("interface", &l.interface)],
    );
    let row = cx.ui.add(card, Row::new(title).sublabel(k(sub)))?;
    let row = super::controls(cx, row)?;
    if l.fixed {
        let auto = Button::new(k("app.settings.net.ipv6.auto")).variant(ButtonVariant::Quiet);
        cx.act(row, auto, Act::NetIpv6Auto(n))?;
    }
    let edit = Button::new(k("app.settings.net.ipv4.edit"));
    cx.act(row, edit, Act::NetIpv6(n)).map(|_| ())
}

/// The wired interfaces with a link, with their place in `net.state`.
pub fn wired(state: &Ipv6State, net: &NetState) -> Vec<(usize, Ipv6Link)> {
    let names = net.ethernet.iter().enumerate();
    names
        .filter_map(|(n, e)| {
            let of = state.links.iter().find(|l| l.interface == e.name)?;
            Some((n, of.clone()))
        })
        .collect()
}

/// Builds the section (nothing without IPv6 in the kernel).
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId, net: &NetState) -> Result<(), UiError> {
    let Some(state) = cx.state.status.lines.ipv6.clone().filter(|s| s.possible) else {
        return Ok(());
    };
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.net.ipv6"),
        Some(k("app.settings.net.ipv6.sub")),
    )?;
    super::panel::rows_of(cx, card, "network", &[KEY])?;
    if !state.on {
        return Ok(());
    }
    for l in &state.links {
        link(cx, card, l)?;
    }
    for (n, l) in wired(&state, net) {
        fixed(cx, card, &l, n)?;
    }
    if state.links.is_empty() {
        muted(cx.ui, card, k("app.settings.net.ipv6.no_link"))?;
    }
    Ok(())
}
