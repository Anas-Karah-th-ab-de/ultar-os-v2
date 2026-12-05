//! The start page of Settings (UI plan §3.4, L6d): a greeting with the person's name, six
//! cards with the state of the network, sound, look, security, updates and storage – each
//! opens its area –, and the last changes with "Take back" and "Show all".

use super::{content_width, k, muted, section, title, Cx};
use crate::action::Act;
use crate::areas::{index_of, AREAS};
use crate::i18n::label;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Card, InfoBar, Label, List, ListItem, Tone};

/// The areas of the cards in order (the network card may stand for the cable instead).
pub const CARDS: [&str; 6] = [
    "wifi",
    "sound",
    "appearance",
    "privacy",
    "updates",
    "storage",
];
/// Changes the start page lists.
pub const LAST_CHANGES: usize = 5;
/// Narrowest card.
const CARD_MIN: f32 = 220.0;

/// Builds the start page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    title(cx, content, greeting(cx))?;
    muted(cx.ui, content, k("app.settings.home.sub"))?;
    cards(cx, content)?;
    last_changes(cx, content)
}

/// "Hello, Anas" with the name the sign-in screen shows; without one, a plain greeting.
fn greeting(cx: &Cx<'_>) -> Label {
    let me = cx.state.more.users.iter().find(|u| u.current);
    let name = me.map(|u| {
        if u.display_name.is_empty() {
            u.name.as_str()
        } else {
            u.display_name.as_str()
        }
    });
    match name {
        Some(name) => Label::key_with("app.settings.home.hello", &[("name", name)]),
        None => k("app.settings.home.hello.anon"),
    }
}

/// Columns of the card grid for the page's width.
fn columns(width: f32) -> usize {
    let gap = Space::S16.points();
    (1..=3)
        .rev()
        .find(|&n| n as f32 * CARD_MIN + (n as f32 - 1.0) * gap <= width)
        .unwrap_or(1)
}

fn cards(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let width = content_width(cx.ui);
    let n = columns(width);
    let gap = Space::S16.points();
    let card_w = ((width - (n as f32 - 1.0) * gap) / n as f32).floor();
    // the cards of one line are equally high (the updates card may carry a button)
    let flex = Flex::row()
        .wrap()
        .gap(Space::S16)
        .cross(CrossAlign::Stretch);
    let grid = cx.ui.add(content, flex)?;
    for id in CARDS {
        let id = if id == "wifi" {
            super::state_line::network_area(cx.state)
        } else {
            id
        };
        if let Some(area) = index_of(id) {
            card(cx, grid, area, Sizing::width(card_w))?;
        }
    }
    Ok(())
}

/// One card: the area's icon and name, its state; the security card's mark, the updates
/// card's next step.
fn card(cx: &mut Cx<'_>, grid: NodeId, area: usize, sizing: Sizing) -> Result<(), UiError> {
    let a = AREAS[area];
    let card = cx.ui.add_sized(grid, Card::new(), sizing)?;
    let list = cx.ui.add(card, List::new().name(k(&a.label_key())))?;
    let line = super::state_line::line(cx.tr, cx.state, a.id)
        .unwrap_or_else(|| k("app.settings.summary.no_service"));
    let item = ListItem::new(k(&a.label_key())).icon(a.icon).sublabel(line);
    let item = cx.act(list, item, Act::HomeCard(area))?;
    if a.id == "privacy" {
        super::security::card_mark(cx, item)?;
    }
    if a.id == "updates" {
        update_step(cx, card)?;
    }
    Ok(())
}

/// The next step of a release the updater found, as on the Updates page.
fn update_step(cx: &mut Cx<'_>, card: NodeId) -> Result<(), UiError> {
    let phase = cx.state.drivers.firmware.as_ref();
    let step = match phase.filter(|(_, e)| e.is_none()).map(|(p, _)| p.as_str()) {
        Some("update.state.available" | "update.state.paused") => {
            ("app.settings.updates.download", Act::UpdateDownload)
        }
        Some("update.state.staged") => ("app.settings.home.updates.install", Act::UpdateInstall),
        _ => return Ok(()),
    };
    let padding = Padding::symmetric(Space::S16, Space::S8);
    let row = cx.ui.add(card, Flex::row().padding(padding))?;
    let button = Button::new(k(step.0)).variant(ButtonVariant::Primary);
    cx.act(row, button, step.1)?;
    Ok(())
}

/// The last changes with "Take back", and "Show all".
fn last_changes(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    if let Some(error) = cx.state.more.security.history_error.clone() {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.history.unavailable"))
            .message(label(&error, cx.tr));
        cx.ui.add(content, bar)?;
        return Ok(());
    }
    let (card, header) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.home.changes"),
        None,
    )?;
    cx.act(
        header,
        Button::new(k("app.settings.home.changes.all")),
        Act::OpenHistory,
    )?;
    super::security::history_rows(cx, card, LAST_CHANGES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_has_as_many_columns_as_fit() {
        assert_eq!(columns(1000.0), 3);
        assert_eq!(columns(500.0), 2);
        assert_eq!(columns(300.0), 1);
        assert_eq!(columns(0.0), 1);
    }
}
