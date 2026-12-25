//! Opening documents in the reader: from a path or URI, from the open file the system
//! picker hands over, again with a password, or failing.

use crate::app::{App, Ask, Out};
use crate::doc::Doc;
use crate::edit::{EditAsk, Leaving};
use crate::layout::Layout;
use crate::place::{self, ReadError};
use ultar_ui::ui::UiError;

impl App {
    /// Leaves the document shown for `to`: at once, or – with changes that are not saved –
    /// after the question about them. A change or a save that is under way is waited for
    /// first; asked for the same a second time the window does not wait any more.
    pub(crate) fn leave_doc(&mut self, to: Leaving) -> Result<(), UiError> {
        let again = self.edit.leave == to;
        if self.edit.busy() && !again {
            self.edit.leave = to;
            return Ok(());
        }
        if !self.edit.dirty() {
            self.edit.leave = Leaving::Stay;
            return self.go(to);
        }
        self.edit.leave = to;
        let now = self.edit.steps.now;
        if self.edit.ask.is_none() && !again && self.edit.writing.saves.covers(now, ()) {
            return Ok(());
        }
        self.ask = None;
        self.edit.ask = Some(EditAsk::Leave);
        self.rebuild()
    }

    /// Goes where the person wanted; what is not saved is given up (for another document only
    /// once it comes: a cancelled picker leaves the changes here).
    pub(crate) fn go(&mut self, to: Leaving) -> Result<(), UiError> {
        match to {
            Leaving::Stay => Ok(()),
            Leaving::Close => {
                self.out.push(Out::Close);
                Ok(())
            }
            Leaving::Open => self.ask_file(),
            Leaving::Entry(entry) => self.show_entry(&entry),
        }
    }

    /// Opens the file `entry` names (a `files://` URI or `area/name` path); changes that are
    /// not saved are asked about first.
    pub fn open_entry(&mut self, entry: &str) -> Result<(), UiError> {
        self.leave_doc(Leaving::Entry(entry.to_owned()))
    }

    fn show_entry(&mut self, entry: &str) -> Result<(), UiError> {
        self.ask = None;
        let doc = match place::uri_of_entry(entry) {
            Some(uri) => App::open(Some(&uri), &self.areas),
            None => Doc::unreadable(None, ReadError::Missing),
        };
        self.replace_doc(doc)
    }

    /// Says whether the window has a system picker: with one, "open" asks the person in
    /// the Files window and the reader gets the file open, for reading only, without a path.
    pub fn set_picker(&mut self, available: bool) {
        self.system.picker = available;
    }

    /// "Open": another document; changes that are not saved are asked about first.
    pub(crate) fn ask_open(&mut self) -> Result<(), UiError> {
        self.leave_doc(Leaving::Open)
    }

    /// The system picker when the window has one, else the question for an address.
    fn ask_file(&mut self) -> Result<(), UiError> {
        if self.system.picker {
            self.ask = None;
            self.out.push(Out::PickOpen);
        } else {
            self.ask = Some(Ask::Open);
        }
        self.rebuild()
    }

    /// The picker handed over the file the person chose, open for reading.
    pub fn picked_open(&mut self, file: std::fs::File, name: &str) -> Result<(), UiError> {
        self.ask = None;
        self.replace_doc(Doc::open_file(file, name))
    }

    /// The picker handed nothing over though it was asked (no bus, no right).
    pub fn pick_failed(&mut self) -> Result<(), UiError> {
        if self.edit.status == Some("pdf.edit.save_as") {
            self.edit.status = Some("pdf.edit.error.save");
            self.edit.leave = Leaving::Stay;
            return self.rebuild();
        }
        if self.edit.dirty() {
            // the changed document stays on the screen, it is not saved anywhere yet
            return self.rebuild();
        }
        self.open_failed(ReadError::Denied)
    }

    /// Opens the same file again with the password the person typed.
    pub fn retry_password(&mut self, password: &str) -> Result<(), UiError> {
        let doc = self.doc.with_password(password);
        self.ask = None;
        self.replace_doc(doc)?;
        self.tried_password = true;
        self.system.print.password = Some(password.to_owned());
        Ok(())
    }

    /// Swaps in a freshly started document and resets the view.
    pub(crate) fn replace_doc(&mut self, doc: Doc) -> Result<(), UiError> {
        self.tried_password = false;
        self.system.print.password = None;
        self.view.start_page = doc.uri.as_deref().map_or(0, place::page_of);
        if doc.read_error.is_none() {
            if let Some(u) = &doc.uri {
                self.recents.push(place::without_page(u));
                self.recents.save(&self.data);
            }
        }
        self.doc = doc;
        self.edit = crate::edit::Edit::with_night(self.edit.night);
        self.pick.selection = None;
        self.pick.drag = None;
        self.find.hits.clear();
        self.view.scroll = 0.0;
        self.view.scroll_x = 0.0;
        self.view.page = self.view.start_page;
        self.view.layout = Layout::default();
        self.rail.thumbs = Layout::default();
        self.rail.scroll = 0.0;
        self.rebuild()?;
        let title = self.title();
        self.out.push(Out::Title(title));
        Ok(())
    }

    /// Shows why a file did not open (the empty state names the reason).
    pub fn open_failed(&mut self, why: ReadError) -> Result<(), UiError> {
        let uri = self.doc.uri.clone();
        self.doc = Doc::unreadable(uri, why);
        self.rebuild()
    }
}
