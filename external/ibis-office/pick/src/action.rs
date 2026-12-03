//! Everything that can happen in the dialog: what a node of the tree means ([`Target`]),
//! what the person or the file system did ([`Msg`]) and what the logic asks the glue to do
//! ([`Effect`]).

use crate::place::{FsError, Listing, Probe};

/// What an operable node of the tree stands for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// An area in the list of places (index of the root).
    Place(usize),
    /// The places as one select (narrow windows).
    Places,
    /// "Up": the folder above.
    Up,
    /// A step of the breadcrumbs: this many names below the root.
    Crumb(usize),
    /// The table of entries.
    Items,
    /// "Try again" after a folder could not be read.
    Retry,
    /// The name field of `save`.
    Name,
    /// The format select of `save`.
    Format,
    /// "Cancel".
    Cancel,
    /// "Open" / "Save" / "Choose".
    Primary,
    /// "Replace" in the question about an existing file.
    Replace,
    /// "Keep" in that question.
    Keep,
}

/// One event for the logic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// An area was chosen.
    Place(usize),
    /// "Up".
    Up,
    /// A step of the breadcrumbs.
    Crumb(usize),
    /// The selection of the list is now these names.
    Select(Vec<String>),
    /// An entry was opened (double click, Enter).
    Open(String),
    /// A column header was chosen: the column and whether ascending.
    Sort(usize, bool),
    /// The main button.
    Primary,
    /// "Cancel", or the window was closed.
    Cancel,
    /// Escape.
    Escape,
    /// The name field now holds this text.
    Name(String),
    /// A format was chosen.
    Format(usize),
    /// Read the folder again.
    Retry,
    /// The folder was read.
    Listed(Result<Listing, FsError>),
    /// What has the name to save under.
    Probed(String, Result<Probe, FsError>),
    /// The answer to "Replace?".
    Replace(bool),
}

/// Input/output the logic asks for; the answer comes back as a [`Msg`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Read the folder shown ([`Msg::Listed`]).
    List,
    /// Look what has this name in the folder shown ([`Msg::Probed`]).
    Probe(String),
}
