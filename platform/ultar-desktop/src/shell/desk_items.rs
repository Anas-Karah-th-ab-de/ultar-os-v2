//! The icons of the desktop besides the app shortcuts (CLICKS `desk.icon`): the home folder,
//! the mounted drives and the desktop folder's items. A double click opens them (a folder or
//! drive in Files, a file with its default app); their right-click menus open, show in Files,
//! send to a drive or device, rename, move to the trash, show the properties (Files does it:
//! `files://desktop/<name>?action=…`) and eject a drive.

use super::bar::{launch, FILES};
use super::{Effect, Opening, Outcome, Shell};
use crate::model::desk_files::{self, AREA};
use crate::model::places::DeskItem;
use crate::model::services::Call;
use ultar_bus::messages::mesh::Capability;
use ultar_ui::widgets::{Label, Menu, MenuItem};

/// The home folder in Files.
pub const HOME_URI: &str = "files://home/";

/// Items of the menus of the home folder, a drive and a desktop folder item.
pub mod item {
    /// Open.
    pub const OPEN: u32 = 1;
    /// Show the desktop folder in Files.
    pub const SHOW: u32 = 2;
    /// Rename (in Files).
    pub const RENAME: u32 = 3;
    /// Move to the trash (in Files, with undo).
    pub const TRASH: u32 = 4;
    /// Properties (in Files).
    pub const PROPERTIES: u32 = 5;
    /// Eject the drive.
    pub const EJECT: u32 = 6;
    /// Send to (Files shows the drives and paired devices to choose from).
    pub const SEND: u32 = 7;
}

/// The menu of the home folder, a drive or a desktop folder item.
pub(super) fn menu(s: &Shell, it: DeskItem) -> Menu {
    let gate = |i: MenuItem| {
        if s.d.presence.launcher {
            i
        } else {
            i.disabled()
        }
    };
    let entry = |id: u32, key: &str| gate(MenuItem::new(id, Label::key(key.to_owned())));
    match it {
        DeskItem::Home => Menu::new(vec![
            entry(item::OPEN, "desk.menu.open"),
            entry(item::PROPERTIES, "desk.desk.properties").separated(),
        ]),
        DeskItem::Drive(i) => {
            let mut items = vec![entry(item::OPEN, "desk.menu.open")];
            if ejects(s, i) {
                let eject = MenuItem::new(item::EJECT, Label::key("desk.menu.eject"));
                items.push(eject.separated());
            }
            Menu::new(items)
        }
        _ => {
            let mut items = vec![
                entry(item::OPEN, "desk.menu.open"),
                entry(item::SHOW, "desk.desk.show_in_files"),
            ];
            if somewhere_to_send(s) {
                items.push(entry(item::SEND, "desk.desk.send_to"));
            }
            items.extend([
                entry(item::RENAME, "desk.desk.rename").separated(),
                entry(item::TRASH, "desk.desk.trash").danger(),
                entry(item::PROPERTIES, "desk.desk.properties").separated(),
            ]);
            Menu::new(items)
        }
    }
}

/// Whether drive `i` can be ejected: not a partition of the stick the system runs from.
pub(super) fn ejects(s: &Shell, i: usize) -> bool {
    let drives = s.d.svc.drives.as_deref().unwrap_or_default();
    drives.get(i).is_some_and(|d| !d.internal)
}

/// A drive that can be pulled out, or a paired device that takes files (as in Files: with
/// nowhere to send to there is no entry).
fn somewhere_to_send(s: &Shell) -> bool {
    let drive = s.d.svc.drives.as_ref().is_some_and(|d| !d.is_empty());
    let mesh = s.d.svc.mesh.state.as_ref().filter(|m| m.enabled);
    drive
        || mesh.is_some_and(|m| {
            m.peers
                .iter()
                .any(|p| p.paired && p.capabilities.contains(&Capability::Files))
        })
}

/// Opens the home folder, a drive or a desktop folder item.
pub(super) fn open(s: &mut Shell, it: DeskItem) -> Outcome {
    match it {
        DeskItem::Home => launch(s, FILES, Opening::uri(HOME_URI)),
        DeskItem::Drive(i) => match s.d.svc.drives.as_ref().and_then(|d| d.get(i)) {
            Some(drive) => {
                let uri = drive.uri.clone();
                launch(s, FILES, Opening::uri(uri))
            }
            None => Outcome::none(),
        },
        DeskItem::File(i) => match s.d.places.files.get(i).cloned() {
            Some(f) if f.folder => launch(s, FILES, Opening::uri(desk_files::uri(&f.name))),
            // A file opens with its default app (the launcher resolves its URI).
            // It is remembered for the start surface's "Recent" (with `search.history`).
            Some(f) => {
                let uri = desk_files::uri(&f.name);
                let mut out = Outcome::effect(Effect::OpenFile {
                    uri: uri.clone(),
                    name: f.name.clone(),
                });
                let record = crate::model::history::Record::File(uri, f.name);
                out.effects.extend(super::history::remember(s, record));
                out
            }
            None => Outcome::none(),
        },
        DeskItem::Shortcut(_) => Outcome::none(),
    }
}

/// A chosen item of the menu of the home folder, a drive or a desktop folder item.
pub(super) fn chosen(s: &mut Shell, it: DeskItem, id: u32) -> Outcome {
    match (it, id) {
        (_, item::OPEN) => open(s, it),
        (DeskItem::Home, item::PROPERTIES) => launch(
            s,
            FILES,
            Opening::uri(format!("{HOME_URI}?action=properties")),
        ),
        (DeskItem::Drive(i), item::EJECT) => match s.d.svc.drives.as_ref().and_then(|d| d.get(i)) {
            Some(drive) => Outcome::effect(Effect::Service(Call::Eject(drive.id.clone()))),
            None => Outcome::none(),
        },
        (DeskItem::File(_), item::SHOW) => {
            launch(s, FILES, Opening::uri(format!("files://{AREA}/")))
        }
        (DeskItem::File(i), item::RENAME | item::TRASH | item::PROPERTIES | item::SEND) => {
            let Some(name) = s.d.places.files.get(i).map(|f| f.name.clone()) else {
                return Outcome::none();
            };
            let action = match id {
                item::RENAME => "rename",
                item::TRASH => "trash",
                item::SEND => "send",
                _ => "properties",
            };
            launch(
                s,
                FILES,
                Opening::uri(desk_files::action_uri(&name, action)),
            )
        }
        _ => Outcome::none(),
    }
}

/// A new folder in the desktop folder: Files creates it with its name ready to type.
pub(super) fn new_folder(s: &mut Shell) -> Outcome {
    launch(
        s,
        FILES,
        Opening::uri(desk_files::action_uri("", "new_folder")),
    )
}
