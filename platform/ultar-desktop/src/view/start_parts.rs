//! The parts of the start surface (`view::start`): the pinned grid, "Recent", every app in
//! groups and the footer with the person and the power menu.

use super::start::{quiet, title};
use super::{Target, View};
use crate::model::apps::{self, AppInfo, Category};
use crate::model::history::Record;
use crate::model::start::{self, PER_ROW};
use crate::model::Desktop;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Brick, BrickKind, Button, ButtonVariant, IconButton, Label, List, ListItem, Menu, MenuItem,
};

/// Items of a pinned app's context menu.
pub mod item {
    /// Open (start or raise).
    pub const OPEN: u32 = 1;
    /// Release it from the start surface.
    pub const UNPIN: u32 = 2;
    /// One place towards the start.
    pub const EARLIER: u32 = 3;
    /// One place towards the end.
    pub const LATER: u32 = 4;
}

/// A section's head: its title at the start and, optionally, a quiet button at the end.
fn head(
    view: &mut View,
    body: NodeId,
    key: &str,
    button: Option<(&str, IconId, Target)>,
) -> Result<(), UiError> {
    let flex = Flex::row()
        .cross(CrossAlign::Center)
        .main(MainAlign::SpaceBetween);
    let row = view.ui.add(body, flex)?;
    title(view, row, key)?;
    if let Some((label, icon, target)) = button {
        let b = Button::new(Label::key(label))
            .variant(ButtonVariant::Quiet)
            .icon(icon);
        let id = view.ui.add(row, b)?;
        view.mark(id, target);
    }
    Ok(())
}

/// Cells of `PER_ROW` in rows; `cell` adds one and returns its node.
fn grid<T>(
    view: &mut View,
    body: NodeId,
    list: &[T],
    mut cell: impl FnMut(&mut View, NodeId, &T) -> Result<(), UiError>,
) -> Result<(), UiError> {
    let block = view.ui.add(body, Flex::column().gap(Space::S8))?;
    for chunk in list.chunks(PER_ROW) {
        let row = view.ui.add(block, Flex::row().gap(Space::S8))?;
        for one in chunk {
            cell(view, row, one)?;
        }
        // The columns keep their width in a short last row.
        for _ in chunk.len()..PER_ROW {
            view.ui.add_sized(row, Flex::row(), Sizing::grow(1))?;
        }
    }
    Ok(())
}

/// One app cell; without the launcher (and no window of it) disabled with the reason.
fn app_cell(
    view: &mut View,
    row: NodeId,
    d: &Desktop,
    app: &AppInfo,
    target: Target,
) -> Result<NodeId, UiError> {
    let cell = Brick::new(
        BrickKind::AppCell {
            icon: app.icon,
            running: 0,
            open: false,
        },
        app.label(),
    );
    let id = view.ui.add_sized(row, cell, Sizing::grow(1))?;
    view.mark(id, target);
    let runs = d.windows.iter().any(|w| w.app_id == app.id);
    if !d.presence.launcher && !runs {
        view.ui.set_disabled(id, true)?;
        view.ui
            .set_tooltip(id, Some(Label::key("desk.reason.no_launcher")))?;
    }
    Ok(id)
}

/// The menu of a pinned app: open, release, and – the keyboard's way of ordering – one
/// place earlier or later (absent at the edges).
pub fn pin_menu(d: &Desktop, app: &str) -> Menu {
    let pins = &d.places.start;
    let at = pins.iter().position(|p| p == app).unwrap_or(0);
    let mut items = vec![
        MenuItem::new(item::OPEN, Label::key("desk.menu.open")),
        MenuItem::new(item::UNPIN, Label::key("desk.start.unpin")).separated(),
    ];
    if at > 0 {
        items.push(MenuItem::new(
            item::EARLIER,
            Label::key("desk.start.earlier"),
        ));
    }
    if at + 1 < pins.len() {
        items.push(MenuItem::new(item::LATER, Label::key("desk.start.later")));
    }
    Menu::new(items)
}

/// "Pinned": the person's apps of the start surface (those installed), with "All apps".
pub(super) fn pinned(view: &mut View, body: NodeId, d: &Desktop) -> Result<(), UiError> {
    let all = Some(("desk.start.all", IconId::Forward, Target::StartAll));
    head(view, body, "desk.start.pinned", all)?;
    let pins: Vec<AppInfo> = d
        .places
        .start
        .iter()
        .filter_map(|id| d.catalog.iter().find(|a| &a.id == id))
        .cloned()
        .collect();
    if pins.is_empty() {
        quiet(view, body, "desk.start.no_pins")?;
        return Ok(());
    }
    grid(view, body, &pins, |view, row, app| {
        let id = app_cell(view, row, d, app, Target::StartPin(app.id.clone()))?;
        view.ui.set_context_menu(id, Some(pin_menu(d, &app.id)))?;
        // Dragged onto another pinned app it takes that place.
        view.ui.set_draggable(id, true)?;
        view.ui.set_drop_target(id, true)
    })
}

/// "Recent": the apps, files and Settings pages opened last (from the kept history); the
/// reason when there is nothing to show.
pub(super) fn recent(
    view: &mut View,
    body: NodeId,
    d: &Desktop,
    tr: &Translator,
) -> Result<(), UiError> {
    head(view, body, "desk.start.recent", None)?;
    let kept = d.overview.sources.history;
    let entries = start::recent(&d.overview.history, kept);
    if entries.is_empty() {
        let key = if kept {
            "desk.start.no_recent"
        } else {
            "desk.start.recent_off"
        };
        quiet(view, body, key)?;
        return Ok(());
    }
    let list = view
        .ui
        .add(body, List::new().name(Label::key("desk.start.recent")))?;
    for (i, record) in entries.into_iter().enumerate() {
        let id = view.ui.add(list, recent_item(record, d, tr))?;
        view.mark(id, Target::Recent(i));
    }
    Ok(())
}

fn recent_item(record: &Record, d: &Desktop, tr: &Translator) -> ListItem {
    match record {
        Record::App(id) => {
            let (icon, name) = apps::named(&d.catalog, id);
            let name = Label::data(&name.resolve(tr));
            ListItem::new(name)
                .icon(icon)
                .sublabel(Label::key("desk.ov.group.apps"))
        }
        Record::File(_, name) => ListItem::new(Label::data(name))
            .icon(IconId::KindText)
            .sublabel(Label::key("desk.ov.group.files")),
        Record::Setting(panel) => ListItem::new(Label::key(format!("desk.search.panel.{panel}")))
            .icon(IconId::Gear)
            .sublabel(Label::key("desk.ov.group.settings")),
        Record::Search(text) => ListItem::new(Label::data(text)).icon(IconId::Search),
    }
}

/// "All apps": every app in the language's order, in the groups of the app grid; apps
/// without a group come last under "Other".
pub(super) fn all_apps(
    view: &mut View,
    body: NodeId,
    d: &Desktop,
    tr: &Translator,
) -> Result<(), UiError> {
    let back = Some(("desk.start.back", IconId::Back, Target::StartHome));
    head(view, body, "desk.start.all", back)?;
    let sorted = apps::sorted(&d.catalog, tr);
    let groups = Category::ALL
        .into_iter()
        .map(|c| (c.key(), Some(c)))
        .chain([("desk.start.other", None)]);
    for (key, category) in groups {
        let list: Vec<&AppInfo> = sorted.iter().filter(|a| a.category == category).collect();
        if list.is_empty() {
            continue;
        }
        title(view, body, key)?;
        grid(view, body, &list, |view, row, app| {
            let id = app_cell(view, row, d, app, Target::AppItem(app.id.clone()))?;
            // Dragged out of the card onto the desktop: its shortcut goes there (as from
            // the app grid).
            if !view.ui.is_disabled(id) {
                view.ui.set_draggable(id, true)?;
            }
            view.ui
                .set_context_menu(id, Some(super::apps::menu(d, app)))
        })?;
    }
    Ok(())
}

/// The person (Settings › Accounts) at the start, the power menu at the end.
pub(super) fn footer(
    view: &mut View,
    card: NodeId,
    d: &Desktop,
    user: &str,
) -> Result<(), UiError> {
    view.ui
        .add(card, Brick::new(BrickKind::Rule, Label::data("")))?;
    let flex = Flex::row()
        .cross(CrossAlign::Center)
        .main(MainAlign::SpaceBetween);
    let row = view.ui.add(card, flex)?;
    let name = d.svc.more.account.as_deref().unwrap_or(user);
    let person = Button::new(Label::data(name))
        .variant(ButtonVariant::Quiet)
        .icon(IconId::User);
    let id = view.ui.add(row, person)?;
    view.mark(id, Target::StartUser);
    view.ui
        .set_tooltip(id, Some(Label::key("desk.start.account")))?;
    let power = IconButton::new(IconId::Power, Label::key("desk.qs.power"));
    let id = view.ui.add(row, power)?;
    view.mark(id, Target::Power);
    view.ui.set_tooltip(id, Some(Label::key("desk.qs.power")))
}
