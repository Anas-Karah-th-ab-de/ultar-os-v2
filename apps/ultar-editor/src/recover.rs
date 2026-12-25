//! Unsaved text survives a crash, a power cut and the end of the session: while the document
//! has changes that are not saved, a copy of the text is written now and then into the app's
//! own data folder – never beside the person's file. Saving or giving the changes up removes
//! it. The next start finds the copy and offers it; the file itself is not touched until the
//! person saves.
//!
//! Every window has a copy of its own, also when two windows show the same file or two new
//! documents: a copy lives in a *slot* (`<id>-<n>`), and a window holds the lock of its slot
//! as long as it runs. A copy whose slot is locked belongs to a running window and is not
//! offered.

use crate::doc::Doc;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_office::slots::{self, Slot};

/// Shortest time between two copies of a text that goes on changing.
pub const INTERVAL: Duration = Duration::from_secs(10);
/// The endings of a slot's files: the text, and what it belongs to.
const TEXT: &str = "txt";
const ABOUT: &str = "about";

/// A copy left by a window that did not end in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The file it belongs to (`None`: it had no path here).
    pub path: Option<PathBuf>,
    /// The name it was shown under (`None`: a new document).
    pub name: Option<String>,
    /// The text.
    pub text: String,
}

/// The place of this window's copy. Without a data folder nothing is written.
#[derive(Default)]
pub struct Recovery {
    dir: Option<PathBuf>,
    slot: Option<Slot>,
    /// The state of the document the copy holds.
    copied: Option<u64>,
    last: Option<Duration>,
}

/// What the copy in `slot` holds.
fn read(slot: &Slot) -> Option<Found> {
    let text = std::fs::read_to_string(slot.file(TEXT)).ok()?;
    let about = std::fs::read_to_string(slot.file(ABOUT)).unwrap_or_default();
    let (kind, value) = about.split_once('\n').unwrap_or(("", ""));
    let path = (kind == "path").then(|| PathBuf::from(value));
    let of_path = path.as_deref().and_then(Path::file_name);
    let name = match kind {
        "path" => of_path.map(|n| n.to_string_lossy().into_owned()),
        "name" => Some(value.to_owned()),
        _ => None,
    };
    Some(Found { path, name, text })
}

impl Recovery {
    /// Copies go into `dir` (made when the first one is written or looked for).
    pub fn new(dir: PathBuf) -> Recovery {
        Recovery {
            dir: Some(dir),
            ..Recovery::default()
        }
    }

    /// Looks for a copy no running window owns: one of `path`; for a start without a file
    /// one of a new document, then one of any file. This window then owns its slot, so the
    /// copy is there until it is answered.
    pub fn find(&mut self, path: Option<&Path>) -> Option<Found> {
        let dir = self.dir.clone()?;
        self.slot = None;
        let others = path.is_none().then(|| slots::orphans_of_any(&dir, TEXT));
        let mut orphans = slots::orphans(&dir, path, TEXT).chain(others.into_iter().flatten());
        let (slot, found) = orphans.find_map(|slot| read(&slot).map(|found| (slot, found)))?;
        self.slot = Some(slot);
        Some(found)
    }

    /// The copy called `name` that a tab of the last session left ([`Recovery::name`]): this
    /// document owns it from now on. `false`: there is none, or a running window has it.
    pub fn adopt(&mut self, name: &str) -> bool {
        let dir = self.dir.as_deref();
        self.slot = dir.and_then(|d| slots::named(d, name, TEXT));
        self.slot.is_some()
    }

    /// What the copy this document owns holds.
    pub fn read(&self) -> Option<Found> {
        self.slot.as_ref().and_then(read)
    }

    /// The name of the copy this document owns (what the session remembers).
    pub fn name(&self) -> Option<String> {
        self.slot.as_ref().and_then(Slot::name)
    }

    /// Time passes (`now` from any steady clock): writes the copy when `doc` has unsaved
    /// changes the copy does not hold, at most every [`INTERVAL`]; removes it when there is
    /// nothing unsaved any more.
    pub fn tick(&mut self, doc: &Doc, now: Duration) {
        if !doc.dirty() {
            if self.copied.is_some() {
                self.clear();
            }
            return;
        }
        if self.copied == Some(doc.revision())
            || self.last.is_some_and(|t| now.saturating_sub(t) < INTERVAL)
        {
            return;
        }
        self.last = Some(now);
        if self.write(doc).is_some() {
            self.copied = Some(doc.revision());
        }
    }

    fn write(&mut self, doc: &Doc) -> Option<()> {
        if self.slot.is_none() {
            self.slot = slots::free(self.dir.as_deref()?, doc.path.as_deref(), TEXT);
        }
        let slot = self.slot.as_ref()?;
        let about = match (&doc.path, doc.name()) {
            (Some(p), _) => format!("path\n{}", p.to_string_lossy()),
            (None, Some(name)) => format!("name\n{name}"),
            (None, None) => "new\n".to_owned(),
        };
        // what it belongs to first: a copy is never without its name
        ultar_office::replace::replace(&slot.file(ABOUT), about.as_bytes()).ok()?;
        ultar_office::replace::replace(&slot.file(TEXT), doc.buffer.text.as_bytes()).ok()
    }

    /// Removes the copy: the text is saved, or the person gave the changes up. The next
    /// copy may belong to another document and looks for a slot again.
    pub fn clear(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.remove(&[TEXT, ABOUT]);
        }
        self.copied = None;
        self.last = None;
    }

    /// The person answered "later": the found copy stays where it is, this window's own
    /// copies go elsewhere.
    pub fn leave(&mut self) {
        self.slot = None;
        self.copied = None;
    }

    /// The person took the found copy: the document holds it unsaved, and the copy stays
    /// until the document is saved or given up.
    pub fn taken(&mut self, doc: &Doc) {
        self.copied = Some(doc.revision());
    }
}

/// The app's own data ([`slots::data_dir`]): the copies are in `recover`, the sessions in
/// `session` below it. `None` when the app has none.
pub fn data_dir() -> Option<PathBuf> {
    slots::data_dir("ultar-editor")
}
