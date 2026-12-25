//! The tab strip (closable tabs as in the browser, "New tab" at its end) and the two sides
//! of the window: each side has a head with its folder; the other side lists its items
//! (a click there brings it to the front, see [`crate::panes`]).

use super::{item_icon, items, Built};
use crate::action::Target;
use crate::fs::Loc;
use crate::model::{Dual, State, ViewMode};
use crate::overview::Page;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Length, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{typography, ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, EmptyState, IconButton, Label, List, ListItem, Scroll,
    Table, Text,
};

/// Height of the tab strip: 48 and its line (as the browser's strip).
pub const STRIP: f32 = 49.0;
/// Height of the head of a side.
pub const HEAD: f32 = 2.0 * Space::S16.points();
/// Longest tab label in characters.
pub const MAX_TAB_LABEL: usize = 24;

/// The name of a folder as the window shows it.
pub fn folder_label(s: &State, loc: &Loc) -> Label {
    match loc.name() {
        Some(name) => Label::data(name),
        None => super::area_label(s, &loc.area),
    }
}

/// What a tab is called and its symbol: a page by its title, else the folder.
fn tab_label(s: &State, (page, loc): (Page, &Loc)) -> (Label, IconId) {
    if let Some(key) = page.title() {
        let icon = match page {
            Page::Start => IconId::Clock,
            Page::Found => IconId::Search,
            _ => IconId::Device,
        };
        return (Label::key(key), icon);
    }
    (short_label(s, loc), IconId::KindFolder)
}

fn short_label(s: &State, loc: &Loc) -> Label {
    match loc.name() {
        Some(name) if name.chars().count() > MAX_TAB_LABEL => {
            let cut: String = name.chars().take(MAX_TAB_LABEL - 1).collect();
            Label::data(&format!("{cut}…"))
        }
        _ => folder_label(s, loc),
    }
}

/// The strip of the tabs of the side in front.
pub fn tab_strip(ui: &mut Ui, b: &mut Built, main: NodeId, s: &State) -> Result<(), UiError> {
    let flex = Flex::row()
        .cross(CrossAlign::Start)
        .gap(Space::S4)
        .padding(Padding {
            start: Some(Space::S8),
            end: Some(Space::S8),
            top: Some(Space::S8),
            bottom: None,
        });
    let strip = ui.add_sized(
        main,
        Card::region(ColorRole::Raised, BarEdge::Bottom).flex(flex),
        Sizing {
            width: Length::Auto,
            height: Length::Points(STRIP),
            grow: 0,
        },
    )?;
    let front = crate::panes::current(s);
    for (i, folder) in crate::panes::tab_folders(s).into_iter().enumerate() {
        let shown = i == front;
        let chip = ui.add(
            strip,
            Card::chip(shown).flex(Flex::row().cross(CrossAlign::Center)),
        )?;
        let (label, icon) = tab_label(s, folder);
        let mut tab = Button::new(label.clone()).icon(icon);
        tab.variant = ButtonVariant::Tab(shown);
        let id = ui.add(chip, tab)?;
        b.mark(id, Target::Tab(i));
        let name = label.resolve(ui.translator()).into_owned();
        let close = IconButton::new(
            IconId::Close,
            Label::key_with("files.tab.close", &[("name", &name)]),
        );
        let close = ui.add(chip, close)?;
        b.mark(close, Target::CloseTab(i));
        ui.add_sized(
            chip,
            Flex::row(),
            Sizing::width(ultar_ui::tokens::size::BORDER),
        )?;
    }
    let new = ui.add(
        strip,
        IconButton::new(IconId::Plus, Label::key("files.tab.new")),
    )?;
    b.mark(new, Target::NewTab);
    Ok(())
}

/// The head of a side: its folder; the side in front stands out, the other is a button
/// that brings it to the front.
pub fn head(
    ui: &mut Ui,
    b: &mut Built,
    side: NodeId,
    (s, folder): (&State, &Loc),
    front: bool,
) -> Result<(), UiError> {
    let flex = Flex::row().cross(CrossAlign::Center).padding(Padding {
        start: Some(Space::S12),
        end: Some(Space::S12),
        top: None,
        bottom: None,
    });
    let fill = if front {
        ColorRole::Raised
    } else {
        ColorRole::Surface
    };
    let bar = ui.add_sized(
        side,
        Card::region(fill, BarEdge::Bottom).flex(flex),
        Sizing::AUTO.with_height(HEAD),
    )?;
    if front {
        let spec = TextSpec::new(typography::BODY).weight(Weight::Semibold);
        ui.add(bar, Text::new(folder_label(s, folder)).spec(spec))?;
    } else {
        let name = Button::new(folder_label(s, folder))
            .icon(IconId::KindFolder)
            .variant(ButtonVariant::Quiet);
        let id = ui.add(bar, name)?;
        b.mark(id, Target::OtherSide);
        ui.add_sized(bar, Flex::row(), Sizing::grow(1))?;
        let activate = Button::new(Label::key("files.side.activate")).variant(ButtonVariant::Quiet);
        let activate = ui.add(bar, activate)?;
        b.mark(activate, Target::ActivateSide);
    }
    Ok(())
}

/// The items of the other side: its grid or table, without menus.
pub fn other(
    ui: &mut Ui,
    b: &mut Built,
    side: NodeId,
    d: &Dual,
    order: ultar_i18n::datefmt::DateOrder,
) -> Result<(), UiError> {
    let p = &d.pane;
    if let Some(e) = p.error {
        let empty = EmptyState::new(IconId::Warning, Label::key(e.key()));
        ui.add_sized(side, empty, Sizing::grow(1))?;
        return Ok(());
    }
    let shown = crate::update::visible_of(&p.items, None, p.look.sort);
    if shown.is_empty() {
        let empty = EmptyState::new(IconId::KindFolder, Label::key("files.empty.folder"));
        ui.add_sized(side, empty, Sizing::grow(1))?;
        return Ok(());
    }
    let scroll = ui.add_sized(side, Scroll::new(), Sizing::grow(1))?;
    let names: Vec<String> = shown
        .iter()
        .map(|&i| p.items[i].entry.name.clone())
        .collect();
    let marked: Vec<usize> = (0..names.len())
        .filter(|&r| p.selected.contains(&names[r]))
        .collect();
    match p.look.view {
        ViewMode::List => {
            let rows = items::rows_of(ui, &p.items, &shown, order);
            let columns = items::COLUMNS.iter().map(|c| Label::key(*c)).collect();
            let t = Table::new(Label::key("files.other"), columns).rows(rows);
            let id = ui.add(scroll, t)?;
            b.mark(id, Target::OtherSide);
            ui.set_selected_rows(id, &marked)?;
        }
        ViewMode::Grid => {
            let mut list = List::new().name(Label::key("files.other"));
            list.flex = Flex::row()
                .wrap()
                .gap(Space::S8)
                .padding(Padding::all(Space::S12));
            let list = ui.add(scroll, list)?;
            for (row, &i) in shown.iter().enumerate() {
                let item = &p.items[i];
                let mut tile = ListItem::new(Label::data(&item.entry.name))
                    .icon(item_icon(item))
                    .tile();
                if marked.contains(&row) {
                    tile = tile.selected();
                }
                let id = ui.add(list, tile)?;
                b.mark(id, Target::OtherItem(item.entry.name.clone()));
                ui.set_drop_target(id, item.entry.kind == crate::fs::Kind::Folder)?;
            }
        }
    }
    b.other_rows = names;
    Ok(())
}
