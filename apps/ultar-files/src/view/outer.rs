//! The trees of the outer places (boards ExplorerStart, ExplorerDevice; `crate::outer`): the
//! sidebar's "Separated areas" and "Shared and my devices", the areas on "This device" with
//! the switch "Show all data", the page "Shared folders" and the entry "Share with ▸".

use super::Built;
use crate::action::{Command, Target};
use crate::fs::AreaId;
use crate::model::State;
use crate::outer::{app_name, kind_icon, kind_key, share_loc, SHARE_APP, SHARE_DEVICE};
use crate::overview::Page;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{typography, ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Card, IconButton, InfoBar, Label, List, ListItem, MenuItem, Scroll, Switch, Text, Tone,
};

/// Width of an area tile on "This device" (boards: two in a row).
const TILE: f32 = 7.5 * Space::S48.points();

fn heading(ui: &mut Ui, parent: NodeId, label: Label) -> Result<NodeId, UiError> {
    let spec = TextSpec::new(typography::BODY).weight(Weight::Semibold);
    ui.add(parent, Text::new(label).spec(spec))
}

fn muted(ui: &mut Ui, parent: NodeId, label: Label) -> Result<NodeId, UiError> {
    ui.add(parent, Text::new(label).color(ColorRole::TextMuted))
}

/// The sidebar's sections "Separated areas" and "Shared and my devices" (board ExplorerStart).
pub fn sidebar(ui: &mut Ui, b: &mut Built, list: NodeId, s: &State) -> Result<(), UiError> {
    if s.outside.pick.is_some() {
        return Ok(());
    }
    let in_folder = s.sides.over.page == Page::Folder;
    for (i, area) in s.outside.outer.areas.iter().enumerate() {
        let mut item = ListItem::new(Label::data(&app_name(&area.app))).icon(kind_icon(area.kind));
        if in_folder && s.folder.area == AreaId::Separate(area.app.clone()) {
            item = item.selected();
        }
        let id = ui.add(list, item)?;
        b.mark(id, Target::Area(i));
    }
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
pub fn device_areas(ui: &mut Ui, b: &mut Built, body: NodeId, s: &State) -> Result<(), UiError> {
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
    let grid = ui.add(body, Flex::row().wrap().gap(Space::S12))?;
    let what = if outer.all {
        "files.area.all_data"
    } else {
        "files.area.app_files"
    };
    for (i, area) in outer.areas.iter().enumerate() {
        let tr = ui.translator();
        let sub = format!("{} · {}", tr.t(kind_key(area.kind)), tr.t(what));
        let tile = ListItem::new(Label::data(&app_name(&area.app)))
            .icon(kind_icon(area.kind))
            .sublabel(Label::data(&sub))
            .chevron();
        let card = ui.add_sized(grid, Card::new(), Sizing::width(TILE))?;
        let list = ui.add(card, List::navigation().name(Label::key("files.areas")))?;
        let id = ui.add(list, tile)?;
        b.mark(id, Target::Area(i));
    }
    let bar = InfoBar::new(Tone::Info, Label::key("files.areas.origin"))
        .message(Label::key("files.areas.origin_hint"));
    ui.add(body, bar)?;
    Ok(())
}

/// The page "Shared folders": every share with what it is, who gets it, and "Stop sharing".
pub fn shared(ui: &mut Ui, b: &mut Built, main: NodeId, s: &State) -> Result<(), UiError> {
    let scroll = ui.add_sized(main, Scroll::new(), Sizing::grow(1))?;
    let flex = Flex::column()
        .gap(Space::S16)
        .padding(Padding::all(Space::S16));
    let body = ui.add(scroll, flex)?;
    heading(ui, body, Label::key("files.shared"))?;
    muted(ui, body, Label::key("files.shared.hint"))?;
    let shares = &s.outside.outer.shares;
    if shares.is_empty() {
        muted(ui, body, Label::key("files.shared.none"))?;
        return Ok(());
    }
    let list = ui.add(body, List::navigation().name(Label::key("files.shared")))?;
    for (i, share) in shares.iter().enumerate() {
        let name = share_loc(share)
            .and_then(|l| l.name().map(str::to_owned))
            .unwrap_or_else(|| crate::uri::name_of(&share.place));
        let to = target_name(s, &share.target);
        let sub = Label::key_with("files.shared.with", &[("target", &to)]);
        let icon = if share.folder {
            IconId::KindFolder
        } else {
            IconId::KindText
        };
        let item = ListItem::new(Label::data(&name)).icon(icon).sublabel(sub);
        let id = ui.add(list, item)?;
        b.mark(id, Target::Share(i));
        let label = Label::key_with("files.shared.stop", &[("name", &name)]);
        let stop = ui.add(id, IconButton::new(IconId::Close, label))?;
        b.mark(stop, Target::Unshare(i));
    }
    Ok(())
}

/// Who a share is for, in words: the app's or the device's name.
fn target_name(s: &State, target: &str) -> String {
    if let Some(app) = target.strip_prefix("app:") {
        return app_name(app);
    }
    let device = target.strip_prefix("mesh:").unwrap_or(target);
    s.outside
        .devices
        .iter()
        .find(|d| d.id == device)
        .map_or_else(|| device.to_owned(), |d| d.name.clone())
}

/// "Share with ▸": the separated areas' apps and the paired devices; `None` when the
/// selection cannot be shared or there is nobody to share with.
pub fn share_entry(s: &State) -> Option<MenuItem> {
    crate::outer::shareable(s)?;
    let mut items: Vec<MenuItem> = s
        .outside
        .outer
        .areas
        .iter()
        .zip(0u32..)
        .map(|(a, i)| {
            MenuItem::new(SHARE_APP + i, Label::data(&app_name(&a.app))).icon(kind_icon(a.kind))
        })
        .collect();
    let first = items.len();
    items.extend(
        s.outside.devices.iter().zip(0u32..).map(|(d, i)| {
            MenuItem::new(SHARE_DEVICE + i, Label::data(&d.name)).icon(IconId::Phone)
        }),
    );
    if first > 0 && items.len() > first {
        items[first] = items[first].clone().separated();
    }
    items.truncate(ultar_ui::widgets::MAX_MENU_ITEMS);
    if items.is_empty() {
        return None;
    }
    let entry = MenuItem::new(
        Command::ShareWith.id(),
        Label::key(Command::ShareWith.key()),
    );
    Some(entry.submenu(ultar_ui::widgets::Menu::new(items)))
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
