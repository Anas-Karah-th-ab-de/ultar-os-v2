//! The trees of the start page, "This device", the hits of the search everywhere and the
//! preview pane (boards ExplorerStart, ExplorerDevice, CompactExplorer; `crate::overview`).

use super::{items, Built};
use crate::action::{Target, SHOW_IN_FOLDER};
use crate::fs::{AreaId, Loc};
use crate::model::{file_kind, FileKind, State};
use crate::overview::Page;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{plain_name, Weight};
use ultar_ui::tokens::{typography, ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, EmptyState, Icon, IconButton, Label, List, ListItem,
    Menu, MenuItem, Progress, Row, Scroll, Text,
};

/// Width of a storage tile (boards ExplorerDevice: 3 in a row).
const TILE: f32 = 5.0 * Space::S48.points();
/// Room around what stands below the name in a phone's storage tile.
const BELOW_NAME: Padding = Padding {
    start: Some(Space::S12),
    end: Some(Space::S12),
    top: None,
    bottom: Some(Space::S12),
};

/// Width of the preview pane (boards: 288 = 6 × 48).
pub const PREVIEW: f32 = 6.0 * Space::S48.points();

pub(super) fn heading(ui: &mut Ui, parent: NodeId, label: Label) -> Result<NodeId, UiError> {
    let spec = TextSpec::new(typography::BODY).weight(Weight::Semibold);
    ui.add(parent, Text::new(label).spec(spec))
}

pub(super) fn muted(ui: &mut Ui, parent: NodeId, label: Label) -> Result<NodeId, UiError> {
    ui.add(parent, Text::new(label).color(ColorRole::TextMuted))
}

/// The scrolling body of a page.
pub(super) fn page(ui: &mut Ui, main: NodeId) -> Result<NodeId, UiError> {
    let scroll = ui.add_sized(main, Scroll::new(), Sizing::grow(1))?;
    let flex = Flex::column()
        .gap(Space::S16)
        .padding(Padding::all(Space::S16));
    ui.add(scroll, flex)
}

/// The icon of a file or folder by its place.
pub(super) fn loc_icon(loc: &Loc, folder: bool) -> IconId {
    if folder {
        return IconId::KindFolder;
    }
    let entry = crate::fs::Entry {
        name: loc.name().unwrap_or_default().to_owned(),
        kind: crate::fs::Kind::File,
        size: 0,
        modified: 0,
        mode: 0,
    };
    match file_kind(&entry) {
        FileKind::Sheet => IconId::KindSheet,
        FileKind::Image => IconId::KindImage,
        FileKind::Audio => IconId::Media,
        FileKind::Video => IconId::Video,
        FileKind::Archive => IconId::Package,
        _ => IconId::KindText,
    }
}

/// Where a place lies, in words: the area and the folders above it.
pub(super) fn where_of(ui: &Ui, s: &State, loc: &Loc) -> String {
    let area = super::area_label(s, &loc.area);
    let mut parts = vec![area.resolve(ui.translator()).into_owned()];
    if let Some(parent) = loc.parent() {
        parts.extend(parent.parts.iter().map(|p| plain_name(p).into_owned()));
    }
    parts.join(" › ")
}

/// The main part for a page that is not a folder.
pub fn build(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    match s.sides.over.page {
        Page::Start => start(ui, b, main, s, compact),
        Page::Device => device(ui, b, main, s, compact),
        Page::Found => found(ui, b, main, s),
        Page::Shared => super::shared::build(ui, b, main, s),
        Page::Folder => Ok(()),
    }
}

/// The start page: pinned folders, then the files used lately (on a phone the storages
/// first, board CompactExplorer).
fn start(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let body = page(ui, main)?;
    if compact {
        tiles(ui, b, body, s, true)?;
    }
    if !s.sides.over.start.pins.is_empty() {
        heading(ui, body, Label::key("files.start.pinned"))?;
        let row = ui.add(body, Flex::row().wrap().gap(Space::S8))?;
        for (i, pin) in s.sides.over.start.pins.iter().enumerate() {
            let label = super::sides::folder_label(s, pin);
            let button = Button::new(label).icon(IconId::KindFolder);
            let id = ui.add(row, button)?;
            b.mark(id, Target::Pin(i));
        }
    }
    heading(ui, body, Label::key("files.start.recent"))?;
    if s.sides.over.start.recent.is_empty() {
        let none = match s.sides.over.start.off {
            true => "files.start.off",
            false => "files.start.none",
        };
        muted(ui, body, Label::key(none))?;
    } else {
        let list = ui.add(
            body,
            List::navigation().name(Label::key("files.start.recent")),
        )?;
        for (i, (loc, when)) in s.sides.over.start.recent.iter().enumerate() {
            let name = loc.name().unwrap_or_default();
            let tr = ui.translator();
            let sub = format!(
                "{} · {}",
                where_of(ui, s, loc),
                items::date(*when, s.outside.date_order, tr)
            );
            let item = ListItem::new(Label::name(name))
                .icon(loc_icon(loc, false))
                .sublabel(Label::data(&sub));
            let id = ui.add(list, item)?;
            let show = MenuItem::new(SHOW_IN_FOLDER, Label::key("files.start.show"));
            ui.set_context_menu(id, Some(Menu::new(vec![show])))?;
            b.mark(id, Target::Recent(i));
        }
    }
    if !compact {
        muted(ui, body, Label::key("files.start.hint"))?;
    }
    Ok(())
}

/// "This device": a tile per storage with how full it is; a drive that can be pulled has
/// "Eject" beside its name. No drive letters.
fn device(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let body = page(ui, main)?;
    heading(ui, body, Label::key("files.device"))?;
    muted(ui, body, Label::key("files.device.hint"))?;
    tiles(ui, b, body, s, compact)?;
    super::outer::device_areas(ui, b, body, s, compact)
}

/// The tile of an encrypted drive that is closed: what it is and how big, "Unlock…".
fn closed_tile(
    ui: &mut Ui,
    b: &mut Built,
    card: NodeId,
    (i, drive): (usize, &crate::service::Closed),
) -> Result<(), UiError> {
    let head = ui.add(card, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    ui.add(head, Icon::new(IconId::Lock))?;
    let name = Text::new(super::closed_label(ui, drive));
    ui.add_sized(head, name, Sizing::grow(1))?;
    muted(ui, card, Label::key("files.locked"))?;
    let button = Button::new(Label::key("files.unlock")).variant(ButtonVariant::Plain);
    let unlock = ui.add(card, button)?;
    b.mark(unlock, Target::Locked(i));
    Ok(())
}

/// The storage tiles: as many beside each other as fit, on a phone two in a row.
fn tiles(
    ui: &mut Ui,
    b: &mut Built,
    body: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let row = Flex::row().wrap().gap(Space::S12);
    let grid = ui.add(body, row.cross(CrossAlign::Stretch))?;
    let sides = 2.0 * Space::S16.points() + Space::S12.points();
    let half = ((ui.size().w - sides) / 2.0).floor();
    let width = Sizing::width(if compact { half } else { TILE });
    let flex = Flex::column().gap(Space::S8);
    let padded = flex.padding(Padding::all(Space::S12));
    for i in 0..s.sides.over.storages.len() {
        // (on a phone the row with the name brings its own room)
        let flex = if compact { flex } else { padded };
        let card = ui.add_sized(grid, Card::new().flex(flex), width)?;
        storage(ui, b, card, s, (i, compact))?;
    }
    for closed in s.sides.over.closed.iter().enumerate() {
        let card = ui.add_sized(grid, Card::new().flex(padded), width)?;
        closed_tile(ui, b, card, closed)?;
    }
    Ok(())
}

/// One storage: its name opens it, how full it is, "Eject" for one that can be pulled – beside
/// the name, on a phone below it (a narrow tile showed "…" instead of the name).
fn storage(
    ui: &mut Ui,
    b: &mut Built,
    card: NodeId,
    s: &State,
    (i, compact): (usize, bool),
) -> Result<(), UiError> {
    let st = &s.sides.over.storages[i];
    let row = || Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let drive = s.drives.iter().position(|d| d.area == st.root);
    let (icon, name) = match drive.and_then(|d| s.drives.get(d)) {
        Some(d) => (super::drive_icon(d), super::drive_label(d)),
        None if compact => (IconId::Device, Label::key("files.device")),
        None => (IconId::Device, Label::key("files.device.own")),
    };
    let head = ui.add(card, row())?;
    let open = if compact {
        let list = List::navigation().name(name.clone());
        let list = ui.add_sized(head, list, Sizing::grow(1))?;
        ui.add(list, ListItem::new(name).icon(icon))?
    } else {
        let open = Button::new(name).icon(icon).variant(ButtonVariant::Quiet);
        ui.add_sized(head, open, Sizing::grow(1))?
    };
    b.mark(open, Target::Volume(i));
    let card = match compact {
        true => ui.add(card, Flex::column().gap(Space::S8).padding(BELOW_NAME))?,
        false => card,
    };
    let measured = st.space.filter(|(total, _)| *total > 0);
    if let Some((total, free)) = measured {
        let used = total.saturating_sub(free) as f32 / total as f32;
        let bar = Progress::new(Label::key("files.device.used")).value(used);
        ui.add(card, bar)?;
    }
    let foot = ui.add(card, row())?;
    if let Some((total, free)) = measured {
        let tr = ui.translator();
        let (free, total) = (
            ultar_i18n::units::format_size(free, tr),
            ultar_i18n::units::format_size(total, tr),
        );
        let key = match compact {
            true => "files.device.free.short",
            false => "files.device.free",
        };
        let text = Label::key_with(key, &[("free", &free), ("total", &total)]);
        let text = Text::new(text).color(ColorRole::TextMuted);
        ui.add_sized(foot, text, Sizing::grow(1))?;
    }
    if let Some(d) = drive.filter(|d| !s.drives[*d].internal) {
        let label = Label::key_with("files.eject", &[("name", &s.drives[d].name)]);
        let at = if compact { foot } else { head };
        let eject = ui.add(at, IconButton::new(IconId::Eject, label))?;
        b.mark(eject, Target::Eject(d));
    }
    Ok(())
}

/// The hits of the search everywhere: name and place; a click shows the item in its folder.
fn found(ui: &mut Ui, b: &mut Built, main: NodeId, s: &State) -> Result<(), UiError> {
    if s.sides.over.found.is_empty() {
        let empty = EmptyState::new(IconId::Search, Label::key("files.empty.search"));
        super::nothing(ui, main, empty)?;
        return Ok(());
    }
    let body = page(ui, main)?;
    let count = Label::key_count(
        "files.found.count",
        "count",
        s.sides.over.found.len() as i64,
    );
    muted(ui, body, count)?;
    let list = ui.add(body, List::navigation().name(Label::key("files.found")))?;
    for (i, (loc, folder)) in s.sides.over.found.iter().enumerate() {
        let item = ListItem::new(Label::name(loc.name().unwrap_or_default()))
            .icon(loc_icon(loc, *folder))
            .sublabel(Label::data(&where_of(ui, s, loc)));
        let id = ui.add(list, item)?;
        b.mark(id, Target::Hit(i));
    }
    Ok(())
}

/// The preview pane at the end side: the selected item's kind, size, date and place, and
/// "Open"; Space opens the quick look.
pub fn preview(ui: &mut Ui, b: &mut Built, row: NodeId, s: &State) -> Result<(), UiError> {
    let flex = Flex::column()
        .gap(Space::S12)
        .padding(Padding::all(Space::S16));
    let pane = ui.add_sized(
        row,
        Card::bar(BarEdge::Start).flex(flex),
        Sizing::width(PREVIEW),
    )?;
    let one = match s.selected.as_slice() {
        [n] => s.item(n),
        _ => None,
    };
    let Some(item) = one else {
        muted(ui, pane, Label::key("files.preview.none"))?;
        return Ok(());
    };
    ui.add(pane, Icon::new(super::item_icon(item)))?;
    heading(ui, pane, Label::name(&item.entry.name))?;
    let tr = ui.translator();
    let kind = tr.t(file_kind(&item.entry).key()).into_owned();
    let mut facts = vec![("files.prop.kind", kind)];
    if item.entry.kind == crate::fs::Kind::File {
        facts.push((
            "files.prop.size",
            ultar_i18n::units::format_size(item.entry.size, tr),
        ));
    }
    facts.push((
        "files.prop.modified",
        items::date(item.entry.modified, s.outside.date_order, tr),
    ));
    if s.folder.area != AreaId::Trash {
        let loc = s
            .folder
            .child(&item.entry.name)
            .unwrap_or_else(|_| s.folder.clone());
        facts.push(("files.prop.place", where_of(ui, s, &loc)));
    }
    for (key, value) in facts {
        ui.add(
            pane,
            Row::new(Label::key(key)).sublabel(Label::data(&value)),
        )?;
    }
    let open = Button::new(Label::key("files.preview.open")).variant(ButtonVariant::Primary);
    let open = ui.add(pane, open)?;
    b.mark(open, Target::PreviewOpen);
    muted(ui, pane, Label::key("files.preview.hint"))?;
    Ok(())
}
