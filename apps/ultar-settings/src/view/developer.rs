//! Sharing › Developer access (draft board *SettingsDeveloper*, OFFEN-PLAN 7.6a): the switch and
//! the remote control (settings rows), and the public keys that may sign in – shown by the
//! name in their line and their fingerprint, added and taken back only after an administrator
//! confirmed it in the system dialog. Names and fingerprints are data.

use super::{k, muted, pages, section, Cx};
use crate::action::Act;
use crate::state::SubPage;
use ultar_bus::messages::ssh::{KeyInfo, SshState};
use ultar_ui::icon::IconId;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Badge, Button, ButtonVariant, InfoBar, Label, Row, Tone};

/// The settings rows of the page.
const ROWS: [&str; 2] = ["sharing.ssh", "sharing.remote_control"];

/// Longest name of a key shown.
const MAX_NAME: usize = 64;

/// What the access is doing: off, on with keys, or on and closed for want of one.
pub fn state_line(state: SshState) -> Label {
    match (state.on, state.keys) {
        (false, _) => k("app.settings.developer.state.off"),
        (true, 0) => k("app.settings.developer.state.no_key"),
        (true, n) => Label::key_count("app.settings.developer.state.on", "count", i64::from(n)),
    }
}

/// The row on the Sharing page that leads here (nothing without the service).
pub(crate) fn entry(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(state) = cx.state.more.developer.state else {
        return Ok(());
    };
    pages::entry(
        cx,
        content,
        (
            "app.settings.developer.title",
            "app.settings.developer.entry.sub",
        ),
        ("app.settings.developer.open", state_line(state)),
        SubPage::Developer,
    )
}

fn key_row(
    cx: &mut Cx<'_>,
    card: NodeId,
    n: usize,
    key: &KeyInfo,
    last: bool,
) -> Result<(), UiError> {
    let name: String = key.comment.chars().take(MAX_NAME).collect();
    let name = match name.trim() {
        "" => k("app.settings.developer.key.unnamed"),
        name => Label::name(name),
    };
    let mut row = Row::new(name).sublabel(Label::data(&key.fingerprint));
    if last {
        row = row.last();
    }
    let row = cx.ui.add(card, row)?;
    if key.fixed {
        let badge = Badge::new(k("app.settings.developer.key.fixed")).tone(Tone::Info);
        let badge = cx.ui.add(row, badge.with(IconId::Lock))?;
        let why = k("app.settings.developer.key.fixed.sub");
        return cx.ui.set_tooltip(badge, Some(why));
    }
    let remove = Button::new(k("app.settings.developer.key.remove")).variant(ButtonVariant::Danger);
    let remove = cx.act(row, remove, Act::SshRemove(n))?;
    let waits = cx.state.more.developer.asking.is_some();
    cx.ui.set_disabled(remove, waits)
}

fn keys(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let (card, header) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.developer.keys"),
        Some(k("app.settings.developer.keys.sub")),
    )?;
    let view = cx.state.more.developer.clone();
    let add = Button::new(k("app.settings.developer.add"))
        .icon(IconId::Plus)
        .variant(ButtonVariant::Primary);
    let add = cx.act(header, add, Act::SshAdd)?;
    cx.ui.set_disabled(add, view.asking.is_some())?;
    if view.keys.is_empty() {
        let none = Row::new(k("app.settings.developer.keys.none"))
            .sublabel(k("app.settings.developer.keys.none.sub"));
        cx.ui.add(card, none.last())?;
    }
    for (n, key) in view.keys.iter().enumerate() {
        key_row(cx, card, n, key, n + 1 == view.keys.len())?;
    }
    Ok(())
}

/// Builds the page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let title = k("app.settings.developer.title");
    pages::head(cx, content, title, k("app.settings.developer.sub"))?;
    let view = cx.state.more.developer.clone();
    let Some(state) = view.state else {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.developer.unavailable"));
        return cx.ui.add(content, bar).map(|_| ());
    };
    if view.asking.is_some() {
        let bar = InfoBar::new(Tone::Info, k("app.settings.developer.asking"))
            .message(k("app.settings.developer.asking.sub"));
        cx.ui.add(content, bar)?;
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.developer.access"),
        Some(state_line(state)),
    )?;
    super::panel::rows_of(cx, card, "sharing", &ROWS)?;
    keys(cx, content)?;
    muted(cx.ui, content, k("app.settings.developer.note"))?;
    Ok(())
}
