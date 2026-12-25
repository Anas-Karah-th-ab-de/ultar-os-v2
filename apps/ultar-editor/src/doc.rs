//! The document: the office library's [`Buffer`] with an index of line starts (the view asks
//! for single lines), its file, and saving through a temporary file and a rename.

use crate::colors::Colors;
use std::path::{Path, PathBuf};
use ultar_office::code::Buffer;
use ultar_office::stamp::{self, Stamp};
use ultar_place::locate::{self, Search};
use ultar_textview::{Pos, Source};
use ultar_ui::tokens::ColorRole;

/// Largest file opened (bigger files stay closed with a message).
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// One step of indentation (Enter keeps the indentation of the line).
pub const INDENT: &str = "    ";

/// Why a file could not be opened or saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocError {
    /// The system refused (permission, read-only place).
    Denied,
    /// The file or its folder does not exist.
    Missing,
    /// A file of that name exists (save as).
    Exists,
    /// A name that cannot be used.
    BadName,
    /// Larger than [`MAX_BYTES`].
    TooBig,
    /// Any other input/output error.
    Io,
}

impl DocError {
    /// The message key of the reason.
    pub fn key(self) -> &'static str {
        match self {
            DocError::Denied => "editor.reason.denied",
            DocError::Missing => "editor.reason.missing",
            DocError::Exists => "editor.reason.exists",
            DocError::BadName => "editor.reason.name",
            DocError::TooBig | DocError::Io => "editor.reason.io",
        }
    }

    pub(crate) fn of(e: &std::io::Error) -> DocError {
        match e.kind() {
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                DocError::Denied
            }
            std::io::ErrorKind::NotFound => DocError::Missing,
            std::io::ErrorKind::AlreadyExists => DocError::Exists,
            _ => DocError::Io,
        }
    }
}

/// An open document.
pub struct Doc {
    /// Text, caret, selection, undo.
    pub buffer: Buffer,
    /// The file; `None` for a new document not saved yet.
    pub path: Option<PathBuf>,
    starts: Vec<usize>,
    /// The name of a document that was handed over open (it has no path here).
    label: Option<String>,
    /// The open file such a document is saved into: the file the person chose to edit,
    /// or the one the launcher made where the person chose ("save as" through the picker).
    kept: Option<ultar_pick::Kept>,
    /// How the file looked when it was read or last saved here (a change from outside is
    /// asked about before saving over it).
    stamp: Option<Stamp>,
    /// Counts every change of the text (what the recovery copy holds).
    revision: u64,
    /// The colours of the text by the file's kind.
    colors: Colors,
    /// Where a file that was handed over open lies in the app's own areas.
    search: Search,
}

impl Source for Doc {
    fn lines(&self) -> usize {
        self.starts.len()
    }
    fn line(&self, i: usize) -> &str {
        let Some(&start) = self.starts.get(i) else {
            return "";
        };
        let end = self
            .starts
            .get(i + 1)
            .map_or(self.buffer.text.len(), |next| next - 1);
        self.buffer.text.get(start..end).unwrap_or("")
    }
    fn colors(&self, i: usize) -> Vec<(usize, usize, ColorRole)> {
        self.colors.of(self, i)
    }
}

impl Doc {
    /// An empty, new document.
    pub fn new() -> Doc {
        Doc::from_buffer(Buffer::new(""), None)
    }

    fn from_buffer(buffer: Buffer, path: Option<PathBuf>) -> Doc {
        let mut d = Doc {
            buffer,
            path,
            starts: Vec::new(),
            label: None,
            kept: None,
            stamp: None,
            revision: ultar_pick::first_change(),
            colors: Colors::default(),
            search: Search::default(),
        };
        d.reindex();
        d
    }

    /// Opens `path` (its encoding and line ends are kept for saving).
    pub fn open(path: &Path) -> Result<Doc, DocError> {
        let size = std::fs::metadata(path).map_err(|e| DocError::of(&e))?.len();
        if size > MAX_BYTES {
            return Err(DocError::TooBig);
        }
        // taken before reading: a write in between is asked about, never lost
        let seen = Stamp::of_path(path);
        let bytes = std::fs::read(path).map_err(|e| DocError::of(&e))?;
        let mut doc = Doc::from_buffer(Buffer::from_bytes(&bytes), Some(path.to_path_buf()));
        doc.stamp = seen;
        Ok(doc)
    }

    /// The name shown in the title (`None`: a new document).
    pub fn name(&self) -> Option<String> {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .or_else(|| self.label.clone())
    }

    /// `true` when there are unsaved changes.
    pub fn dirty(&self) -> bool {
        self.buffer.dirty
    }

    /// `true` for a new document nothing was typed into: another one may take its tab.
    pub fn untouched(&self) -> bool {
        self.name().is_none() && !self.dirty() && self.buffer.text.is_empty()
    }

    /// Looks for the place of a file that was handed over open below `areas`, so the next
    /// start can open it again ([`Doc::whereabouts`]).
    pub fn look_for_place(&mut self, areas: &Path) {
        if let (Some(kept), Some(name)) = (&self.kept, &self.label) {
            self.search = Search::start(kept.file(), name, areas);
        }
    }

    /// The path the document can be opened again at, as far as it is known here.
    pub fn whereabouts(&mut self) -> Option<PathBuf> {
        let path = self.path.clone();
        path.or_else(|| self.search.place().map(Path::to_path_buf))
    }

    /// Which file the document lives in (device and inode); `None`: none, or it is gone.
    pub fn identity(&self) -> Option<(u64, u64)> {
        match (&self.kept, &self.path) {
            (Some(kept), _) => locate::identity(kept.file()),
            (None, path) => path.as_deref().and_then(locate::identity_at),
        }
    }

    /// Puts the caret back where it was: byte `at`, or the end of a text that is shorter now.
    pub fn go_back_to(&mut self, at: usize) {
        self.buffer.cur = self.offset_of(self.pos_of(at.min(self.buffer.text.len())));
    }

    /// Rebuilds the line index (after every change of the text).
    pub fn reindex(&mut self) {
        self.revision += 1;
        self.starts.clear();
        self.starts.push(0);
        let text = &self.buffer.text;
        self.starts
            .extend(text.match_indices('\n').map(|(i, _)| i + 1));
        self.colors.reset(self.name().as_deref(), text.len());
    }

    /// The state of the text: another number after every change, and never one another
    /// document has.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Puts the text of a recovery copy into the document, unsaved and as one undo step
    /// (undo shows the file's own text). `name`: what a document without a path was called.
    pub fn restore(&mut self, text: &str, name: Option<&str>) {
        self.buffer.set_text(text);
        self.buffer.dirty = true;
        if self.path.is_none() {
            self.label = name.map(str::to_owned);
        }
        self.reindex();
    }

    /// The caret as line and byte in the line.
    pub fn caret(&self) -> Pos {
        self.pos_of(self.buffer.cur)
    }

    /// The selection as two places, if any.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        self.buffer
            .selection()
            .map(|(a, b)| (self.pos_of(a), self.pos_of(b)))
    }

    /// A byte offset in the text as line and byte in the line.
    pub fn pos_of(&self, at: usize) -> Pos {
        let line = self.starts.partition_point(|s| *s <= at).saturating_sub(1);
        Pos::new(line, at - self.starts[line.min(self.starts.len() - 1)])
    }

    /// A place as byte offset in the text (clamped to the line, on a character boundary).
    pub fn offset_of(&self, p: Pos) -> usize {
        let line = p.line.min(self.starts.len() - 1);
        let text = self.line(line);
        let mut byte = p.byte.min(text.len());
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        self.starts[line] + byte
    }

    /// Line and column (in characters, from 1) of the caret, for the status line.
    pub fn line_col(&self) -> (usize, usize) {
        let p = self.caret();
        let col = self
            .line(p.line)
            .get(..p.byte)
            .map_or(0, |s| s.chars().count());
        (p.line + 1, col + 1)
    }

    /// Puts the caret at the start of `line` (from 0; behind the end: of the last one).
    pub fn go_to_line(&mut self, line: usize) {
        self.buffer.cur = self.offset_of(Pos::new(line, 0));
    }

    /// Saves to its file: a temporary file next to it, synced, then renamed over it.
    pub fn save(&mut self) -> Result<(), DocError> {
        if let Some(kept) = self.kept.as_mut() {
            // whole or not at all: the launcher moves a finished copy onto the file
            let saved = kept.save(&self.buffer.to_bytes());
            saved.map_err(|e| DocError::of(&e))?;
            self.buffer.dirty = false;
            self.stamp = Stamp::of_file(kept.file());
            return Ok(());
        }
        let path = self.path.clone().ok_or(DocError::BadName)?;
        write_replacing(&path, &self.buffer.to_bytes())?;
        self.buffer.dirty = false;
        self.stamp = Stamp::of_path(&path);
        Ok(())
    }

    /// `true` when another program wrote the file since it was read or last saved here
    /// (its time of change or its size differ, or it was replaced by another file).
    pub fn changed_outside(&self) -> bool {
        let now = match (&self.kept, &self.path) {
            (Some(kept), _) => Stamp::of_file(kept.file()),
            (None, Some(path)) => Stamp::of_path(path),
            (None, None) => None,
        };
        stamp::changed(self.stamp, now)
    }

    /// Saves the text as a copy beside its file (`name (2).txt`) and lives there from then
    /// on; the file another program changed stays as it is. Only for a document with a path
    /// (one handed over open is copied through the picker).
    pub fn save_copy(&mut self) -> Result<(), DocError> {
        let copy = self.path.as_deref().and_then(stamp::copy_path);
        self.save_as(&copy.ok_or(DocError::BadName)?)
    }

    /// Saves a new document as `path` (which must not exist yet).
    pub fn save_as(&mut self, path: &Path) -> Result<(), DocError> {
        if path.exists() {
            return Err(DocError::Exists);
        }
        write_replacing(path, &self.buffer.to_bytes())?;
        self.path = Some(path.to_path_buf());
        self.kept = None;
        self.label = None;
        self.buffer.dirty = false;
        self.stamp = Stamp::of_path(path);
        self.named();
        Ok(())
    }
}

impl Doc {
    /// `true` when saving needs no question: the document has a file that can be written.
    pub fn has_place(&self) -> bool {
        self.path.is_some() || self.kept.as_ref().is_some_and(|k| !k.read_only())
    }

    /// Reads a document from the open `file` the person chose in the picker. The editor
    /// gets no path, only `name` to show; saving it asks for a place.
    pub fn read_from(file: &mut impl std::io::Read, name: &str) -> Result<Doc, DocError> {
        let bytes = ultar_pick::read_bounded(file, MAX_BYTES)
            .map_err(|e| DocError::of(&e))?
            .ok_or(DocError::TooBig)?;
        let mut doc = Doc::from_buffer(Buffer::from_bytes(&bytes), None);
        doc.label = Some(name.to_owned());
        doc.named();
        Ok(doc)
    }

    /// Opens the document from the open `file` the person chose to edit and keeps the
    /// file: saving goes into this same file, without a question.
    pub fn open_from(file: impl Into<ultar_pick::Kept>, name: &str) -> Result<Doc, DocError> {
        let kept = file.into();
        let seen = Stamp::of_file(kept.file());
        let mut doc = Doc::read_from(&mut kept.file(), name)?;
        doc.kept = Some(kept);
        doc.stamp = seen;
        Ok(doc)
    }

    /// Names the saved file the document lives in (`None`: never saved); it changes when
    /// the editor shows another file.
    pub fn shared_key(&self) -> Option<String> {
        match (&self.kept, &self.path) {
            (Some(kept), _) => kept.key(),
            (None, path) => path.as_ref().map(|p| p.to_string_lossy().into_owned()),
        }
    }

    /// The saved file of the document, open: what is offered for handing over to another
    /// device while nothing is unsaved.
    pub fn shared_file(&self) -> Option<std::fs::File> {
        match (&self.kept, &self.path) {
            (Some(kept), _) => kept.file().try_clone().ok(),
            (None, path) => path.as_ref().and_then(|p| std::fs::File::open(p).ok()),
        }
    }

    /// Saves into the open, new `file` the launcher made where the person chose ("save
    /// as" through the picker) and keeps it: later saves go into the same file.
    pub fn save_into(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), DocError> {
        let mut kept = file.into();
        let saved = kept.save(&self.buffer.to_bytes());
        saved.map_err(|e| DocError::of(&e))?;
        self.lives_in(kept, name);
        self.landed(self.revision);
        Ok(())
    }

    /// Another handle on the open file the document lives in, to save on a thread of its own
    /// (`app/saving.rs`).
    pub(crate) fn kept_twin(&self) -> Result<ultar_pick::Kept, DocError> {
        let kept = self.kept.as_ref().ok_or(DocError::BadName)?;
        kept.twin().map_err(|e| DocError::of(&e))
    }

    /// The document lives in the open file `kept`, called `name`, from now on.
    pub(crate) fn lives_in(&mut self, kept: ultar_pick::Kept, name: &str) {
        self.path = None;
        self.label = Some(name.to_owned());
        self.kept = Some(kept);
        self.named();
    }

    /// The handle a save ended with: a save replaces the file, the next one needs the new one.
    /// Another file than before, though the save failed (the launcher's answer was lost after
    /// it moved the copy), is this document's own text, not a change from outside.
    pub(crate) fn refresh_kept(&mut self, kept: ultar_pick::Kept) {
        if self.kept.as_ref().and_then(|k| k.key()) != kept.key() {
            self.stamp = Stamp::of_file(kept.file());
        }
        self.kept = Some(kept);
    }

    /// The text as it was at `revision` is in the document's open file now; what was typed
    /// since then stays unsaved.
    pub(crate) fn landed(&mut self, revision: u64) {
        self.stamp = self.kept.as_ref().and_then(|k| Stamp::of_file(k.file()));
        if revision == self.revision {
            self.buffer.dirty = false;
        }
    }

    /// The document has another name: its ending says how the text is coloured.
    fn named(&mut self) {
        self.colors
            .reset(self.name().as_deref(), self.buffer.text.len());
    }
}

impl Default for Doc {
    fn default() -> Doc {
        Doc::new()
    }
}

fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), DocError> {
    ultar_office::replace::replace(path, bytes).map_err(|e| DocError::of(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-editor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap_or_default();
        d
    }

    #[test]
    fn lines_and_places() {
        let mut d = Doc::new();
        d.buffer.insert("سطر أول\nsecond\n");
        d.reindex();
        assert_eq!(d.lines(), 3);
        assert_eq!((d.line(0), d.line(1), d.line(2)), ("سطر أول", "second", ""));
        assert_eq!(d.caret(), Pos::new(2, 0));
        let off = d.offset_of(Pos::new(1, 3));
        assert_eq!(d.pos_of(off), Pos::new(1, 3));
        // inside a two-byte letter: moved back to its start
        assert_eq!(d.offset_of(Pos::new(0, 1)), 0);
        d.buffer.cur = d.offset_of(Pos::new(0, "سطر".len()));
        assert_eq!(d.line_col(), (1, 4));
    }

    #[test]
    fn open_edit_save_keeps_the_encoding() {
        let d0 = dir("save");
        let path = d0.join("a.txt");
        std::fs::write(&path, b"one\r\ntwo\r\n").unwrap_or_default();
        let mut d = Doc::open(&path).unwrap_or_default();
        assert_eq!(d.lines(), 3);
        d.buffer.cur = d.buffer.text.len();
        d.buffer.insert("ثلاثة");
        d.reindex();
        assert!(d.dirty());
        assert_eq!(d.save(), Ok(()));
        assert!(!d.dirty());
        let saved = std::fs::read(&path).unwrap_or_default();
        assert_eq!(saved, "one\r\ntwo\r\nثلاثة".as_bytes());
        assert!(!d0.join(".a.txt.part").exists());
        let mut n = Doc::new();
        assert_eq!(n.save_as(&path), Err(DocError::Exists));
        assert_eq!(n.save_as(&d0.join("b.txt")), Ok(()));
        assert_eq!(n.name().as_deref(), Some("b.txt"));
        let _ = std::fs::remove_dir_all(&d0);
    }

    #[test]
    fn missing_files_say_so() {
        assert_eq!(
            Doc::open(Path::new("/nonexistent/x.txt")).err(),
            Some(DocError::Missing)
        );
    }
}

#[cfg(test)]
mod handed_over_tests {
    use super::*;

    fn file_in(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-editor-fd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap_or_default();
        d.join("doc.txt")
    }

    #[test]
    fn a_document_opens_from_an_open_file_and_has_only_its_name() {
        let path = file_in("open");
        std::fs::write(&path, "one\ntwo\n").unwrap_or_default();
        let Ok(mut file) = std::fs::File::open(&path) else {
            panic!("open");
        };
        let Ok(doc) = Doc::read_from(&mut file, "doc.txt") else {
            panic!("read");
        };
        assert_eq!(doc.name().as_deref(), Some("doc.txt"));
        assert!(doc.path.is_none() && !doc.has_place() && !doc.dirty());
        assert_eq!(doc.lines(), 3);
        assert_eq!(doc.line(1), "two");
    }

    #[test]
    fn save_as_goes_through_a_write_only_file_and_later_saves_into_it_again() {
        let path = file_in("save");
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        let Ok(file) = made else {
            panic!("create");
        };
        let mut doc = Doc::from_buffer(Buffer::new("a long first text\n"), None);
        assert!(doc.save_into(file, "doc.txt").is_ok());
        assert_eq!(
            std::fs::read(&path).unwrap_or_default(),
            b"a long first text\n"
        );
        assert!(doc.has_place() && doc.path.is_none());
        assert_eq!(doc.name().as_deref(), Some("doc.txt"));
        doc.buffer = Buffer::new("short\n");
        doc.reindex();
        assert!(doc.save().is_ok());
        assert_eq!(std::fs::read(&path).unwrap_or_default(), b"short\n");
    }

    #[test]
    fn a_file_chosen_to_edit_is_saved_into_itself() {
        let path = file_in("edit");
        std::fs::write(&path, "one\ntwo\n").unwrap_or_default();
        let chosen = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path);
        let Ok(file) = chosen else {
            panic!("open");
        };
        let Ok(mut doc) = Doc::open_from(file, "doc.txt") else {
            panic!("read");
        };
        assert!(doc.has_place() && doc.path.is_none() && !doc.dirty());
        assert_eq!(doc.line(1), "two");
        doc.buffer = Buffer::new("1\n");
        doc.reindex();
        assert!(doc.save().is_ok());
        assert_eq!(std::fs::read(&path).unwrap_or_default(), b"1\n");
    }
}
