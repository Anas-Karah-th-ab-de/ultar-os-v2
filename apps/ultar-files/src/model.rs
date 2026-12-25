//! The state of one Files window: pure data, changed only by [`crate::update`].

use crate::fs::copy::{Cancel, Policy, Progress};
use crate::fs::trash::Trashed;
use crate::fs::undo::UndoStack;
use crate::fs::{AreaId, Entry, FsError, Kind, Loc};
use ultar_bus::messages::volumes::DriveKind;
use ultar_ui::widgets::Preview;

/// Most folders kept in each direction of the history.
pub const MAX_HISTORY: usize = 64;

/// A mounted drive (`volumes.state`) whose folder the cell shows.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Drive {
    /// Id for `volumes.eject`.
    pub id: String,
    /// The name it is shown with: its label, else what it is and how big
    /// (`ultar_i18n::units::drive_name`, the same everywhere).
    pub name: String,
    /// The label of its file system; empty: it has none.
    pub label: String,
    /// USB drive, memory card or built-in disk.
    pub kind: DriveKind,
    /// Its URI (`file:///…/NAME`).
    pub uri: String,
    /// Its area.
    pub area: AreaId,
    /// It stays in the computer (a built-in disk, the drive the system runs from): no "Eject".
    pub internal: bool,
    /// Its files can only be read.
    pub read_only: bool,
}

/// One shown item.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// What the folder listing said.
    pub entry: Entry,
    /// In the trash: where it came from.
    pub trashed: Option<Trashed>,
    /// Its picture, once made.
    pub thumb: Option<Preview>,
}

/// Grid of tiles or a table of rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewMode {
    /// Tiles (boards).
    #[default]
    Grid,
    /// Rows with name, size, date, kind.
    List,
}

/// What the items are sorted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortKey {
    /// Name (collation of the user's language; folders first).
    #[default]
    Name,
    /// Size.
    Size,
    /// Last change.
    Modified,
    /// Kind (by extension).
    Kind,
}

/// Back and forward of this window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    /// Earlier folders, newest last.
    pub back: Vec<Loc>,
    /// Folders after going back, newest last.
    pub forward: Vec<Loc>,
}

impl History {
    /// Leaving `from` for a new folder: forward is forgotten.
    pub fn visit(&mut self, from: Loc) {
        if self.back.last() != Some(&from) {
            self.back.push(from);
        }
        if self.back.len() > MAX_HISTORY {
            self.back.remove(0);
        }
        self.forward.clear();
    }
}

/// Which operation a job does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobKind {
    /// Copy into a folder.
    Copy(Vec<Loc>, Loc, Policy),
    /// Move into a folder.
    Move(Vec<Loc>, Loc, Policy),
    /// Move to the trash.
    Trash(Vec<Loc>),
    /// Back from the trash (ids).
    Restore(Vec<String>),
    /// Delete for good from the trash (ids).
    Purge(Vec<String>),
    /// Empty the trash.
    Empty,
    /// Undo the newest step.
    Undo,
    /// Unpack an archive into a new folder beside it.
    Extract(Loc),
    /// The same for a locked archive, with its password.
    Unlock(Loc, String),
    /// Take one file (its path inside the archive) out of an archive, beside it; with the
    /// password of a locked archive.
    ExtractOne(Loc, String, Option<String>, Option<Loc>),
    /// Pack items into a new archive of this name in a folder.
    Pack(Vec<Loc>, Loc, String, crate::fs::archive::How),
}

/// A running job as the window shows it.
#[derive(Clone, Debug)]
pub struct Running {
    /// What it does.
    pub kind: JobKind,
    /// How far it is.
    pub progress: Progress,
    /// Its cancel switch.
    pub cancel: Cancel,
}

/// A question or panel over the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Rename (also right after "new folder"): the item and the text typed.
    Rename(Loc),
    /// Empty the trash?
    ConfirmEmpty,
    /// Delete these trash items for good?
    ConfirmPurge(Vec<String>),
    /// Properties of an item.
    Properties(Loc),
    /// Names taken: the job and the first source/target.
    Conflict(Box<JobKind>, Loc),
    /// "Save as" onto a file that is there: replace it?
    Replace(Loc),
    /// The drive is in use (eject refused).
    DriveBusy(String),
    /// Something failed: the message key and how many items.
    Failed(FsError, usize),
    /// Install an app from another system (`.deb`, `.exe`, `.msi`, `.apk`).
    Foreign(Box<crate::foreign::Sheet>),
    /// Ask for the password of a locked archive (board ArchivePassword): the archive, the one
    /// entry to take out (`None`: everything) and whether the last password was wrong.
    Password(Loc, Option<(String, Option<Loc>)>, bool),
    /// "Pack…" (board FilesPack): the archive's name and kind, a password, parts.
    Pack(Box<crate::packing::Packing>),
    /// Erase and format the drive (id, name): everything on it is lost.
    Format(String, String),
    /// What an archive holds (a look into it, nothing unpacked).
    Contents(Loc, Box<crate::fs::archive_more::Listing>),
    /// A quick look at an item (Space): its picture, the start of its text, what an archive
    /// or folder holds.
    Glance(Loc, Box<crate::glance::Glance>),
    /// The text in a picture (`crate::app::text`: the card is the app's, it reads on its own).
    Text(Loc),
}

/// A short message at the bottom (toast), optionally with Undo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// i18n key.
    pub key: &'static str,
    /// Number for the message (items).
    pub count: i64,
    /// Name for the message.
    pub name: String,
    /// Offers Undo.
    pub undo: bool,
}

/// The whole state of the window.
#[derive(Debug)]
pub struct State {
    /// Granted fixed areas (sidebar, in order) and the trash.
    pub places: Places,
    /// Mounted drives.
    pub drives: Vec<Drive>,
    /// The folder shown.
    pub folder: Loc,
    /// Items of the folder (all, unsorted).
    pub items: Vec<Item>,
    /// Names of the selected items.
    pub selected: Vec<String>,
    /// Why the folder cannot be shown.
    pub error: Option<FsError>,
    /// Grid or list, sort key and direction.
    pub look: Look,
    /// The search in the folder.
    pub search: Search,
    /// Back/forward.
    pub history: History,
    /// The dialog shown.
    pub dialog: Option<Dialog>,
    /// The running job.
    pub job: Option<Running>,
    /// The toast.
    pub notice: Option<Notice>,
    /// Clipboard and undo steps.
    pub edit: Edit,
    /// What the window follows or answers outside itself.
    pub outside: Outside,
    /// The other tabs, the second side and the pages besides a folder.
    pub sides: Sides,
}

/// The other tabs of the side in front and the second side of the window.
#[derive(Debug, Default)]
pub struct Sides {
    /// The other tabs of the side in front.
    pub tabs: Tabs,
    /// The second side of the window (two folders side by side), when shown.
    pub other: Option<Dual>,
    /// The start page, "This device", the search everywhere, the preview pane.
    pub over: crate::overview::Over,
}

/// The granted fixed areas of the sidebar, in order (without the trash; a slice of them is
/// what the sidebar lists), and whether the trash is granted.
#[derive(Debug, Default)]
pub struct Places {
    /// The areas.
    pub areas: Vec<AreaId>,
    /// The trash is granted (not in a picker).
    pub trash: bool,
}

impl std::ops::Deref for Places {
    type Target = [AreaId];

    fn deref(&self) -> &[AreaId] {
        &self.areas
    }
}

/// A folder view that is not in front: another tab, or the second side of the window.
#[derive(Debug)]
pub struct Pane {
    /// What it shows: the folder, or a page besides it (a new tab begins on the start page).
    pub page: crate::overview::Page,
    /// The folder.
    pub folder: Loc,
    /// Its items (a tab behind keeps none: they are listed again when it comes to the front).
    pub items: Vec<Item>,
    /// Names of the selected items.
    pub selected: Vec<String>,
    /// Why the folder cannot be shown.
    pub error: Option<FsError>,
    /// Grid or list, sort.
    pub look: Look,
    /// The search in the folder.
    pub search: Search,
    /// Back/forward.
    pub history: History,
}

impl Pane {
    /// A view of `folder` (listed when it is shown).
    pub fn at(folder: Loc, look: Look) -> Pane {
        Pane {
            page: crate::overview::Page::Folder,
            folder,
            items: Vec::new(),
            selected: Vec::new(),
            error: None,
            look,
            search: Search::default(),
            history: History::default(),
        }
    }
}

/// Most tabs of one side (each kept tab is small: no items).
pub const MAX_TABS: usize = 32;
/// Most closed tabs kept for Ctrl+Shift+T.
pub const MAX_CLOSED: usize = 16;

/// The tabs of one side besides the one in front, in their order around it.
#[derive(Debug, Default)]
pub struct Tabs {
    /// Tabs before the one in front (its index is `before.len()`).
    pub before: Vec<Pane>,
    /// Tabs after it.
    pub after: Vec<Pane>,
    /// Closed tabs, newest last.
    pub closed: Vec<Pane>,
}

impl Tabs {
    /// All tabs, the one in front included.
    pub fn count(&self) -> usize {
        self.before.len() + 1 + self.after.len()
    }
}

/// The second side of the window: its view and tabs, and where it stands.
#[derive(Debug)]
pub struct Dual {
    /// The view of the other side (its items are kept listed).
    pub pane: Pane,
    /// Its tabs.
    pub tabs: Tabs,
    /// The other side stands at the start edge (left in English, right in Arabic).
    pub at_start: bool,
}

/// "Send to ▸" asked for from the desktop: the targets as a menu on the item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Offer {
    /// Not asked for, or answered.
    #[default]
    No,
    /// Asked for; the menu opens as soon as there is a target.
    Wanted,
    /// The menu is open.
    Open,
}

/// What the window follows or answers outside itself.
#[derive(Debug, Default)]
pub struct Outside {
    /// An installation that goes on after its sheet was closed: the job and the file's name
    /// (its end is said in a notice).
    pub foreign_job: Option<(u64, String)>,
    /// This window is a picker: the request it answers (`None`: an ordinary window).
    pub pick: Option<crate::pick::Pick>,
    /// Order of day, month and year in the dates shown (the person's `region.format.date`,
    /// handed over by the app launcher).
    pub date_order: ultar_i18n::datefmt::DateOrder,
    /// The paired devices a file can be sent to right now (`mesh.state`: paired,
    /// connected, keeping files) – the submenu of "Send to device".
    pub devices: Vec<crate::service::Device>,
    /// The desktop asked for "Send to ▸" of the selected item.
    pub offer: Offer,
    /// The selected item is scrolled into view with the next tree ("Show in folder").
    pub reveal: bool,
    /// "Save as" just opened: the name field gets the keyboard with the first tree that has a
    /// size, so that Enter saves under the suggested name.
    pub naming: bool,
    /// The separated areas, "show all data" and the shares (`crate::outer`).
    pub outer: crate::outer::Outer,
}

/// The search in the folder: the text and what matches it.
#[derive(Debug, Default)]
pub struct Search {
    /// The search text.
    pub query: String,
    /// Names that match the search by name or content (`None`: no search).
    pub hits: Option<Vec<String>>,
    /// A phone shows the field (a wide window always does).
    pub open: bool,
}

/// How the items are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// Grid or list.
    pub view: ViewMode,
    /// Sort key and ascending.
    pub sort: (SortKey, bool),
    /// The person works with the fingers.
    pub touch: bool,
}

/// What the window keeps for editing: the clipboard and the undo steps.
#[derive(Debug, Default)]
pub struct Edit {
    /// Cut or copied items (cut = true).
    pub clipboard: Option<(Vec<Loc>, bool)>,
    /// Undo steps.
    pub undo: UndoStack,
}

impl State {
    /// A window on `folder`.
    pub fn new(places: Vec<AreaId>, has_trash: bool, folder: Loc) -> State {
        State {
            places: Places {
                areas: places,
                trash: has_trash,
            },
            drives: Vec::new(),
            folder,
            items: Vec::new(),
            selected: Vec::new(),
            error: None,
            look: Look {
                view: ViewMode::Grid,
                sort: (SortKey::Name, true),
                touch: false,
            },
            search: Search::default(),
            history: History::default(),
            dialog: None,
            job: None,
            notice: None,
            edit: Edit::default(),
            outside: Outside::default(),
            sides: Sides::default(),
        }
    }

    /// `true` when the trash is shown.
    pub fn in_trash(&self) -> bool {
        self.folder.area == AreaId::Trash
    }

    /// Locations of the selected items.
    pub fn selection(&self) -> Vec<Loc> {
        self.selected
            .iter()
            .filter_map(|n| self.folder.child(n).ok())
            .collect()
    }

    /// Trash ids of the selected items (in the trash).
    pub fn selected_ids(&self) -> Vec<String> {
        if self.in_trash() {
            self.selected.clone()
        } else {
            Vec::new()
        }
    }

    /// The item called `name`.
    pub fn item(&self, name: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.entry.name == name)
    }
}

/// The icon kind of a file name (folders and links are told by [`Kind`]).
pub fn file_kind(entry: &Entry) -> FileKind {
    if entry.kind == Kind::Folder {
        return FileKind::Folder;
    }
    if entry.kind == Kind::Link {
        return FileKind::Link;
    }
    let lower = entry.name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "tif" | "tiff" => FileKind::Image,
        "xlsx" | "xls" | "ods" | "csv" => FileKind::Sheet,
        "docx" | "doc" | "odt" | "rtf" | "pdf" => FileKind::Text,
        "txt" | "md" | "log" | "ini" | "conf" | "cfg" | "toml" | "json" | "yaml" | "yml"
        | "xml" | "rs" | "py" | "sh" | "c" | "h" | "cpp" | "js" | "ts" | "css" | "ftl" => {
            FileKind::Plain
        }
        "mp3" | "ogg" | "flac" | "wav" | "m4a" | "opus" => FileKind::Audio,
        "mp4" | "mkv" | "webm" | "avi" | "mov" => FileKind::Video,
        "zip" | "tar" | "gz" | "xz" | "zst" | "7z" | "uap" | "deb" => FileKind::Archive,
        "html" | "htm" => FileKind::Web,
        _ => FileKind::Other,
    }
}

/// Kinds of items for icons, sorting and the default app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileKind {
    /// A folder.
    Folder,
    /// A text document (Word, PDF …).
    Text,
    /// Plain text: notes, settings files, code.
    Plain,
    /// A spreadsheet.
    Sheet,
    /// A picture.
    Image,
    /// Sound.
    Audio,
    /// Film.
    Video,
    /// An archive or package.
    Archive,
    /// A web page.
    Web,
    /// A symbolic link.
    Link,
    /// Anything else.
    Other,
}

impl FileKind {
    /// i18n key of the kind's name (list view, properties).
    pub fn key(self) -> &'static str {
        match self {
            FileKind::Folder => "files.kind.folder",
            FileKind::Text | FileKind::Plain => "files.kind.text",
            FileKind::Sheet => "files.kind.sheet",
            FileKind::Image => "files.kind.image",
            FileKind::Audio => "files.kind.audio",
            FileKind::Video => "files.kind.video",
            FileKind::Archive => "files.kind.archive",
            FileKind::Web => "files.kind.web",
            FileKind::Link => "files.kind.link",
            FileKind::Other => "files.kind.other",
        }
    }
}
