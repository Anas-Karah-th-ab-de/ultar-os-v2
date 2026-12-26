//! Widget trees of Files, from `ultar-ui` only (boards "Main", "DesktopTop": the Files window
//! and the desktop icons). Each builder records what its nodes mean ([`Built::targets`]).

pub mod desk;
mod dialogs;
mod foreign;
mod glance;
mod items;
mod outer;
mod overview;
mod packing;
mod shared;
mod sides;
mod toolbar;
mod window;

pub(crate) use items::send_entry;
pub use items::{item_menu, more_menu};
pub use window::build;

use crate::action::Target;
use crate::fs::AreaId;
use crate::model::{file_kind, FileKind, Item};
use std::collections::HashMap;
use ultar_bus::messages::mesh::DeviceKind;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{EmptyState, Label};

/// Width of the sidebar (boards: 208 = 4 × 48 + 16); wider when a name needs it.
pub const SIDEBAR: f32 = 4.0 * Space::S48.points() + Space::S16.points();
/// Widest sidebar: beyond this a name ends with "…".
pub const SIDEBAR_MAX: f32 = 6.0 * Space::S48.points();
/// Width of the search field (boards: 200 = 4 × 48 + 8).
pub const SEARCH: f32 = 4.0 * Space::S48.points() + Space::S8.points();
/// Window width from which the toolbar also holds the search scope and the preview switch
/// (boards ExplorerStart: 1440 wide).
pub const TOOLBAR_WIDE: f32 = 1100.0;
/// Height of the folder toolbar (boards: 48).
pub const TOOLBAR: f32 = Space::S48.points();

/// A built tree: what each node means and the nodes the app needs again.
#[derive(Debug, Default)]
pub struct Built {
    /// Meaning of each operable node.
    pub targets: HashMap<NodeId, Target>,
    /// The list (grid) or table of items.
    pub items: Option<NodeId>,
    /// Item nodes with their names (grid), in order.
    pub item_nodes: Vec<(NodeId, String)>,
    /// Names in the order of the table's rows (list view).
    pub rows: Vec<String>,
    /// The selection the context menus of the items were made for (a new selection
    /// changes no tree, but the menu: "Install", "Extract", "Send to device").
    pub menus_for: Vec<String>,
    /// The scroll container of the items (its offset is kept across rebuilds).
    pub scroll: Option<NodeId>,
    /// The search field.
    pub search: Option<NodeId>,
    /// The rename field of the open dialog.
    pub rename: Option<NodeId>,
    /// The open dialog.
    pub dialog: Option<NodeId>,
    /// The progress bar of the running job.
    pub progress: Option<NodeId>,
    /// The scrolling list of the install sheet (its offset is kept across rebuilds, so a
    /// choice far down stays in view after it is clicked).
    pub sheet: Option<NodeId>,
    /// The sidebar's scroll container (its offset is kept as well).
    pub side: Option<NodeId>,
    /// A picker's "Choose" button.
    pub pick_ok: Option<NodeId>,
    /// Names in the order of the other side's rows.
    pub other_rows: Vec<String>,
}

impl Built {
    pub(crate) fn mark(&mut self, id: NodeId, target: Target) -> NodeId {
        self.targets.insert(id, target);
        id
    }

    /// Marks `id` as `target`, where dragged items can be let go ([`crate::carry`]).
    pub(crate) fn drop_area(
        &mut self,
        ui: &mut Ui,
        id: NodeId,
        target: Target,
    ) -> Result<(), UiError> {
        self.mark(id, target);
        ui.set_drop_target(id, true)
    }

    /// The node of `target`.
    pub fn node(&self, target: &Target) -> Option<NodeId> {
        self.targets
            .iter()
            .find(|(_, t)| *t == target)
            .map(|(n, _)| *n)
    }
}

/// What a view with nothing in it says, in its middle.
fn nothing(ui: &mut Ui, main: NodeId, state: EmptyState) -> Result<NodeId, UiError> {
    let middle = Flex::column()
        .main(MainAlign::Center)
        .cross(CrossAlign::Stretch);
    let middle = ui.add_sized(main, middle, Sizing::grow(1))?;
    ui.add(middle, state)
}

/// The sidebar icon of a place.
pub fn place_icon(area: &AreaId) -> IconId {
    match area {
        AreaId::Home => IconId::Home,
        AreaId::Documents => IconId::PlaceDocuments,
        AreaId::Downloads => IconId::PlaceDownloads,
        AreaId::Pictures => IconId::PlacePictures,
        AreaId::Music => IconId::PlaceMusic,
        AreaId::Videos => IconId::Video,
        AreaId::Desktop => IconId::Monitor,
        AreaId::Trash => IconId::Bin,
        AreaId::Drive(_) => IconId::Usb,
        AreaId::Separate(_) => IconId::Package,
        AreaId::Peer(_) => IconId::Device,
    }
}

/// The icon of a paired device, by what it is (as in Settings, Mesh).
pub fn device_icon(kind: DeviceKind) -> IconId {
    match kind {
        DeviceKind::Phone | DeviceKind::Tablet => IconId::Phone,
        DeviceKind::Server | DeviceKind::Board => IconId::Server,
        DeviceKind::Tv => IconId::Monitor,
        DeviceKind::Speaker => IconId::Speaker,
        DeviceKind::Desktop | DeviceKind::Other => IconId::Device,
    }
}

/// The icon of a drive: a stick or card that can be pulled, or a disk built into the computer.
pub fn drive_icon(drive: &crate::model::Drive) -> IconId {
    if drive.kind.removable() {
        IconId::Usb
    } else {
        IconId::Disk
    }
}

/// The name of a drive in the lists; one that is only read says so.
pub fn drive_label(drive: &crate::model::Drive) -> Label {
    match drive.read_only {
        true => Label::key_with("files.place.read_only", &[("name", &drive.name)]),
        false => Label::data(&drive.name),
    }
}

/// The name of an area as the window shows it: a drive and a paired device have the name of
/// their place in the sidebar, never that of the folder (`usb0-2048`) or the device's id.
pub fn area_label(s: &crate::model::State, area: &AreaId) -> Label {
    match area {
        // (one that was pulled out is just a drive: its folder says nothing)
        AreaId::Drive(_) => match s.drives.iter().find(|d| d.area == *area) {
            Some(drive) => Label::data(&drive.name),
            None => Label::key(area.label_key()),
        },
        AreaId::Separate(app) => Label::data(&crate::outer::app_name(app)),
        AreaId::Peer(id) => match s.outside.devices.iter().find(|d| d.id == *id) {
            Some(device) => Label::data(&device.name),
            None => Label::key(area.label_key()),
        },
        area => Label::key(area.label_key()),
    }
}

/// The same as plain text, without the marks that keep its direction: for a sentence and for
/// another app.
pub fn area_name(s: &crate::model::State, area: &AreaId, tr: &ultar_i18n::Translator) -> String {
    let label = area_label(s, area);
    let name = label.resolve(tr);
    name.replace(['\u{2068}', '\u{2069}'], "")
}

/// What an encrypted drive that is closed is called: its kind and how big it is.
pub fn closed_label(ui: &Ui, drive: &crate::service::Closed) -> Label {
    let (kind, tr) = (drive.kind.word(), ui.translator());
    let name = ultar_i18n::units::drive_name(kind, "", drive.size_bytes, tr);
    Label::data(&name)
}

/// The icon of an item (by kind and name).
pub fn item_icon(item: &Item) -> IconId {
    match file_kind(&item.entry) {
        FileKind::Folder => IconId::KindFolder,
        FileKind::Text | FileKind::Plain | FileKind::Other | FileKind::Link => IconId::KindText,
        FileKind::Sheet => IconId::KindSheet,
        FileKind::Image => IconId::KindImage,
        FileKind::Audio => IconId::Media,
        FileKind::Video => IconId::Video,
        FileKind::Archive => IconId::Package,
        FileKind::Web => IconId::Browser,
    }
}

#[cfg(test)]
mod drive_tests {
    use super::*;
    use crate::model::Drive;

    #[test]
    fn a_built_in_disk_is_told_apart_from_a_stick() {
        use ultar_bus::messages::volumes::DriveKind;
        let drive = |kind, read_only| Drive {
            name: "home".into(),
            area: AreaId::Drive("nvme0n1-2048".into()),
            kind,
            read_only,
            ..Drive::default()
        };
        assert_eq!(drive_icon(&drive(DriveKind::Disk, true)), IconId::Disk);
        assert_eq!(drive_icon(&drive(DriveKind::Usb, true)), IconId::Usb);
        let read_only = drive_label(&drive(DriveKind::Usb, true));
        assert_eq!(read_only.key_name(), Some("files.place.read_only"));
        assert_eq!(
            drive_label(&drive(DriveKind::Usb, false)),
            Label::data("home")
        );
        // the title of its folder is its name, never the kernel's (befund G1, 24.12.2026)
        let folder = crate::fs::Loc::root(AreaId::Home);
        let mut s = crate::model::State::new(vec![AreaId::Home], false, folder);
        s.drives = vec![drive(DriveKind::Disk, true)];
        assert_eq!(area_label(&s, &s.drives[0].area), Label::data("home"));
        // nor is it shown of a drive that was pulled out (a file used last on it)
        let gone = area_label(&s, &AreaId::Drive("usb0-2048".into()));
        assert_eq!(gone.key_name(), Some("files.place.drive"));
    }
}
