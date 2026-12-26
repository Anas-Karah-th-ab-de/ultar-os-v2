//! The dialog's state: pure data, no input/output.

use crate::args::{Mode, Request};
use crate::name::NameError;
use crate::place::{Entry, FsError, Kind, Loc};
use ultar_bus::messages::volumes::VolumesState;

/// The area whose folders are the drives.
pub const DRIVES: &str = "removable";

/// How the dialog ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Closed without a choice.
    Cancelled,
    /// These files (or, when folders were asked for, folders) were chosen.
    Opened {
        /// What every one of them is.
        kind: Kind,
        /// Where they are.
        locs: Vec<Loc>,
    },
    /// The file is to be saved here.
    Saved {
        /// The folder.
        folder: Loc,
        /// The file's name, with its ending.
        name: String,
        /// Index of the chosen format; `None` when no format was offered.
        format: Option<usize>,
    },
}

/// What the entries are ordered by (folders always come first).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    /// The name.
    #[default]
    Name,
    /// The kind (document, sheet …), then the name.
    Kind,
}

/// The order of the entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    /// By what.
    pub by: SortBy,
    /// Ascending.
    pub ascending: bool,
}

impl Default for Sort {
    fn default() -> Sort {
        Sort {
            by: SortBy::Name,
            ascending: true,
        }
    }
}

/// What the folder part shows besides the entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The entries of the folder: folders first, in the order of [`State::sort`].
    pub entries: Vec<Entry>,
    /// The folder has more entries than are read.
    pub truncated: bool,
    /// Files that are there but not of the kind asked for.
    pub filtered: usize,
    /// The folder could not be read.
    pub error: Option<FsError>,
}

/// What `save` adds: the name field and the format.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Naming {
    /// The text of the name field.
    pub name: String,
    /// Index of the chosen format.
    pub format: usize,
    /// Why the name was not taken.
    pub error: Option<NameError>,
    /// A file of this name exists: "Replace?" is asked.
    pub replace: Option<String>,
}

/// The whole state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// What was asked for.
    pub request: Request,
    /// Names of the granted areas, in the order of the roots.
    pub places: Vec<String>,
    /// The folder shown; `None` when no area is granted.
    pub folder: Option<Loc>,
    /// What is in it.
    pub shown: Shown,
    /// The order of the entries.
    pub sort: Sort,
    /// Names of the selected entries.
    pub selected: Vec<String>,
    /// Name and format of `save`.
    pub naming: Naming,
    /// What the drive service tells of the drives: their folders have the kernel's names.
    pub drives: VolumesState,
    /// Set when the dialog is done.
    pub outcome: Option<Outcome>,
}

impl State {
    /// The state at the start: `folder` shown, nothing listed yet.
    pub fn new(request: Request, places: Vec<String>, folder: Option<Loc>) -> State {
        let name = match &request.mode {
            Mode::Save(s) => s.name.clone(),
            Mode::Open(_) => String::new(),
        };
        State {
            request,
            places,
            folder,
            shown: Shown::default(),
            sort: Sort::default(),
            selected: Vec::new(),
            naming: Naming {
                name,
                ..Naming::default()
            },
            drives: VolumesState::default(),
            outcome: None,
        }
    }

    /// Whether the folder shown is in the area of the drives.
    pub fn on_drives(&self) -> bool {
        let area = self.folder.as_ref().and_then(|f| self.places.get(f.root));
        area.is_some_and(|area| area == DRIVES)
    }

    /// Whether the folder shown is the list of the drives itself.
    pub fn lists_drives(&self) -> bool {
        self.on_drives() && self.folder.as_ref().is_some_and(|f| f.parts.is_empty())
    }

    /// The entry called `name`.
    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.shown.entries.iter().find(|e| e.name == name)
    }

    /// The selected entries of `kind`, in the order shown.
    pub fn selected_of(&self, kind: Kind) -> Vec<&Entry> {
        self.shown
            .entries
            .iter()
            .filter(|e| e.kind == kind && self.selected.contains(&e.name))
            .collect()
    }

    /// `true` for `save`.
    pub fn is_save(&self) -> bool {
        matches!(self.request.mode, Mode::Save(_))
    }

    /// `true` when several entries may be selected.
    pub fn is_multiple(&self) -> bool {
        matches!(&self.request.mode, Mode::Open(o) if o.multiple)
    }

    /// `true` when folders are chosen instead of files.
    pub fn wants_folders(&self) -> bool {
        matches!(&self.request.mode, Mode::Open(o) if o.folders)
    }
}
