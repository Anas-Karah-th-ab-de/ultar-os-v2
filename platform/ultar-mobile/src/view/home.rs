//! The home screen, after the phone of the first Ultar OS: the search at the top, brand mark
//! and dot-matrix clock with the date line and the Hijri date, the cards "next" and "device",
//! the app grid in pages with dots, and the favourites row at the bottom (the dock). Recent
//! apps come up with a swipe from the bottom edge.

use super::{app_label, bars, clock, metrics, Builder};
use crate::click::Click;
use crate::model::apps::{self, App};
use crate::model::home::{Folder, Item, FOLDER_KEY};
use crate::model::Mobile;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Brick, BrickKind, Card, IconButton, Label, Menu, MenuItem, Progress, Text,
};

/// Height of the home screen's clock (points).
pub const CLOCK_HEIGHT: f32 = 48.0;

/// Builds the body of the home screen.
pub fn body(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    let main = Flex::column()
        .padding(Padding::symmetric(Space::S16, Space::S8))
        .gap(b.built.fit.gap());
    let main = b.flex(root, main, Sizing::grow(1))?;
    search(b, main, m)?;
    header(b, main, m)?;
    cards(b, main, m)?;
    grid(b, main, m)?;
    dock(b, main, m)?;
    Ok(())
}

/// Brand mark at the start, the clock and the date lines at the end.
fn header(b: &mut Builder<'_>, parent: NodeId, m: &Mobile) -> Result<(), UiError> {
    let row = b.flex(
        parent,
        Flex::row()
            .main(MainAlign::SpaceBetween)
            .cross(CrossAlign::Start),
        Sizing::AUTO,
    )?;
    let mark = Brick::new(BrickKind::Mark { points: 48 }, Label::key("mobile.brand"));
    b.add(row, mark, Sizing::AUTO)?;
    let Some(now) = m.now else {
        return Ok(());
    };
    let col = b.flex(
        row,
        Flex::column().cross(CrossAlign::End).gap(Space::S4),
        Sizing::grow(1),
    )?;
    let tr = b.ui.translator().clone();
    let time = now.dial();
    let (area, width) = clock::area(&time, &now.clock(&tr), CLOCK_HEIGHT);
    let id = b.add(col, area, Sizing::width(width).with_height(CLOCK_HEIGHT))?;
    b.built.clocks.push((id, time));
    let line = match now.hijri_line(&tr) {
        hijri if hijri.is_empty() => now.date_line(&tr),
        hijri => format!("{} · {hijri}", now.date_line(&tr)),
    };
    // a long date wraps instead of being cut (S29)
    let text = Text::new(Label::data(&line))
        .spec(TextSpec::new(TypeSize::S13).overflow(Overflow::Wrap))
        .align(ultar_ui::text::TextAlign::End)
        .color(ColorRole::TextMuted);
    b.add(col, text, Sizing::AUTO)?;
    Ok(())
}

/// The two cards: the next appointment and the device (processor, memory, battery). They make
/// room for a notice where the apps would have to.
fn cards(b: &mut Builder<'_>, parent: NodeId, m: &Mobile) -> Result<(), UiError> {
    if !b.built.fit.cards {
        return Ok(());
    }
    let row = b.flex(parent, Flex::row().gap(Space::S8), Sizing::AUTO)?;
    b.built.beside.cards = Some(row);
    let inner = Flex::column()
        .padding(Padding::all(Space::S12))
        .gap(Space::S4);
    let next = b.add(row, Card::new().flex(inner), Sizing::grow(1))?;
    b.add(next, small(Label::key("mobile.card.next")), Sizing::AUTO)?;
    let what = match &m.status.next {
        Some(n) => Label::data(n),
        None => Label::key("mobile.card.nothing"),
    };
    let spec = TextSpec::new(TypeSize::S15)
        .weight(Weight::Semibold)
        .overflow(Overflow::Ellipsis);
    b.add(next, Text::new(what).spec(spec), Sizing::AUTO)?;
    b.add(
        next,
        small(Label::key("mobile.card.calendar")),
        Sizing::AUTO,
    )?;

    let device = b.add(row, Card::new().flex(inner), Sizing::grow(1))?;
    b.add(
        device,
        small(Label::key("mobile.card.device")),
        Sizing::AUTO,
    )?;
    let mut lines = vec![
        ("mobile.card.cpu", Some(m.status.cpu)),
        ("mobile.card.ram", Some(m.status.ram)),
    ];
    if m.hardware.battery {
        lines.push(("mobile.card.battery", m.status.battery));
    }
    for (key, value) in lines {
        let line = b.flex(
            device,
            Flex::row().gap(Space::S8).cross(CrossAlign::Center),
            Sizing::AUTO,
        )?;
        // a fixed column: a longer word ends with "…" (S29)
        let name =
            small(Label::key(key)).spec(TextSpec::new(TypeSize::S13).overflow(Overflow::Ellipsis));
        b.add(line, name, Sizing::width(Space::S48.points()))?;
        let mut bar = Progress::new(Label::key(key));
        if let Some(v) = value {
            bar = bar.value(f32::from(v.min(100)) / 100.0);
        }
        b.add(line, bar, Sizing::grow(1))?;
    }
    Ok(())
}

/// The search entry (opens the search) and beside it the way to the assistant: its page while it
/// runs or a model for it can be had, else voice search – that button is there only while the
/// launcher lists the assistant as an app; without it the tap asked the launcher for an app it
/// does not have, and nothing happened.
fn search(b: &mut Builder<'_>, parent: NodeId, m: &Mobile) -> Result<(), UiError> {
    let row = b.flex(
        parent,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let voice = m.app(apps::ASSISTANT).is_some();
    let helper = !voice && m.status.helper.offered(&m.status.assistant);
    let mut width = b.screen().w - 2.0 * Space::S16.points();
    if voice || helper {
        width -= super::TOUCH + Space::S8.points();
    }
    let pill = Brick::new(BrickKind::SearchPill { width }, Label::key("mobile.search"));
    b.click(row, pill, Sizing::grow(1), Click::Search)?;
    if voice {
        let mic = IconButton::new(IconId::Mic, Label::key("mobile.voice"));
        b.click(row, mic, Sizing::AUTO, Click::Voice)?;
    }
    if helper {
        let page = IconButton::new(IconId::Spark, Label::key("mobile.helper.title"));
        b.click(row, page, Sizing::AUTO, Click::Helper)?;
    }
    Ok(())
}

/// One page of the app grid (apps and folders), its dots and "All apps".
fn grid(b: &mut Builder<'_>, parent: NodeId, m: &Mobile) -> Result<(), UiError> {
    let all = m.grid_items();
    let pages = apps::pages(&all, b.built.fit.per_page());
    let page = m.launcher.page.min(pages.len().saturating_sub(1));
    let area = b.flex(parent, Flex::column().gap(Space::S8), Sizing::grow(1))?;
    b.built.grid = Some(area);
    let shown = pages.get(page).copied().unwrap_or(&[]);
    item_rows(b, area, shown, m)?;
    let row = b.flex(
        parent,
        Flex::row().cross(CrossAlign::Center).gap(Space::S8),
        Sizing::AUTO,
    )?;
    let dots = b.flex(row, Flex::column(), Sizing::grow(1))?;
    bars::dots(b, dots, pages.len(), page)?;
    let every = IconButton::new(IconId::Apps, Label::key("mobile.apps.all"));
    b.click(row, every, Sizing::AUTO, Click::AllApps)?;
    Ok(())
}

/// Rows of the grid's places: apps (with their menu) and folders.
fn item_rows(
    b: &mut Builder<'_>,
    parent: NodeId,
    items: &[Item],
    m: &Mobile,
) -> Result<(), UiError> {
    let sizing = Sizing::grow(1).with_height(b.built.fit.cell());
    for chunk in items.chunks(metrics::COLUMNS) {
        let row = b.flex(parent, Flex::row().gap(Space::S8), Sizing::AUTO)?;
        for item in chunk {
            match item {
                Item::App(app) => {
                    app_cell(b, (row, sizing), app, m, Place::Grid)?;
                }
                Item::Folder(f) => {
                    let cell = Brick::new(
                        BrickKind::PhoneCell {
                            icon: IconId::Folder,
                            open: false,
                        },
                        folder_label(f),
                    );
                    let id = b.click(row, cell, sizing, Click::Folder(f.id))?;
                    // an app dragged onto it goes in
                    b.ui.set_drop_target(id, true)?;
                }
            }
        }
        for _ in chunk.len()..metrics::COLUMNS {
            b.spacer(row)?;
        }
    }
    Ok(())
}

/// The name of a folder (its own, or "Folder <n>").
pub fn folder_label(f: &Folder) -> Label {
    if f.name.trim().is_empty() {
        Label::key_with(FOLDER_KEY, &[("number", &f.id.to_string())])
    } else {
        Label::data(&f.name)
    }
}

/// Where an app's cell stands (its menu differs).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The grid of the home screen.
    Grid,
    /// The favourites row.
    Dock,
    /// An open folder.
    Folder,
    /// "All apps" or the search (no arranging there).
    List,
}

/// The menu of an app (long press): open, favourites, earlier/later, folders.
pub fn app_menu(app: &App, m: &Mobile, place: Place) -> Menu {
    use crate::model::home::{menu, MAX_DOCK, MAX_FOLDERS};
    let l = &m.launcher;
    let mut items = vec![MenuItem::new(menu::OPEN, Label::key("mobile.menu.open"))];
    if l.dock.iter().any(|d| d == &app.id) {
        items.push(MenuItem::new(
            menu::FROM_DOCK,
            Label::key("mobile.menu.from_dock"),
        ));
    } else {
        let mut to = MenuItem::new(menu::TO_DOCK, Label::key("mobile.menu.to_dock"));
        if l.dock.len() >= MAX_DOCK {
            to = to.disabled();
        }
        items.push(to);
    }
    match place {
        Place::Grid => {
            items.push(MenuItem::new(
                menu::EARLIER,
                Label::key("mobile.menu.earlier"),
            ));
            items.push(MenuItem::new(menu::LATER, Label::key("mobile.menu.later")));
            let mut new = MenuItem::new(menu::NEW_FOLDER, Label::key("mobile.menu.new_folder"));
            if l.layout.folders.len() >= MAX_FOLDERS {
                new = new.disabled();
            }
            items.push(new);
            for (i, f) in l.layout.folders.iter().enumerate() {
                let label = if f.name.trim().is_empty() {
                    let number = f.id.to_string();
                    Label::key_with("mobile.menu.into.numbered", &[("number", &number)])
                } else {
                    Label::key_with("mobile.menu.into", &[("folder", &f.name)])
                };
                items.push(MenuItem::new(menu::INTO + i as u32, label));
            }
        }
        Place::Folder => items.push(MenuItem::new(menu::OUT, Label::key("mobile.menu.out"))),
        Place::Dock | Place::List => {}
    }
    // as `apps.app` of the desktop (CLICKS `mobile.app`): details and removal open the app's
    // page in the Store, which holds the right to uninstall; an app of the system stays
    items.push(MenuItem::new(menu::DETAILS, Label::key("mobile.menu.details")).separated());
    let remove = MenuItem::new(menu::REMOVE, Label::key("mobile.menu.remove")).danger();
    items.push(if app.key.is_some() {
        remove.disabled()
    } else {
        remove
    });
    Menu::new(items)
}

/// One app cell with its menu; on the grid, in the favourites row and in a folder it can be
/// dragged to another place and takes dragged apps (`model::drag`).
pub fn app_cell(
    b: &mut Builder<'_>,
    (row, sizing): (NodeId, Sizing),
    app: &App,
    m: &Mobile,
    place: Place,
) -> Result<NodeId, UiError> {
    let cell = Brick::new(
        BrickKind::PhoneCell {
            icon: app.icon,
            open: false,
        },
        super::grid_label(app),
    );
    let id = b.click(row, cell, sizing, Click::App(app.id.clone()))?;
    b.ui.set_context_menu(id, Some(app_menu(app, m, place)))?;
    if place != Place::List {
        b.ui.set_draggable(id, true)?;
        b.ui.set_drop_target(id, true)?;
    }
    Ok(id)
}

/// Rows of app cells with four equal columns (short rows keep their columns).
pub fn cell_rows(b: &mut Builder<'_>, parent: NodeId, apps: &[App]) -> Result<(), UiError> {
    for chunk in apps.chunks(metrics::COLUMNS) {
        let row = b.flex(parent, Flex::row().gap(Space::S8), Sizing::AUTO)?;
        for app in chunk {
            let cell = Brick::new(
                BrickKind::PhoneCell {
                    icon: app.icon,
                    open: false,
                },
                super::grid_label(app),
            );
            b.click(row, cell, Sizing::grow(1), Click::App(app.id.clone()))?;
        }
        for _ in chunk.len()..metrics::COLUMNS {
            b.spacer(row)?;
        }
    }
    Ok(())
}

/// Rows of app cells, each with its menu for `place`.
pub fn menu_rows(
    b: &mut Builder<'_>,
    parent: NodeId,
    apps: &[App],
    m: &Mobile,
    place: Place,
) -> Result<(), UiError> {
    for chunk in apps.chunks(metrics::COLUMNS) {
        let row = b.flex(parent, Flex::row().gap(Space::S8), Sizing::AUTO)?;
        for app in chunk {
            app_cell(b, (row, Sizing::grow(1)), app, m, place)?;
        }
        for _ in chunk.len()..metrics::COLUMNS {
            b.spacer(row)?;
        }
    }
    Ok(())
}

/// The favourites row (dock): the four apps that stay on every page.
fn dock(b: &mut Builder<'_>, parent: NodeId, m: &Mobile) -> Result<(), UiError> {
    let flex = Flex::row()
        .main(MainAlign::SpaceBetween)
        .cross(CrossAlign::Center)
        .padding(Padding::symmetric(Space::S8, Space::S8));
    let card = b.add(parent, Card::new().dock().flex(flex), Sizing::AUTO)?;
    b.ui.set_drop_target(card, true)?;
    b.built.dock = Some(card);
    for app in m.dock_apps() {
        let tile = Brick::new(
            BrickKind::Tile {
                icon: app.icon,
                running: 0,
                active: false,
            },
            app_label(app),
        );
        let id = b.click(card, tile, Sizing::AUTO, Click::App(app.id.clone()))?;
        b.ui.set_context_menu(id, Some(app_menu(app, m, Place::Dock)))?;
        b.ui.set_draggable(id, true)?;
        b.ui.set_drop_target(id, true)?;
    }
    Ok(())
}

/// Small muted text.
pub fn small(label: Label) -> Text {
    Text::new(label)
        .spec(TextSpec::new(TypeSize::S13))
        .color(ColorRole::TextMuted)
}

/// Small muted text that wraps (explanations, hints).
pub fn small_wrap(label: Label) -> Text {
    small(label).spec(TextSpec::new(TypeSize::S13).overflow(Overflow::Wrap))
}
