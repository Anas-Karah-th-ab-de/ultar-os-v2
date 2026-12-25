//! Network › Share the internet (draft board *SettingsNetworkShare*, OFFEN-PLAN 8.1): the hotspot's
//! switch with where it stands and why it waits, its name and password, its band, whether guests
//! reach the own network, and who is there. Names and addresses are data.

use super::dialog::{plain, Spec};
use super::{k, pages, section, Cx};
use crate::action::{Act, NetAct};
use crate::state::{State, SubPage};
use ultar_bus::messages::net::{Hotspot, HotspotBand, HotspotGuest, HotspotPhase, HotspotProblem};
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, InfoBar, Label, Row, Select, Switch, Text, Tone};

/// The bands, in the order offered.
pub const BANDS: [HotspotBand; 3] = [HotspotBand::Auto, HotspotBand::Ghz24, HotspotBand::Ghz5];

const fn band_key(band: HotspotBand) -> &'static str {
    match band {
        HotspotBand::Auto => "app.settings.net.role.auto",
        HotspotBand::Ghz24 => "app.settings.net.share.band.24",
        HotspotBand::Ghz5 => "app.settings.net.share.band.5",
    }
}

const fn problem_key(problem: HotspotProblem) -> &'static str {
    match problem {
        HotspotProblem::NoCard => "app.settings.net.share.problem.no_card",
        HotspotProblem::InUse => "app.settings.net.share.problem.in_use",
        HotspotProblem::OtherRouter => "app.settings.net.share.problem.other_router",
        HotspotProblem::NoCable => "app.settings.net.share.problem.no_cable",
        HotspotProblem::RadioOff => "app.settings.net.share.problem.radio_off",
        HotspotProblem::NoAccessPoint => "app.settings.net.share.problem.no_access_point",
        HotspotProblem::Refused => "app.settings.net.share.problem.refused",
    }
}

/// Where it stands.
pub fn state_line(h: &Hotspot) -> Label {
    match (h.phase, h.problem) {
        (HotspotPhase::Off, _) => k("app.settings.net.share.off"),
        (HotspotPhase::Starting, _) => k("app.settings.net.share.starting"),
        (HotspotPhase::On, _) if h.guests.is_empty() => k("app.settings.net.share.on.none"),
        (HotspotPhase::On, _) => {
            let guests = i64::try_from(h.guests.len()).unwrap_or(i64::MAX);
            Label::key_count("app.settings.net.share.on", "count", guests)
        }
        (HotspotPhase::Waiting, Some(problem)) => k(problem_key(problem)),
        (HotspotPhase::Waiting, None) => k("app.settings.net.share.starting"),
    }
}

/// The row on the Network page: only where a card can carry guests, or one does.
pub(crate) fn entry(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let hotspot = cx.state.status.lines.more.share.state.clone();
    let possible = |h: &Hotspot| !h.cards.is_empty() || h.phase != HotspotPhase::Off;
    let Some(hotspot) = hotspot.filter(possible) else {
        return Ok(());
    };
    pages::entry(
        cx,
        content,
        ("app.settings.net.share", "app.settings.net.share.entry.sub"),
        ("app.settings.net.share.open", state_line(&hotspot)),
        SubPage::NetShare,
    )
}

fn switch(
    cx: &mut Cx<'_>,
    card: NodeId,
    (title, sub): (&'static str, Label),
    on: bool,
    act: NetAct,
) -> Result<(), UiError> {
    let row = cx.ui.add(card, Row::new(k(title)).sublabel(sub))?;
    cx.act(row, Switch::new(k(title), on), Act::Net(act))
        .map(|_| ())
}

/// Name, password and band: what a Wi-Fi hotspot has and a cable does not.
fn wireless(cx: &mut Cx<'_>, card: NodeId, h: &Hotspot) -> Result<(), UiError> {
    let name = match h.settings.ssid.as_str() {
        "" => k("app.settings.net.share.name.own"),
        name => Label::data(name),
    };
    let row = Row::new(k("app.settings.net.share.name")).sublabel(name);
    let row = cx.ui.add(card, row)?;
    let edit = Button::new(k("app.settings.net.ipv4.edit"));
    cx.act(row, edit, Act::Net(NetAct::ShareEdit))?;
    let shown = cx.state.status.lines.more.share.password.clone();
    let (text, button) = match &shown {
        Some(password) => (Label::data(password.expose()), "app.settings.net.share.hide"),
        None => (k("app.settings.net.share.hidden"), "app.settings.net.share.show"),
    };
    let row = Row::new(k("app.settings.net.share.password")).sublabel(text);
    let row = cx.ui.add(card, row)?;
    let show = Button::new(k(button));
    cx.act(row, show, Act::Net(NetAct::SharePassword))?;
    let title = "app.settings.net.share.band";
    let row = Row::new(k(title)).sublabel(k("app.settings.net.share.band.sub"));
    let row = cx.ui.add(card, row)?;
    let bands = BANDS.iter().map(|b| k(band_key(*b))).collect();
    let chosen = BANDS.iter().position(|b| *b == h.settings.band);
    let select = Select::new(k(title), bands).selected(chosen.unwrap_or(0));
    cx.act(row, select, Act::Net(NetAct::ShareBand)).map(|_| ())
}

fn guest(cx: &mut Cx<'_>, card: NodeId, g: &HotspotGuest, last: bool) -> Result<(), UiError> {
    let name = match g.name.as_deref() {
        Some(name) if !name.trim().is_empty() => Label::data(name),
        _ => k("app.settings.net.share.guest.unnamed"),
    };
    let mut row = Row::new(name).sublabel(Label::data(&g.mac));
    if last {
        row = row.last();
    }
    let row = cx.ui.add(card, row)?;
    let address = Text::new(Label::data(&g.address)).color(ColorRole::TextMuted);
    cx.ui.add(row, address).map(|_| ())
}

/// The dialog of its name and password; an empty password stays as it is.
pub(super) fn dialog(state: &State) -> Spec {
    let share = &state.status.lines.more.share;
    let name = share.state.as_ref().map(|h| h.settings.ssid.clone());
    let mut spec = plain(
        "app.settings.net.share.edit",
        k("app.settings.net.share.edit.text"),
        "app.settings.net.ipv4.save",
        &[
            ("app.settings.net.share.name", false),
            ("app.settings.net.share.password", true),
        ],
        false,
    );
    spec.texts = name.into_iter().collect();
    spec
}

/// Builds the page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let title = k("app.settings.net.share");
    pages::head(cx, content, title, k("app.settings.net.share.sub"))?;
    let Some(h) = cx.state.status.lines.more.share.state.clone() else {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.net.share.no_service"));
        return cx.ui.add(content, bar).map(|_| ());
    };
    let title = k("app.settings.net.share.hotspot");
    let (card, _) = section(cx.ui, content, Sizing::AUTO, title, None)?;
    let on = h.phase != HotspotPhase::Off;
    let title = ("app.settings.net.share.switch", state_line(&h));
    switch(cx, card, title, on, NetAct::Share)?;
    let used = h.interface.as_ref().or(h.settings.interface.as_ref());
    let cable = |i: &String| h.cards.iter().any(|c| c.interface == *i && !c.wireless);
    if !used.is_some_and(cable) {
        wireless(cx, card, &h)?;
    }
    let lan = "app.settings.net.share.lan";
    switch(cx, card, (lan, k("app.settings.net.share.lan.sub")), h.settings.lan, NetAct::ShareLan)?;
    let start = "app.settings.net.share.at_start";
    let sub = k("app.settings.net.share.at_start.sub");
    switch(cx, card, (start, sub), h.settings.at_start, NetAct::ShareAtStart)?;
    if on && !h.internet {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.net.share.no_internet"));
        cx.ui.add(content, bar)?;
    }
    if h.phase == HotspotPhase::On {
        let title = k("app.settings.net.share.guests");
        let (card, _) = section(cx.ui, content, Sizing::AUTO, title, None)?;
        if h.guests.is_empty() {
            cx.ui
                .add(card, Row::new(k("app.settings.net.share.guests.none")).last())?;
        }
        for (n, g) in h.guests.iter().enumerate() {
            guest(cx, card, g, n + 1 == h.guests.len())?;
        }
    }
    Ok(())
}
