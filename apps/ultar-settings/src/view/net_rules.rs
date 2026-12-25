//! Network › Rules per network (draft board *SettingsNetworkRules*, OFFEN-PLAN 8.2b): one network at
//! a time – what it is for, whom it belongs to, whether it is metered, its rank and the names it
//! answers – and at a cable the sign-in (802.1X, 8.5). A network nobody made a rule for is
//! automatic in everything; for the VPN only the names count.

use super::dialog::{plain, Spec};
use super::{controls, k, pages, section, Cx};
use crate::action::{Act, NetAct};
use crate::state::{State, SubPage};
use ultar_bus::messages::net::{
    NetworkId, NetworkRole, NetworkRule, NetworkTrust, SignInPhase, SignInProblem, WiredSignIn,
};
use ultar_i18n::Translator;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, InfoBar, Label, Row, Select, Switch, Tone};

/// What a network can be for, in the order offered.
pub const ROLES: [NetworkRole; 4] = [
    NetworkRole::Auto,
    NetworkRole::Internet,
    NetworkRole::LocalOnly,
    NetworkRole::Backup,
];

/// Whom it can belong to, in the order offered.
pub const TRUSTS: [NetworkTrust; 3] =
    [NetworkTrust::Auto, NetworkTrust::Home, NetworkTrust::Public];

const fn role_key(role: NetworkRole) -> (&'static str, &'static str) {
    match role {
        NetworkRole::Auto => (
            "app.settings.net.role.auto",
            "app.settings.net.role.auto.sub",
        ),
        NetworkRole::Internet => (
            "app.settings.net.role.internet",
            "app.settings.net.role.internet.sub",
        ),
        NetworkRole::LocalOnly => (
            "app.settings.net.role.local",
            "app.settings.net.role.local.sub",
        ),
        NetworkRole::Backup => (
            "app.settings.net.role.backup",
            "app.settings.net.role.backup.sub",
        ),
    }
}

const fn trust_key(trust: NetworkTrust) -> (&'static str, &'static str) {
    match trust {
        NetworkTrust::Auto => (
            "app.settings.net.trust.auto",
            "app.settings.net.trust.auto.sub",
        ),
        NetworkTrust::Home => (
            "app.settings.net.trust.home",
            "app.settings.net.trust.home.sub",
        ),
        NetworkTrust::Public => (
            "app.settings.net.trust.public",
            "app.settings.net.trust.public.sub",
        ),
    }
}

/// A network as the person knows it.
pub(crate) fn name(network: &NetworkId) -> Label {
    match network {
        NetworkId::Wifi(ssid) => {
            let ssid = ultar_netui::wifi::shown_name(ssid);
            Label::key_with("app.settings.net.name.wifi", &[("name", &ssid)])
        }
        NetworkId::Wired(card) => Label::key_with("app.settings.net.name.cable", &[("name", card)]),
        NetworkId::Vpn => k("app.settings.net.name.vpn"),
    }
}

/// The networks offered.
pub(crate) fn networks(state: &State) -> Vec<NetworkId> {
    let status = &state.status;
    let known = &status.wifi.known;
    status.lines.more.networks(status.net.as_ref(), known)
}

/// The dialog of the rank and the names of the network that is shown.
pub(super) fn dialog(state: &State) -> Spec {
    let more = &state.status.lines.more;
    let all = networks(state);
    let rule = all.get(more.shown(&all)).map(|n| more.rule(n));
    let vpn = rule.as_ref().is_some_and(|r| r.network == NetworkId::Vpn);
    let (rank, names) = rule.map_or_else(Default::default, |r| {
        let rank = r.metric.map(|m| m.to_string()).unwrap_or_default();
        (rank, r.domains.join(", "))
    });
    let fields = [
        ("app.settings.net.more.rank.field", false),
        ("app.settings.net.more.names.field", false),
    ];
    let (text, fields, texts) = if vpn {
        let text = "app.settings.net.more.text.vpn";
        (text, &fields[1..], vec![names])
    } else {
        ("app.settings.net.more.text", &fields[..], vec![rank, names])
    };
    let save = "app.settings.net.save";
    let mut spec = plain("app.settings.net.more", k(text), save, fields, false);
    spec.texts = texts;
    spec
}

/// The row on the Network page (nothing without the rules, or without a network).
pub(crate) fn entry(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let more = &cx.state.status.lines.more;
    let Some(count) = more.rules.as_ref().map(Vec::len) else {
        return Ok(());
    };
    if networks(cx.state).is_empty() {
        return Ok(());
    }
    let state = match count {
        0 => k("app.settings.net.rules.none"),
        n => Label::key_count("app.settings.net.rules.count", "count", n as i64),
    };
    pages::entry(
        cx,
        content,
        ("app.settings.net.rules", "app.settings.net.rules.entry.sub"),
        ("app.settings.net.rules.open", state),
        SubPage::NetRules,
    )
}

fn choice(
    cx: &mut Cx<'_>,
    card: NodeId,
    (title, act): (&'static str, NetAct),
    options: Vec<(&'static str, &'static str)>,
    chosen: usize,
) -> Result<(), UiError> {
    let sub = options.get(chosen).map_or("", |o| o.1);
    let row = cx.ui.add(card, Row::new(k(title)).sublabel(k(sub)))?;
    let names = options.iter().map(|o| k(o.0)).collect();
    let select = Select::new(k(title), names).selected(chosen);
    cx.act(row, select, Act::Net(act)).map(|_| ())
}

/// The line under "Rank and names".
fn more_line(rule: &NetworkRule, tr: &Translator) -> Label {
    let rank = match rule.metric {
        Some(metric) => metric.to_string(),
        None => tr.t("app.settings.net.role.auto").into_owned(),
    };
    if rule.domains.is_empty() {
        return Label::key_with("app.settings.net.more.rank", &[("rank", &rank)]);
    }
    let names = rule.domains.join(" · ");
    let args = [("rank", rank.as_str()), ("names", names.as_str())];
    Label::key_with("app.settings.net.more.both", &args)
}

/// Builds the page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let title = k("app.settings.net.rules");
    pages::head(cx, content, title, k("app.settings.net.rules.sub"))?;
    let more = cx.state.status.lines.more.clone();
    let all = networks(cx.state);
    let at = more.shown(&all);
    let Some(network) = all.get(at).filter(|_| more.rules.is_some()) else {
        let bar = InfoBar::new(Tone::Info, k("app.settings.net.rules.nothing"));
        return cx.ui.add(content, bar).map(|_| ());
    };
    let rule = more.rule(network);
    let (card, _) = section(cx.ui, content, Sizing::AUTO, name(network), None)?;
    let of = k("app.settings.net.rules.of");
    let row = Row::new(of.clone()).sublabel(k("app.settings.net.rules.of.sub"));
    let row = cx.ui.add(card, row)?;
    let select = Select::new(of, all.iter().map(name).collect()).selected(at);
    cx.act(row, select, Act::Net(NetAct::RuleOf))?;
    if *network != NetworkId::Vpn {
        let role = ROLES.iter().position(|r| *r == rule.role).unwrap_or(0);
        let roles = ROLES.iter().map(|r| role_key(*r)).collect();
        choice(
            cx,
            card,
            ("app.settings.net.role", NetAct::Role),
            roles,
            role,
        )?;
        let trust = TRUSTS.iter().position(|t| *t == rule.trust).unwrap_or(0);
        let trusts = TRUSTS.iter().map(|t| trust_key(*t)).collect();
        choice(
            cx,
            card,
            ("app.settings.net.trust", NetAct::Trust),
            trusts,
            trust,
        )?;
        let metered = k("app.settings.net.rule.metered");
        let row = Row::new(metered.clone()).sublabel(k("app.settings.net.rule.metered.sub"));
        let row = cx.ui.add(card, row)?;
        let switch = Switch::new(metered, rule.metered);
        cx.act(row, switch, Act::Net(NetAct::Metered))?;
    }
    let row = Row::new(k("app.settings.net.more")).sublabel(more_line(&rule, cx.tr));
    let row = cx.ui.add(card, row.last())?;
    let edit = Button::new(k("app.settings.net.change"));
    cx.act(row, edit, Act::Net(NetAct::More))?;
    match (&more.cable, network) {
        (Some(cable), NetworkId::Wired(_)) => sign_in(cx, content, cable),
        _ => Ok(()),
    }
}

/// Why a sign-in did not work.
pub const fn problem_key(problem: SignInProblem) -> &'static str {
    match problem {
        SignInProblem::Incomplete => "app.settings.signin.problem.incomplete",
        SignInProblem::Untrusted => "app.settings.signin.problem.untrusted",
        SignInProblem::WrongName => "app.settings.signin.problem.wrong_name",
        SignInProblem::Expired => "app.settings.signin.problem.expired",
        SignInProblem::Refused => "app.settings.signin.problem.refused",
        SignInProblem::Impostor => "app.settings.signin.problem.impostor",
        SignInProblem::OtherMethod => "app.settings.signin.problem.other_method",
        SignInProblem::Protocol => "app.settings.signin.problem.protocol",
        SignInProblem::NoService => "app.settings.signin.problem.no_service",
    }
}

/// Where the sign-in at a cable is.
fn cable_line(cable: &WiredSignIn) -> Label {
    let who = cable.identity.clone().unwrap_or_default();
    let who = [("name", who.as_str())];
    match (cable.phase, cable.problem) {
        (SignInPhase::Off, _) => k("app.settings.signin.cable.off"),
        (SignInPhase::Waiting, _) => Label::key_with("app.settings.signin.cable.waiting", &who),
        (SignInPhase::Working, _) => Label::key_with("app.settings.signin.cable.working", &who),
        (SignInPhase::Done, _) => Label::key_with("app.settings.signin.cable.done", &who),
        (SignInPhase::Failed, Some(problem)) => k(problem_key(problem)),
        (SignInPhase::Failed, None) => k("app.settings.signin.problem.protocol"),
    }
}

fn sign_in(cx: &mut Cx<'_>, content: NodeId, cable: &WiredSignIn) -> Result<(), UiError> {
    let title = k("app.settings.signin.cable");
    let sub = Some(k("app.settings.signin.cable.sub"));
    let (card, _) = section(cx.ui, content, Sizing::AUTO, title, sub)?;
    let row = Row::new(k("app.settings.signin.cable.state")).sublabel(cable_line(cable));
    let row = cx.ui.add(card, row.last())?;
    let end = controls(cx, row)?;
    let set = cable.phase != SignInPhase::Off;
    if set {
        let remove = Button::new(k("app.settings.signin.cable.remove"));
        let remove = remove.variant(ButtonVariant::Danger);
        cx.act(end, remove, Act::Net(NetAct::CableRemove))?;
    }
    let edit = if set {
        "app.settings.net.change"
    } else {
        "app.settings.signin.cable.set"
    };
    cx.act(end, Button::new(k(edit)), Act::Net(NetAct::Cable))
        .map(|_| ())
}
