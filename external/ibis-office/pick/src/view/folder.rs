//! The folder: the heading, "Up" and the breadcrumbs, then the entries or the state the
//! folder is in (no area granted, cannot be read, empty, nothing of the kind asked for).

use super::{place_label, places, Built};
use crate::action::Target;
use crate::kind::{kind_key, COLUMNS};
use crate::place::{Entry, MAX_ENTRIES};
use crate::state::State;
use ultar_bus::messages::volumes_names::called;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{typography, ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, EmptyState, Icon, IconButton, InfoBar, Label, Scroll, Table, Text, Tone,
};

/// Breadcrumbs shown besides the area: the folders nearest to the one shown.
const CRUMBS: usize = 2;

/// The heading and the row with "Up" and the breadcrumbs.
pub fn header(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let flex = Flex::column()
        .padding(Padding::all(Space::S12))
        .gap(Space::S8);
    let head = ui.add(main, flex)?;
    let title = TextSpec::title(TypeSize::S17).weight(Weight::Semibold);
    ui.add(
        head,
        Text::new(Label::key(crate::update::title_key(s))).spec(title),
    )?;
    if compact {
        places::select(ui, b, head, s)?;
    }
    let Some(folder) = &s.folder else {
        return Ok(());
    };
    let row = Flex::row().gap(Space::S4).cross(CrossAlign::Center);
    let row = ui.add(head, row)?;
    let up = ui.add(
        row,
        IconButton::new(IconId::Back, Label::key("office-pick.up")),
    )?;
    ui.set_disabled(up, folder.parts.is_empty())?;
    b.mark(up, Target::Up);
    let area = s.places.get(folder.root).map_or("", String::as_str);
    let depth = folder.parts.len();
    crumb(ui, b, row, place_label(area), 0, depth == 0)?;
    let first = depth.saturating_sub(CRUMBS);
    if first > 0 {
        between(ui, row)?;
        ui.add(
            row,
            Icon::new(IconId::More).small().color(ColorRole::TextMuted),
        )?;
    }
    for (i, part) in folder.parts.iter().enumerate().skip(first) {
        between(ui, row)?;
        let label = match i {
            0 if s.on_drives() => drive_label(ui, s, part),
            _ => Label::data(part),
        };
        crumb(ui, b, row, label, i + 1, i + 1 == depth)?;
    }
    Ok(())
}

/// The drive in the folder `name`, as the person knows it.
fn drive_label(ui: &Ui, s: &State, name: &str) -> Label {
    Label::data(&called(s.drives.at(name), ui.translator()))
}

fn between(ui: &mut Ui, row: NodeId) -> Result<(), UiError> {
    let arrow = Icon::new(IconId::Forward)
        .small()
        .color(ColorRole::TextMuted);
    ui.add(row, arrow).map(|_| ())
}

/// One step of the breadcrumbs: a button, or (the folder shown) its name.
fn crumb(
    ui: &mut Ui,
    b: &mut Built,
    row: NodeId,
    label: Label,
    depth: usize,
    here: bool,
) -> Result<(), UiError> {
    if here {
        let spec = TextSpec::new(typography::BODY).weight(Weight::Semibold);
        ui.add(row, Text::new(label).spec(spec))?;
    } else {
        let id = ui.add(row, Button::new(label).variant(ButtonVariant::Quiet))?;
        b.mark(id, Target::Crumb(depth));
    }
    Ok(())
}

/// The entries, or the state of the folder.
pub fn body(ui: &mut Ui, b: &mut Built, main: NodeId, s: &State) -> Result<(), UiError> {
    if s.folder.is_none() {
        let none = EmptyState::new(IconId::Lock, Label::key("office-pick.none.title"))
            .message(Label::key("office-pick.none.message"));
        ui.add_sized(main, none, Sizing::grow(1))?;
        return Ok(());
    }
    if let Some(e) = s.shown.error {
        return failed(ui, b, main, e);
    }
    if s.shown.truncated {
        let wrap = ui.add(main, Flex::column().padding(Padding::all(Space::S12)))?;
        let title = Label::key_count("office-pick.truncated", "count", MAX_ENTRIES as i64);
        ui.add(wrap, InfoBar::new(Tone::Warning, title))?;
    }
    if s.shown.entries.is_empty() {
        let key = if s.shown.filtered > 0 {
            "office-pick.empty.filtered"
        } else {
            "office-pick.empty.folder"
        };
        let empty = EmptyState::new(IconId::KindFolder, Label::key(key));
        ui.add_sized(main, empty, Sizing::grow(1))?;
        return Ok(());
    }
    table(ui, b, main, s)
}

/// The entries as a table: name and kind. One node however many rows there are; only the
/// rows in view are painted.
fn table(ui: &mut Ui, b: &mut Built, main: NodeId, s: &State) -> Result<(), UiError> {
    let columns = COLUMNS.iter().map(|(key, _)| Label::key(*key)).collect();
    let name = |e: &Entry| match s.lists_drives() {
        true => drive_label(ui, s, &e.name),
        false => Label::data(&e.name),
    };
    let rows = s.shown.entries.iter();
    let rows = rows.map(|e| vec![name(e), Label::key(kind_key(e))]);
    let rows = rows.collect();
    let mut t = Table::new(Label::key("office-pick.items"), columns).rows(rows);
    t.sort = COLUMNS
        .iter()
        .position(|(_, by)| *by == s.sort.by)
        .map(|column| (column, s.sort.ascending));
    let marked: Vec<usize> = s
        .shown
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| s.selected.contains(&e.name))
        .map(|(row, _)| row)
        .collect();
    t.selected = marked.first().copied();
    if s.is_multiple() {
        t = t.multi();
    }
    let scroll = ui.add_sized(main, Scroll::new(), Sizing::grow(1))?;
    let id = ui.add(scroll, t)?;
    if s.is_multiple() {
        ui.set_selected_rows(id, &marked)?;
    }
    b.items = Some(b.mark(id, Target::Items));
    b.rows = s.shown.entries.iter().map(|e| e.name.clone()).collect();
    Ok(())
}

/// The folder could not be read: what happened, what to do, "Try again".
fn failed(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    e: crate::place::FsError,
) -> Result<(), UiError> {
    let flex = Flex::column()
        .padding(Padding::all(Space::S12))
        .gap(Space::S12);
    let wrap = ui.add_sized(main, flex, Sizing::grow(1))?;
    let bar = InfoBar::new(Tone::Danger, Label::key(e.key())).message(Label::key(e.hint_key()));
    ui.add(wrap, bar)?;
    let row = ui.add(wrap, Flex::row().main(MainAlign::End))?;
    let retry = ui.add(row, Button::new(Label::key("office-pick.retry")))?;
    b.mark(retry, Target::Retry);
    Ok(())
}
