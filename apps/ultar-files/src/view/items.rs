//! The items of the folder: a grid of tiles (boards) or a table, the empty state, the
//! error bar (no permission …) and the context menus.

use super::{item_icon, Built};
use crate::action::{Command, Target};
use crate::fs::AreaId;
use crate::model::{file_kind, State, ViewMode};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    EmptyState, InfoBar, Label, List, ListItem, Menu, MenuItem, Scroll, Table, Tone,
};

/// The items part of the window.
pub fn build(ui: &mut Ui, b: &mut Built, main: NodeId, s: &State) -> Result<(), UiError> {
    if let Some(e) = s.error {
        let bar = InfoBar::new(Tone::Danger, Label::key(e.key()))
            .message(Label::key("files.error.folder_hint"));
        let flex = Flex::column().padding(Padding::all(Space::S12));
        let wrap = ui.add(main, flex)?;
        ui.add(wrap, bar)?;
        return Ok(());
    }
    let shown = crate::update::visible(s);
    if shown.is_empty() {
        let (icon, key) = match (s.search.query.is_empty(), s.in_trash()) {
            (false, _) => (IconId::Search, "files.empty.search"),
            (true, true) => (IconId::Bin, "files.empty.trash"),
            (true, false) => (IconId::KindFolder, "files.empty.folder"),
        };
        let mut empty = EmptyState::new(icon, Label::key(key));
        let root = s.folder.parts.is_empty() && s.search.query.is_empty();
        if root && matches!(s.folder.area, AreaId::Peer(_)) {
            // the paired device shares nothing with this one yet: how that is done, there
            let name = super::area_name(s, &s.folder.area, ui.translator());
            let args = [("name", name.as_str())];
            empty = EmptyState::new(icon, Label::key_with("files.empty.peer", &args))
                .message(Label::key_with("files.empty.peer.hint", &args));
        }
        let empty = super::nothing(ui, main, empty)?;
        let around = ui.parent(empty).unwrap_or(empty);
        ui.set_context_menu(around, Some(folder_menu(s)))?;
        return Ok(());
    }
    match s.look.view {
        ViewMode::Grid => grid(ui, b, main, s, &shown),
        ViewMode::List => table(ui, b, main, s, &shown),
    }
}

/// Rows of tiles; the symbols of a row stand at one height, whether a name takes one line or two.
pub(super) fn tiles() -> Flex {
    Flex::row()
        .wrap()
        .cross(CrossAlign::Start)
        .gap(Space::S8)
        .padding(Padding::all(Space::S12))
}

fn grid(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    shown: &[usize],
) -> Result<(), UiError> {
    let scroll = ui.add_sized(main, Scroll::new(), Sizing::grow(1))?;
    b.scroll = Some(scroll);
    ui.set_context_menu(scroll, Some(folder_menu(s)))?;
    let mut list = List::new().multi().name(Label::key("files.items"));
    list.flex = tiles();
    let list = ui.add(scroll, list)?;
    b.items = Some(b.mark(list, Target::Items));
    ui.set_context_menu(list, Some(folder_menu(s)))?;
    for &i in shown {
        let item = &s.items[i];
        let name = &item.entry.name;
        let mut tile = ListItem::new(Label::name(name))
            .icon(item_icon(item))
            .tile();
        if let Some(t) = &item.thumb {
            tile = tile.thumbnail(t.clone());
        }
        if s.selected.contains(name) {
            tile = tile.selected();
        }
        let id = ui.add(list, tile)?;
        b.mark(id, Target::Item(name.clone()));
        b.item_nodes.push((id, name.clone()));
        ui.set_context_menu(id, Some(item_menu(s)))?;
        ui.set_draggable(id, !s.in_trash() && !s.folder.area.is_outer())?;
        if file_kind(&item.entry) == crate::model::FileKind::Folder {
            ui.set_drop_target(id, true)?;
        }
    }
    Ok(())
}

fn table(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    shown: &[usize],
) -> Result<(), UiError> {
    let rows = rows_of(ui, &s.items, shown, s.outside.date_order);
    let columns = COLUMNS.iter().map(|c| Label::key(*c)).collect();
    let t = Table::new(Label::key("files.items"), columns).rows(rows);
    // a checkbox in each row (`files.select`, board FilesChecks): several items are marked
    // without a keyboard; a choice for an app takes one
    let mut t = match s.outside.pick {
        None => t.checks(),
        Some(_) => t.multi(),
    };
    let key = [
        crate::model::SortKey::Name,
        crate::model::SortKey::Size,
        crate::model::SortKey::Modified,
        crate::model::SortKey::Kind,
    ];
    t.sort = key
        .iter()
        .position(|k| *k == s.look.sort.0)
        .map(|c| (c, s.look.sort.1));
    // In a scroll container: a folder of thousands of rows stays one node, and only the
    // rows inside the viewport are painted and given accessibility nodes.
    let scroll = ui.add_sized(main, Scroll::new(), Sizing::grow(1))?;
    b.scroll = Some(scroll);
    ui.set_context_menu(scroll, Some(folder_menu(s)))?;
    let id = ui.add(scroll, t)?;
    b.items = Some(b.mark(id, Target::Items));
    b.rows = shown
        .iter()
        .map(|&i| s.items[i].entry.name.clone())
        .collect();
    // The table shows the selection of the state (it survives a rebuild: select all,
    // a sort, a new file) – the tree and the state must never disagree, or the app
    // would build the tree again and again.
    let marked: Vec<usize> = b
        .rows
        .iter()
        .enumerate()
        .filter(|(_, name)| s.selected.contains(name))
        .map(|(row, _)| row)
        .collect();
    ui.set_selected_rows(id, &marked)?;
    ui.set_context_menu(id, Some(item_menu(s)))?;
    ui.set_draggable(id, !s.in_trash() && !s.folder.area.is_outer())?;
    Ok(())
}

/// The cells of the table's rows: name, size, date, kind.
pub(super) fn rows_of(
    ui: &Ui,
    items: &[crate::model::Item],
    shown: &[usize],
    order: ultar_i18n::datefmt::DateOrder,
) -> Vec<Vec<Label>> {
    let tr = ui.translator();
    shown
        .iter()
        .map(|&i| {
            let e = &items[i].entry;
            let size = match e.kind {
                crate::fs::Kind::File => ultar_i18n::units::format_size(e.size, tr),
                _ => String::new(),
            };
            vec![
                Label::name(&e.name),
                Label::data(&size),
                Label::data(&date(e.modified, order, tr)),
                Label::key(file_kind(e).key()),
            ]
        })
        .collect()
}

/// The keys of the table's columns.
pub(super) const COLUMNS: [&str; 4] = [
    "files.col.name",
    "files.col.size",
    "files.col.modified",
    "files.col.kind",
];

/// A date as the user's locale writes it, in the person's time zone and order of day, month
/// and year.
pub fn date(
    seconds: i64,
    order: ultar_i18n::datefmt::DateOrder,
    tr: &ultar_i18n::Translator,
) -> String {
    ultar_i18n::calendar::Date::from_unix_seconds(seconds, ultar_i18n::tz::session_offset(seconds))
        .map(|d| ultar_i18n::datefmt::format_date_ordered(d, order, tr))
        .unwrap_or_default()
}

fn entry(cmd: Command) -> MenuItem {
    MenuItem::new(cmd.id(), Label::key(cmd.key()))
}

/// The menu of the selected items; with none selected that of the folder (the table has one menu
/// for its rows and the place beside them).
pub fn item_menu(s: &State) -> Menu {
    if s.selected.is_empty() {
        return folder_menu(s);
    }
    if s.folder.area.is_outer() {
        return super::outer::item_menu(s);
    }
    if s.in_trash() {
        return Menu::new(vec![
            entry(Command::Restore),
            entry(Command::Purge).danger(),
            entry(Command::Properties).separated(),
        ]);
    }
    let mut items = vec![
        entry(Command::Open),
        entry(Command::Cut).separated(),
        entry(Command::Copy),
        entry(Command::Rename),
        entry(Command::Trash).danger(),
        entry(Command::Properties).separated(),
    ];
    if s.edit.clipboard.is_none() {
        items.insert(3, entry(Command::Paste).disabled());
    } else {
        items.insert(3, entry(Command::Paste));
    }
    let one_package = s.selected.len() == 1
        && s.selected
            .iter()
            .all(|n| crate::foreign::is_installable_name(n));
    if one_package {
        items.insert(1, entry(Command::Install));
    }
    // a look without opening (Space); a folder can be opened in a new tab
    items.insert(1, entry(Command::Glance));
    if crate::update::scannable(s) {
        items.insert(2, entry(Command::ScanText));
    }
    let one_folder = matches!(s.selected.as_slice(),
        [n] if s.item(n).is_some_and(|i| i.entry.kind == crate::fs::Kind::Folder));
    if one_folder && s.outside.pick.is_none() {
        items.insert(1, entry(Command::OpenInTab));
        let pinned = s
            .selected
            .first()
            .and_then(|n| s.folder.child(n).ok())
            .is_some_and(|l| s.sides.over.start.pins.contains(&l));
        let key = if pinned {
            "files.cmd.unpin"
        } else {
            "files.cmd.pin"
        };
        items.insert(2, MenuItem::new(Command::Pin.id(), Label::key(key)));
    }
    more_entries(s, &mut items);
    Menu::new(items)
}

/// The entries of the item menu after the editing ones: archives, "Send to ▸", "Share with ▸",
/// formatting a drive.
fn more_entries(s: &State, items: &mut Vec<MenuItem>) {
    // an archive is unpacked into a new folder; anything can be packed, into a zip at once
    let one_archive =
        matches!(s.selected.as_slice(), [n] if crate::fs::archive::format_of(n).is_some());
    let at = items.len() - 1;
    items.insert(at, entry(Command::Pack));
    items.insert(at, entry(Command::Compress).separated());
    if one_archive {
        items.insert(at, entry(Command::Peek));
        items.insert(at, entry(Command::Extract).separated());
    }
    // one plain file to a paired device: the devices are the submenu
    if let Some(send) = send_entry(s) {
        let at = items.len() - 1;
        items.insert(at, send);
    }
    // one item of the person's areas for an app or a paired device (OFFEN-PLAN 9.5)
    if let Some(share) = super::shared::entry(s) {
        let at = items.len() - 1;
        items.insert(at, share);
    }
    items.extend(format(s));
}

/// In the folder of a removable drive: erase and format it.
fn format(s: &State) -> Option<MenuItem> {
    let drive = crate::update_jobs::drive_shown(s);
    drive.map(|_| entry(Command::Format).separated())
}

/// "Send to ▸" (board ExplorerSendTo, B9): the removable drives (the selection is copied
/// there) and one entry per paired device that keeps files (the selected files and the files
/// of the selected folders go there; a device not connected now is greyed out) – `None` while
/// there is nowhere to send to, so nothing in the menu does nothing.
pub(crate) fn send_entry(s: &State) -> Option<MenuItem> {
    let mut items: Vec<MenuItem> = crate::update::send_drives(s)
        .into_iter()
        .map(|i| {
            let label = Label::data(&s.drives[i].name);
            MenuItem::new(crate::action::SEND_DRIVE + i as u32, label).icon(IconId::Usb)
        })
        .collect();
    if !crate::update::sendable(s).is_empty() {
        let first = items.len();
        items.extend(s.outside.devices.iter().zip(0u32..).map(|(d, i)| {
            let item = MenuItem::new(crate::action::SEND_TARGET + i, Label::data(&d.name));
            let item = item.icon(super::device_icon(d.kind));
            // not connected now: shown greyed out (board ExplorerSendTo)
            if d.reachable {
                item
            } else {
                item.disabled()
            }
        }));
        if first > 0 && items.len() > first {
            items[first] = items[first].clone().separated();
        }
    }
    items.truncate(ultar_ui::widgets::MAX_MENU_ITEMS);
    if items.is_empty() {
        return None;
    }
    Some(entry(Command::SendToDevice).submenu(Menu::new(items)))
}

/// The menu behind "More" of a phone's toolbar: that of the folder's background, which a full
/// folder leaves no room to press on, and how the items are shown.
pub fn more_menu(s: &State) -> Menu {
    let mut items = background(s);
    if !s.in_trash() {
        let list = s.look.view == ViewMode::List;
        items.push(entry(Command::List).checked(list).separated());
    }
    items.extend(hidden(s));
    Menu::new(items)
}

/// The menu of the folder background.
pub fn folder_menu(s: &State) -> Menu {
    let mut items = background(s);
    items.extend(hidden(s).map(MenuItem::separated));
    items.extend(format(s));
    Menu::new(items)
}

/// "Show hidden files" where there can be some.
fn hidden(s: &State) -> Option<MenuItem> {
    let own = !s.in_trash() && !s.folder.area.is_outer();
    own.then(|| entry(Command::Hidden).checked(s.sides.over.hidden))
}

/// What can be done with the folder itself.
fn background(s: &State) -> Vec<MenuItem> {
    if s.folder.area.is_outer() {
        return vec![entry(Command::SelectAll)];
    }
    if s.in_trash() {
        let mut empty = entry(Command::EmptyTrash).danger();
        if s.items.is_empty() {
            empty = empty.disabled();
        }
        return vec![empty];
    }
    let mut paste = entry(Command::Paste);
    if s.edit.clipboard.is_none() {
        paste = paste.disabled();
    }
    let mut undo = entry(Command::Undo);
    if !s.edit.undo.can_undo() {
        undo = undo.disabled();
    }
    vec![
        entry(Command::NewFolder),
        paste,
        entry(Command::SelectAll),
        undo,
        entry(Command::Properties).separated(),
    ]
}
