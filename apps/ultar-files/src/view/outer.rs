//! The trees of the outer places (boards ExplorerStart, ExplorerDevice; `crate::outer`): the
//! sidebar's "Separated areas" and "Shared and my devices" and the areas on "This device" with
//! the switch "Show all data".

use super::overview::{heading, muted};
use super::Built;
use crate::action::{Command, Target};
use crate::fs::AreaId;
use crate::model::State;
use crate::outer::{app_name, kind_icon, kind_key};
use crate::overview::Page;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Card, InfoBar, Label, List, ListItem, MenuItem, Switch, Text, Tone};

/// Width of an area tile on "This device" (boards: two in a row).
const TILE: f32 = 7.5 * Space::S48.points();

/// The small heading of a section of the sidebar (boards: 12 semibold, 8/12/4).
fn section(ui: &mut Ui, list: NodeId, key: &str) -> Result<(), UiError> {
    let pad = Padding {
        start: Some(Space::S12),
        end: Some(Space::S12),
        top: Some(Space::S8),
        bottom: Some(Space::S4),
    };
    let head = ui.add(list, Flex::row().padding(pad))?;
    let spec = TextSpec::new(TypeSize::S13).weight(Weight::Semibold);
    let text = Text::new(Label::key(key)).spec(spec);
    ui.add(head, text.color(ColorRole::TextMuted))?;
    Ok(())
}

/// The sidebar's sections "Separated areas" and "Shared and my devices" (board ExplorerStart).
pub fn sidebar(ui: &mut Ui, b: &mut Built, list: NodeId, s: &State) -> Result<(), UiError> {
    if s.outside.pick.is_some() {
        return Ok(());
    }
    let in_folder = s.sides.over.page == Page::Folder;
    if !s.outside.outer.areas.is_empty() {
        section(ui, list, "files.areas")?;
    }
    for (i, area) in s.outside.outer.areas.iter().enumerate() {
        let mut item = ListItem::new(Label::data(&app_name(&area.app))).icon(kind_icon(area.kind));
        if in_folder && s.folder.area == AreaId::Separate(area.app.clone()) {
            item = item.selected();
        }
        let id = ui.add(list, item)?;
        b.mark(id, Target::Area(i));
    }
    section(ui, list, "files.outside")?;
    let mut shared = ListItem::new(Label::key("files.shared")).icon(IconId::Sharing);
    if s.sides.over.page == Page::Shared {
        shared = shared.selected();
    }
    let id = ui.add(list, shared)?;
    b.mark(id, Target::SharedPage);
    for (i, d) in s.outside.devices.iter().enumerate() {
        let mut item = ListItem::new(Label::data(&d.name)).icon(IconId::Phone);
        if in_folder && s.folder.area == AreaId::Peer(d.id.clone()) {
            item = item.selected();
        }
        let id = ui.add(list, item)?;
        b.mark(id, Target::PeerPlace(i));
        // a device not connected now is shown greyed out (board ExplorerStart)
        ui.set_disabled(id, !d.reachable)?;
    }
    Ok(())
}

/// "Separated areas" on "This device": a tile per area and the switch "Show all data"
/// (board ExplorerDevice).
pub fn device_areas(
    ui: &mut Ui,
    b: &mut Built,
    body: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let outer = &s.outside.outer;
    let head = ui.add(body, Flex::row().gap(Space::S12).cross(CrossAlign::End))?;
    let words = ui.add_sized(head, Flex::column().gap(Space::S4), Sizing::grow(1))?;
    heading(ui, words, Label::key("files.areas"))?;
    muted(ui, words, Label::key("files.areas.hint"))?;
    muted(ui, head, Label::key("files.area.all"))?;
    let switch = Switch::new(Label::key("files.area.all.name"), outer.all);
    let switch = ui.add(head, switch)?;
    b.mark(switch, Target::AllData);
    ui.set_disabled(switch, outer.asking)?;
    if outer.asking {
        muted(ui, body, Label::key("files.area.asking"))?;
    }
    if outer.areas.is_empty() {
        muted(ui, body, Label::key("files.areas.none"))?;
    }
    // on a phone one below the other, as wide as the page
    let (flex, width) = match compact {
        true => (Flex::column(), Sizing::AUTO),
        false => (Flex::row().wrap(), Sizing::width(TILE)),
    };
    let grid = ui.add(body, flex.gap(Space::S12))?;
    let what = if outer.all {
        "files.area.all_data"
    } else {
        "files.area.app_files"
    };
    for (i, area) in outer.areas.iter().enumerate() {
        let tr = ui.translator();
        let sub = format!("{} · {}", tr.t(kind_key(area.kind)), tr.t(what));
        let tile = ListItem::new(Label::data(&app_name(&area.app)))
            .app(kind_icon(area.kind))
            .sublabel(Label::data(&sub))
            .chevron();
        let card = ui.add_sized(grid, Card::new(), width)?;
        let list = ui.add(card, List::navigation().name(Label::key("files.areas")))?;
        let id = ui.add(list, tile)?;
        b.mark(id, Target::Area(i));
    }
    let bar = InfoBar::new(Tone::Info, Label::key("files.areas.origin"))
        .message(Label::key("files.areas.origin_hint"));
    ui.add(body, bar)?;
    Ok(())
}

/// The menu of the items of an outer place: open, and in a separated area copy (to paste in a
/// folder of the person). Nothing is changed there.
pub fn item_menu(s: &State) -> ultar_ui::widgets::Menu {
    let entry = |c: Command| MenuItem::new(c.id(), Label::key(c.key()));
    let mut items = vec![entry(Command::Open)];
    if matches!(s.folder.area, AreaId::Separate(_)) {
        items.push(entry(Command::Copy).separated());
    }
    ultar_ui::widgets::Menu::new(items)
}
