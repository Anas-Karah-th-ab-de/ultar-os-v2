//! What a node of the window means (CLICKS.md ids in the comments) and what the app must
//! do outside its state (effects).

use crate::fs::Loc;
use crate::model::JobKind;

/// The meaning of a node, given when the view is built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// `files.back`.
    Back,
    /// `files.forward`.
    Forward,
    /// `files.place`: index into `State::places`.
    Place(usize),
    /// `files.drive`: index into `State::drives`.
    Drive(usize),
    /// `files.eject`: index into `State::drives`.
    Eject(usize),
    /// `files.trashplace`.
    TrashPlace,
    /// `files.search`.
    Search,
    /// A phone's toolbar: shows the search field, or puts it away again.
    SearchOpen,
    /// A phone's toolbar: the button with the menu of the folder.
    More,
    /// `files.newfolder`.
    NewFolder,
    /// Grid / list switch.
    ViewMode,
    /// The list of items (grid or table).
    Items,
    /// `files.item`: the item's name.
    Item(String),
    /// Empty the trash (trash toolbar).
    EmptyTrash,
    /// The text field of the rename dialog.
    RenameField,
    /// Confirm the dialog.
    DialogOk,
    /// The second choice of a dialog (keep both, eject anyway …).
    DialogAlt,
    /// Close the dialog.
    DialogCancel,
    /// Cancel the running job.
    JobCancel,
    /// Compact layout: the button that opens the places menu.
    PlacesMenu,
    /// Picker: hand over what is chosen.
    PickOk,
    /// Picker: cancel.
    PickCancel,
    /// Picker, "Save as": the field with the new file's name.
    PickName,
    /// Install sheet: the internet switch.
    ForeignInternet,
    /// Install sheet: the local network.
    ForeignLan,
    /// Install sheet: one of the person's folders (contract word).
    ForeignFolder(String),
    /// A tab of the strip: its index.
    Tab(usize),
    /// The close button of tab `index`.
    CloseTab(usize),
    /// "New tab" at the end of the strip.
    NewTab,
    /// A part of the path in the address bar: how many folders below the area's top.
    Crumb(usize),
    /// Shows or hides the second side.
    DualPane,
    /// The items of the other side (a click brings that side to the front).
    OtherSide,
    /// An item of the other side: its name.
    OtherItem(String),
    /// "Extract" beside entry `index` of the archive's contents (`files.peek.extract`).
    PeekEntry(usize),
    /// The start page in the sidebar (`files.start`).
    StartPage,
    /// "This device" in the sidebar (`files.device`).
    DevicePage,
    /// A pinned folder of the start page (`files.pin`): its index.
    Pin(usize),
    /// A recently used file of the start page (`files.recent`): its index.
    Recent(usize),
    /// A storage tile of "This device" (`files.volume`): its index.
    Volume(usize),
    /// An encrypted drive that is closed (`files.locked`): its index in `Over::closed`.
    Locked(usize),
    /// A hit of the search everywhere: its index.
    Hit(usize),
    /// Shows or hides the preview pane (`files.preview`).
    Preview,
    /// "Open" in the preview pane (`files.preview.open`).
    PreviewOpen,
    /// Where the search looks: here or everywhere (`files.scope`).
    Scope,
    /// "Activate" on the other side (`files.side`).
    ActivateSide,
    /// A separated area (`files.area`): its index in `Outer::areas`.
    Area(usize),
    /// The switch "Show all data" (`files.area.all`).
    AllData,
    /// "Shared folders" (`files.shared`).
    SharedPage,
    /// A paired device as a place (`files.peer`): its index in `Outside::devices`.
    PeerPlace(usize),
    /// A share on the page "Shared folders": shows the shared item.
    Share(usize),
    /// "Stop sharing" beside share `index`.
    Unshare(usize),
    /// "Copy again" beside share `index`: the app gets the item as it is now.
    ShareAgain(usize),
    /// A field of the question "Pack…" (`files.pack`).
    Pack(crate::packing::Field),
    /// The room of a side: what is let go there goes into its folder (`true`: the other side).
    Side(bool),
}

/// Commands of the context menus and shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Open the selected items.
    Open,
    /// Copy to the clipboard.
    Copy,
    /// Cut to the clipboard.
    Cut,
    /// Paste into the folder.
    Paste,
    /// Rename the selected item.
    Rename,
    /// Move the selected items to the trash.
    Trash,
    /// Show properties.
    Properties,
    /// Restore from the trash.
    Restore,
    /// Delete for good (trash).
    Purge,
    /// Empty the trash.
    EmptyTrash,
    /// New folder.
    NewFolder,
    /// Select all.
    SelectAll,
    /// Undo.
    Undo,
    /// Eject the drive shown.
    Eject,
    /// Install an app from another system (`.deb`, `.exe`, `.msi`, `.apk`).
    Install,
    /// Unpack the selected archive into a new folder.
    Extract,
    /// Pack the selected items into a zip.
    Compress,
    /// Look into the selected archive without unpacking it.
    Peek,
    /// Erase and format the removable drive shown.
    Format,
    /// Offer the one selected file to a paired device of the mesh (its devices are the
    /// entries of the submenu, [`SEND_TARGET`] + index).
    SendToDevice,
    /// Open the selected folder in a new tab.
    OpenInTab,
    /// A quick look at the selected item (Space).
    Glance,
    /// Pin the selected folder to the start page, or unpin it.
    Pin,
    /// "Share with ▸": the apps and paired devices are the entries of the submenu
    /// (`crate::outer::SHARE_APP`, `SHARE_DEVICE` + index).
    ShareWith,
    /// Show the items whose name begins with a dot, or hide them again (Ctrl+H).
    Hidden,
    /// Pack the selected items: ask for the kind of archive, a password, parts.
    Pack,
    /// Show the items as a list, or as tiles again.
    List,
    /// Read the text in the selected picture (OFFEN-PLAN 5.2b).
    ScanText,
}

/// Menu id of the first device in the submenu of "Send to device" (device `i` is
/// `SEND_TARGET + i`); far above the commands' ids.
pub const SEND_TARGET: u32 = 1000;

/// Menu id of the drive `i` in the submenu of "Send to" (`SEND_DRIVE + i`, `i` an index of
/// `State::drives`).
pub const SEND_DRIVE: u32 = 2000;

/// Menu id of "Show in folder" of a recently used file (`files.recent`).
pub const SHOW_IN_FOLDER: u32 = 900;

impl Command {
    /// Every command in menu id order.
    pub const ALL: [Command; 28] = [
        Command::Open,
        Command::Copy,
        Command::Cut,
        Command::Paste,
        Command::Rename,
        Command::Trash,
        Command::Properties,
        Command::Restore,
        Command::Purge,
        Command::EmptyTrash,
        Command::NewFolder,
        Command::SelectAll,
        Command::Undo,
        Command::Eject,
        Command::Install,
        Command::Extract,
        Command::Compress,
        Command::Peek,
        Command::Format,
        Command::SendToDevice,
        Command::OpenInTab,
        Command::Glance,
        Command::Pin,
        Command::ShareWith,
        Command::Hidden,
        Command::Pack,
        Command::List,
        Command::ScanText,
    ];

    /// Menu item id.
    pub fn id(self) -> u32 {
        Command::ALL.iter().position(|c| *c == self).unwrap_or(0) as u32
    }

    /// The command of a menu item id.
    pub fn from_id(id: u32) -> Option<Command> {
        Command::ALL.get(id as usize).copied()
    }

    /// i18n key of its menu label.
    pub fn key(self) -> &'static str {
        match self {
            Command::Open => "files.cmd.open",
            Command::Copy => "files.cmd.copy",
            Command::Cut => "files.cmd.cut",
            Command::Paste => "files.cmd.paste",
            Command::Rename => "files.cmd.rename",
            Command::Trash => "files.cmd.trash",
            Command::Properties => "files.cmd.properties",
            Command::Restore => "files.cmd.restore",
            Command::Purge => "files.cmd.purge",
            Command::EmptyTrash => "files.cmd.empty_trash",
            Command::NewFolder => "files.cmd.new_folder",
            Command::SelectAll => "files.cmd.select_all",
            Command::Undo => "files.cmd.undo",
            Command::Eject => "files.cmd.eject",
            Command::Install => "files.cmd.install",
            Command::Extract => "files.cmd.extract",
            Command::Compress => "files.cmd.compress",
            Command::Peek => "files.cmd.peek",
            Command::OpenInTab => "files.cmd.open_tab",
            Command::Glance => "files.cmd.glance",
            Command::Format => "files.cmd.format",
            Command::SendToDevice => "files.cmd.send_to_device",
            Command::Pin => "files.cmd.pin",
            Command::ShareWith => "files.cmd.share",
            Command::Hidden => "files.cmd.hidden",
            Command::Pack => "files.cmd.pack",
            Command::List => "files.cmd.list",
            Command::ScanText => "textscan.scan",
        }
    }
}

/// What the app does outside its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// List the shown folder again.
    Reload,
    /// Start a job in the background.
    Job(JobKind),
    /// Look into an archive and show what it holds.
    Peek(crate::fs::Loc),
    /// A quick look at an item (Space).
    Glance(crate::fs::Loc),
    /// Read the text in a picture and show it.
    ScanText(crate::fs::Loc),
    /// Unpack an archive; a locked one asks for its password first.
    Unpack(crate::fs::Loc),
    /// Take one file (its path inside) out of an archive into a folder; a locked one asks
    /// first.
    ExtractOne(crate::fs::Loc, String, crate::fs::Loc),
    /// Pin the selected folder (or the one shown) to the start page, or unpin it.
    TogglePin,
    /// Erase and format the drive `id` under `name`; `true`: overwrite all of it first.
    Format(String, String, bool),
    /// Open `uri` with `app` (`launcher.start` v2); `fallback` is the Store page to offer
    /// when the app is not installed.
    Launch {
        /// App id.
        app: String,
        /// What to open.
        uri: String,
    },
    /// Open `uri` with its default app: the launcher resolves it through `apps.default.*`
    /// (`launcher.resolve`), then Files starts that app.
    Open {
        /// What to open.
        uri: String,
        /// The item's name (for "no app can open it").
        name: String,
    },
    /// `volumes.eject`.
    Eject(String),
    /// `volumes.unlock`: the system dialog asks for the password of an encrypted drive.
    Unlock(String),
    /// Create the folder and then rename it (new folder).
    NewFolder(Loc),
    /// Rename one item.
    Rename(Loc, String),
    /// Focus the items after a rebuild.
    FocusItems,
    /// Focus the search field after a rebuild (Ctrl+F, Ctrl+L as in other file managers).
    FocusSearch,
    /// Ask the service what the file at `path` (as the device sees it) is.
    ForeignInspect(String),
    /// Install the file of the open sheet with its choices.
    ForeignInstall,
    /// Start an app (just installed).
    StartApp(String),
    /// Picker: answer the request with this place (`None`: cancelled) and close.
    Picked(Option<Loc>),
    /// The chosen files of a request for several; they answer it.
    PickedAll(Vec<Loc>),
    /// Work with the separated areas, the shares or a paired device (`crate::outer`).
    Outer(crate::outer::Want),
    /// Offer the file the person chose to a paired device of the mesh.
    SendToDevice {
        /// The file.
        item: Loc,
        /// The device's id.
        device: String,
    },
}
