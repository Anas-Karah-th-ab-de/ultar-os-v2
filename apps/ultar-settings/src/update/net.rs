//! Clicks of Settings › Network beside the connection itself: the rules per network (OFFEN-PLAN 8.2b)
//! and an app's networks on the Apps page (3.18). The sign-in is in [`super::net_sign_in`], the VPN
//! and sharing the internet in [`super::net_vpn`]. Every change goes to the service at once and
//! the page shows what the service then says.

use super::{ask, close, dialog_error, fields, net_sign_in, net_vpn, Ctl, Outcome};
use crate::action::NetAct;
use crate::areas::StatusKind;
use crate::service::{PortResult, Ports};
use crate::state::net::Picking;
use crate::state::{DialogPurpose, State};
use crate::view::net_rules::{networks, ROLES, TRUSTS};
use ultar_bus::messages::filepick::{Choice, Picked, Purpose};
use ultar_bus::messages::net::{
    AppNetworks, AppRule, NetworkId, NetworkRule, DOMAINS_MAX, DOMAIN_LEN_MAX, METRIC_MAX,
};
use ultar_bus::Text;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Reads the rules and what the services tell (the Network page, its pages and Apps).
pub fn load(state: &mut State, ports: &mut Ports) {
    let more = &mut state.status.lines.more;
    more.rules = ports.net.rules().ok();
    more.apps = ports.net.app_rules().ok();
    follow(state, ports);
}

/// The Apps page: its rules name the networks this device knows.
pub fn load_for_apps(state: &mut State, ports: &mut Ports) {
    state.status.net = ports.status.net().ok();
    super::wifi::load_known(state, ports);
    load(state, ports);
}

/// What the services tell by themselves.
pub fn follow(state: &mut State, ports: &mut Ports) {
    let more = &mut state.status.lines.more;
    more.cable = ports.net.cable().ok();
    more.vpn = ports.net.vpn().ok();
    more.share.state = ports.net.hotspot().ok();
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: NetAct, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Selected, Toggled};
    match (act, kind) {
        (NetAct::RuleOf, Selected(i)) => {
            let chosen = networks(c.state).get(i).cloned();
            c.state.status.lines.more.chosen = chosen;
            Outcome::rebuild()
        }
        (NetAct::Role, Selected(i)) => match ROLES.get(i) {
            Some(&role) => rule(c, |r| r.role = role),
            None => Outcome::default(),
        },
        (NetAct::Trust, Selected(i)) => match TRUSTS.get(i) {
            Some(&trust) => rule(c, |r| r.trust = trust),
            None => Outcome::default(),
        },
        (NetAct::Metered, Toggled(on)) => rule(c, |r| r.metered = on),
        (NetAct::More, Activated) => ask(c.state, DialogPurpose::NetRuleMore),
        (NetAct::AppNetworks(n), Selected(i)) => app(c, n, i),
        (NetAct::AppPick(i), Toggled(on)) => {
            pick(c.state, i, on);
            Outcome::default()
        }
        (
            NetAct::SignInMethod
            | NetAct::SignInFile(_)
            | NetAct::SignInRemember
            | NetAct::Cable
            | NetAct::CableRemove,
            _,
        ) => net_sign_in::handle(c, act, kind),
        _ => net_vpn::handle(c, act, kind),
    }
}

/// What a change came to: a refusal is said in a notice.
pub(super) fn said(result: PortResult<()>) -> Outcome {
    Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}

/// Changes the rule of the network that is shown; it stays the one shown, also when the
/// automatic rule takes its entry away.
fn rule(c: &mut Ctl<'_>, change: impl FnOnce(&mut NetworkRule)) -> Outcome {
    let all = networks(c.state);
    let more = &mut c.state.status.lines.more;
    let Some(network) = all.get(more.shown(&all)).cloned() else {
        return Outcome::default();
    };
    let mut rule = more.rule(&network);
    change(&mut rule);
    more.chosen = Some(network);
    let result = c.ports.net.set_rule(rule);
    load(c.state, c.ports);
    super::load_status(c.state, c.ports, StatusKind::Network);
    said(result)
}

/// The names typed (separated by commas or spaces), as the service keeps them: without the
/// leading `*.`, in small letters. `None`: one is no name ending, or there are too many.
pub fn name_endings(typed: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let parts = typed.split([',', ';', ' ', '\n']).map(str::trim);
    let own = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    let label = |l: &str| {
        let edges = l.starts_with('-') || l.ends_with('-');
        (1..=63).contains(&l.len()) && l.bytes().all(own) && !edges
    };
    for part in parts.filter(|p| !p.is_empty()) {
        let ending = part.trim_start_matches("*.").trim_end_matches('.');
        let ending = ending.to_lowercase();
        if ending.len() > DOMAIN_LEN_MAX || !ending.split('.').all(label) {
            return None;
        }
        if !out.contains(&ending) {
            out.push(ending);
        }
    }
    (out.len() <= DOMAINS_MAX).then_some(out)
}

/// The rank typed: nothing is automatic. `None`: no rank.
pub fn rank(typed: &str) -> Option<Option<u32>> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Some(None);
    }
    let rank = typed.parse().ok();
    rank.filter(|m| (1..=METRIC_MAX).contains(m)).map(Some)
}

/// "Save" of the dialog of rank and names (the VPN has only names).
pub fn more_ok(c: &mut Ctl<'_>) -> Outcome {
    let typed = fields(c);
    let (first, names) = match typed.as_slice() {
        [names] => ("", names.as_str()),
        [first, names, ..] => (first.as_str(), names.as_str()),
        [] => return close(c.state),
    };
    let Some(metric) = rank(first) else {
        return dialog_error(c.state, Text::key("app.settings.net.more.error.rank"));
    };
    let Some(domains) = name_endings(names) else {
        return dialog_error(c.state, Text::key("app.settings.net.more.error.names"));
    };
    close(c.state);
    Outcome {
        dialog: true,
        ..rule(c, |r| (r.metric, r.domains) = (metric, domains))
    }
}

/// The choice of app `n`: at once, or – only chosen networks – after its dialog.
fn app(c: &mut Ctl<'_>, n: usize, option: usize) -> Outcome {
    let networks = match option {
        0 => AppNetworks::Any,
        1 => AppNetworks::Unmetered,
        3 => AppNetworks::Blocked,
        _ => {
            let id = c.state.more.apps.get(n).map(|a| a.id.clone());
            let more = &mut c.state.status.lines.more;
            more.picked = match id.and_then(|id| more.of_app(&id)) {
                Some(AppNetworks::Only(list)) => list,
                _ => Vec::new(),
            };
            return ask(c.state, DialogPurpose::AppNetworks(n));
        }
    };
    set_app(c, n, networks)
}

fn set_app(c: &mut Ctl<'_>, n: usize, networks: AppNetworks) -> Outcome {
    let Some(app) = c.state.more.apps.get(n).map(|a| a.id.clone()) else {
        return Outcome::default();
    };
    let result = c.ports.net.set_app_rule(AppRule { app, networks });
    load(c.state, c.ports);
    said(result)
}

fn pick(state: &mut State, i: usize, on: bool) {
    let Some(network) = networks(state).get(i).cloned() else {
        return;
    };
    let picked = &mut state.status.lines.more.picked;
    picked.retain(|p: &NetworkId| *p != network);
    if on {
        picked.push(network);
    }
}

/// "Save" of the dialog of an app's networks. Without any it says so: "no network" is a choice of
/// its own.
pub fn app_ok(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let picked = c.state.status.lines.more.picked.clone();
    if picked.is_empty() {
        return dialog_error(c.state, Text::key("app.settings.apps.networks.empty"));
    }
    close(c.state);
    Outcome {
        dialog: true,
        ..set_app(c, n, AppNetworks::Only(picked))
    }
}

/// The answer of Files for a file of the sign-in or a tunnel.
pub(super) fn picked(
    state: &mut State,
    ports: &mut Ports,
    answers: &[Picked],
) -> Option<Outcome> {
    let more = &mut state.status.lines.more;
    let ticket = more.picking.as_ref().map(|(ticket, _)| ticket.clone())?;
    let answer = answers.iter().find(|a| a.ticket == ticket)?;
    let (_, what) = more.picking.take()?;
    let choice: &Choice = answer.choice.as_ref()?;
    match what {
        Picking::SignIn(file) => {
            net_sign_in::picked(state, ports, file, choice);
            None
        }
        Picking::Vpn => Some(net_vpn::picked(state, ports, choice)),
    }
}

/// Opens Files for `what`.
pub(super) fn choose(c: &mut Ctl<'_>, what: Picking) -> Outcome {
    let ticket = super::panel::new_ticket();
    if c.ports.picker.open(Purpose::File, &ticket).is_err() {
        return Outcome::toast(Tone::Danger, "app.settings.place.unavailable");
    }
    c.state.status.lines.more.picking = Some((ticket, what));
    Outcome::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_and_name_endings_are_read_as_the_service_keeps_them() {
        assert_eq!(rank("  "), Some(None));
        assert_eq!((rank("1"), rank(" 999 ")), (Some(Some(1)), Some(Some(999))));
        for wrong in ["0", "1000", "-1", "ten", "1.5"] {
            assert_eq!(rank(wrong), None, "{wrong}");
        }
        let endings = name_endings("*.Firma.example, intern;  firma.example.\nlab_1").unwrap();
        assert_eq!(endings, ["firma.example", "intern", "lab_1"]);
        assert_eq!(name_endings(" , "), Some(Vec::new()));
        let long = format!("{}.example", "a".repeat(64));
        for wrong in ["a..b", "-a.example", "a b/c", "büro.example", long.as_str()] {
            assert_eq!(name_endings(wrong), None, "{wrong}");
        }
        let many: Vec<String> = (0..=DOMAINS_MAX).map(|n| format!("n{n}")).collect();
        assert_eq!(name_endings(&many.join(" ")), None, "too many");
        assert!(name_endings(&many[1..].join(" ")).is_some());
    }
}
