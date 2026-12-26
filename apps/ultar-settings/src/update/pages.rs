//! Pages below an area that share one way in and out: a row of the area's page opens one
//! ([`Act::OpenPage`]), its back button leads back ([`Act::PageBack`]). What such a page shows
//! is read here; its clicks are with the page.

use super::{
    app_test, developer, net, net_sign_in, net_vpn, network_ipv6, network_share, Ctl, Outcome,
};
use crate::action::Act;
use crate::service::Ports;
use crate::state::{DialogPurpose, State, SubPage};
use ultar_ui::event::ActionKind;

/// Reads what the open page below an area shows (nothing for the others).
pub fn load(state: &mut State, ports: &mut Ports) {
    match state.sub {
        SubPage::Developer => developer::load(state, ports),
        SubPage::AppTest => app_test::load(state, ports),
        _ => {}
    }
}

/// `true` for the way in and out.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::OpenPage(_) | Act::PageBack)
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if kind != ActionKind::Activated {
        return Outcome::default();
    }
    c.state.sub = match act {
        Act::OpenPage(page) => page,
        _ => SubPage::None,
    };
    super::load_page(c.state, c.ports);
    Outcome::rebuild()
}

/// The confirming button of a dialog of one of these pages.
pub fn dialog_ok(c: &mut Ctl<'_>, purpose: DialogPurpose) -> Outcome {
    match purpose {
        DialogPurpose::SshKey => developer::dialog_ok(c),
        DialogPurpose::NetIpv6(n) => network_ipv6::dialog_ok(c, n),
        DialogPurpose::NetRuleMore => net::more_ok(c),
        DialogPurpose::AppNetworks(n) => net::app_ok(c, n),
        DialogPurpose::VpnRemove(n) => net_vpn::remove(c, n),
        DialogPurpose::NetShare => network_share::dialog_ok(c),
        _ => Outcome::default(),
    }
}

/// The page a `settings://<area>/<page>` address names below its area.
pub fn of_uri(uri: &str) -> SubPage {
    let rest = uri.strip_prefix("settings://").unwrap_or_default();
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    match path {
        "sharing/developer" => SubPage::Developer,
        "sharing/app-test" => SubPage::AppTest,
        "network/rules" => SubPage::NetRules,
        "network/vpn" => SubPage::NetVpn,
        "assistant/routines" => SubPage::HelperFlows,
        "assistant/memory" => SubPage::HelperMemory,
        _ => SubPage::None,
    }
}

/// The answers the open pages wait for, once they are there.
pub fn poll(c: &mut Ctl<'_>) -> Option<Outcome> {
    let page = developer::poll(c).or_else(|| app_test::poll(c));
    page.or_else(|| net_sign_in::poll(c))
        .or_else(|| super::more::poll(c))
}
