//! The documents of the window, each in a tab (board *EditorTabs*, OFFEN-PLAN 11.2). The one
//! that is shown lives in the editor itself; the others rest in the [`Shelf`] with everything
//! that belongs to them: the text and its undo steps, the first line shown, the save under
//! way, the copy of what is unsaved. No tab is ever dropped with unsaved text unless the
//! person said so.

use super::*;
use crate::recover::Recovery;
use crate::session::{Entry, Session, Store};
use std::time::Duration;

/// Most documents opened beside each other (a session may bring back more).
pub const MAX_TABS: usize = 32;

/// A document that is not shown.
#[derive(Default)]
pub(super) struct Tab {
    pub(super) doc: Doc,
    pub(super) first: usize,
    pub(super) flow: saving::Flow,
    pub(super) recovery: Recovery,
    /// Words the spelling check lets stand in it.
    pub(super) skip: Vec<String>,
    /// A tab of the last session nobody looked at yet: its file is read when it is shown.
    pub(super) waiting: Option<Entry>,
}

impl Tab {
    pub(super) fn dirty(&self) -> bool {
        let waiting = self.waiting.as_ref().map(|e| e.copy.is_some());
        waiting.unwrap_or_else(|| self.doc.dirty())
    }

    pub(super) fn name(&self) -> Option<String> {
        let Some(entry) = &self.waiting else {
            return self.doc.name();
        };
        let of_path = entry.path.as_deref().and_then(std::path::Path::file_name);
        of_path
            .map(|n| n.to_string_lossy().into_owned())
            .or_else(|| entry.name.clone())
    }
}

/// The documents that are not shown.
#[derive(Default)]
pub(super) struct Shelf {
    /// In their order.
    pub(super) tabs: Vec<Tab>,
    /// Place of the shown one among all.
    pub(super) shown: usize,
    /// First tab the strip shows when it has no room for all.
    pub(super) from: usize,
    /// The window is closing and saves what is unsaved, one tab after the other.
    save_all: bool,
    /// The tabs the question about closing the window is about.
    asked: Vec<usize>,
    /// The tabs as the next start brings them back.
    pub(super) store: Option<Store>,
}

/// How a session keeps a document (`None`: a new one nothing was typed into).
fn entry_of(doc: &mut Doc, first: usize, recovery: &Recovery) -> Option<Entry> {
    if doc.untouched() {
        return None;
    }
    let path = doc.whereabouts();
    let name = doc.name().filter(|_| path.is_none());
    let copy = recovery.name().filter(|_| doc.dirty());
    Some(Entry {
        path,
        name,
        caret: doc.buffer.cur,
        first,
        copy,
    })
}

impl Editor {
    /// How many documents are open, and which one is shown (from 0).
    pub fn tabs(&self) -> (usize, usize) {
        (self.shelf.tabs.len() + 1, self.shelf.shown)
    }

    /// The first line the text area shows (from 0).
    pub fn first_line(&self) -> usize {
        self.view.first
    }

    /// Place on the shelf of tab `i` (not the shown one).
    fn shelved(&self, i: usize) -> usize {
        i - usize::from(i > self.shelf.shown)
    }

    /// Name and "has unsaved changes" of tab `i`.
    pub(super) fn tab_state(&self, i: usize) -> (Option<String>, bool) {
        if i == self.shelf.shown {
            return (self.doc.name(), self.doc.dirty());
        }
        let tab = self.shelf.tabs.get(self.shelved(i));
        tab.map_or((None, false), |t| (t.name(), t.dirty()))
    }

    /// The names on the tabs, in their order, a dot before the unsaved ones.
    pub fn tab_names(&self) -> Vec<String> {
        let name = |i| {
            let (name, dirty) = self.tab_state(i);
            self.marked(name, dirty)
        };
        (0..self.tabs().0).map(name).collect()
    }

    /// The shown document with all that belongs to it; an empty one stands in its place.
    fn park(&mut self) -> Tab {
        Tab {
            doc: std::mem::take(&mut self.doc),
            first: self.view.first,
            flow: std::mem::take(&mut self.flow),
            recovery: std::mem::take(&mut self.keep.recovery),
            skip: std::mem::take(&mut self.tools.spell.skip),
            waiting: None,
        }
    }

    /// Shows `tab` in place of the empty document [`Editor::park`] left.
    fn unpark(&mut self, tab: Tab) {
        self.doc = tab.doc;
        self.view.first = tab.first;
        self.flow = tab.flow;
        self.keep.recovery = tab.recovery;
        self.tools.spell.skip = tab.skip;
        self.message = None;
        self.selecting = false;
        if let Some(entry) = tab.waiting {
            self.wake(entry);
        }
    }

    /// Reads the file and the copy of a tab the last session left.
    fn wake(&mut self, entry: Entry) {
        let copy = self.keep.recovery.read();
        let mut failed = None;
        if let Some(path) = entry.path.as_deref() {
            match Doc::open(path) {
                Ok(doc) => self.doc = doc,
                Err(e) => failed = Some(self.reason("editor.open_failed", "", e)),
            }
        }
        if let Some(copy) = copy {
            if self.doc.path.is_some() && copy.text == self.doc.buffer.text {
                // saved, but the end came before the copy was cleared
                self.keep.recovery.clear();
            } else {
                let name = copy.name.or(entry.name);
                self.doc.restore(&copy.text, name.as_deref());
                self.keep.recovery.taken(&self.doc);
                self.message = Some(Label::key("editor.recover.done"));
            }
        }
        self.message = failed.or(self.message.take());
        self.doc.go_back_to(entry.caret);
        self.view.first = entry.first.min(self.doc.lines().saturating_sub(1));
    }

    /// Shows tab `i`.
    pub(super) fn show_tab(&mut self, i: usize) -> Result<(), UiError> {
        if i == self.shelf.shown || i >= self.tabs().0 {
            return Ok(());
        }
        let next = self.shelved(i);
        let parked = self.park();
        let next = self.shelf.tabs.remove(next);
        let place = self.shelf.shown - usize::from(i < self.shelf.shown);
        self.shelf.tabs.insert(place, parked);
        self.shelf.shown = i;
        self.unpark(next);
        self.titled()?;
        self.rebuild()
    }

    /// The next tab (`true`) or the one before; behind the last comes the first.
    pub(super) fn step_tab(&mut self, on: bool) -> Result<(), UiError> {
        let (n, shown) = self.tabs();
        self.show_tab((shown + if on { 1 } else { n - 1 }) % n)
    }

    /// Shows `doc`: in the tab that is shown when nothing was typed into its new document,
    /// otherwise in a tab of its own behind the others.
    pub(super) fn add_doc(&mut self, doc: Doc) -> Result<(), UiError> {
        if !self.doc.untouched() || self.saving() {
            let parked = self.park();
            let place = self.shelf.shown;
            self.shelf.tabs.insert(place, parked);
            self.shelf.shown = self.shelf.tabs.len();
            self.keep.recovery = self.fresh_recovery();
        }
        self.doc = doc;
        self.view.first = 0;
        self.message = None;
        self.selecting = false;
        self.titled()?;
        self.rebuild()
    }

    /// A copy place of its own for one more document.
    pub(super) fn fresh_recovery(&self) -> Recovery {
        let dir = self.keep.dir.clone();
        dir.map_or_else(Recovery::default, Recovery::new)
    }

    /// Whether one more document may be opened; says so when not.
    pub(super) fn room(&mut self) -> Result<bool, UiError> {
        if self.tabs().0 < MAX_TABS || self.doc.untouched() {
            return Ok(true);
        }
        let most = MAX_TABS.to_string();
        self.say(Label::key_with("editor.tab.full", &[("n", &most)]))?;
        Ok(false)
    }

    /// "New" (Ctrl+N, Ctrl+T): an empty document in a tab of its own.
    pub(super) fn new_doc(&mut self) -> Result<(), UiError> {
        match self.room()? {
            true => self.add_doc(Doc::new()),
            false => Ok(()),
        }
    }

    /// The tab that shows the file `doc` lives in, if one does.
    pub(super) fn tab_with(&self, doc: &Doc) -> Option<usize> {
        let id = doc.identity()?;
        (0..self.tabs().0).find(|i| {
            if *i == self.shelf.shown {
                return self.doc.identity() == Some(id);
            }
            let tab = &self.shelf.tabs[self.shelved(*i)];
            let waiting = tab.waiting.as_ref().and_then(|e| e.path.as_deref());
            let at = waiting.and_then(ultar_place::locate::identity_at);
            at.or_else(|| tab.doc.identity()) == Some(id)
        })
    }
}

impl Editor {
    /// Closes tab `i` (Ctrl+W, its button): asked about first when it has unsaved changes;
    /// the last tab closes the window.
    pub(super) fn close_tab(&mut self, i: usize) -> Result<(), UiError> {
        if i != self.shelf.shown {
            let n = self.shelved(i);
            let Some(tab) = self.shelf.tabs.get_mut(n) else {
                return Ok(());
            };
            if !tab.dirty() {
                return self.drop_shelved(n);
            }
            let revision = tab.doc.revision();
            if tab.flow.saves.covers(revision, Then::CloseTab) {
                return Ok(());
            }
            self.show_tab(i)?;
        }
        if !self.doc.dirty() {
            return self.drop_shown();
        }
        let covered = self.flow.saves.covers(self.doc.revision(), Then::CloseTab);
        if self.ask.is_none() && !covered {
            self.ask = Some(Ask::Unsaved(Then::CloseTab));
            return self.rebuild();
        }
        Ok(())
    }

    /// Takes the tab at place `n` of the shelf away; its changes are saved or given up.
    pub(super) fn drop_shelved(&mut self, n: usize) -> Result<(), UiError> {
        let mut tab = self.shelf.tabs.remove(n);
        tab.recovery.clear();
        self.shelf.shown -= usize::from(n < self.shelf.shown);
        self.rebuild()
    }

    /// Takes the shown tab away and shows the one behind it (or before it, at the end).
    pub(super) fn drop_shown(&mut self) -> Result<(), UiError> {
        self.keep.recovery.clear();
        let _ = self.park();
        if self.shelf.tabs.is_empty() {
            self.keep.recovery = self.fresh_recovery();
            self.out.push(Out::Close);
            return self.rebuild();
        }
        self.shelf.shown = self.shelf.shown.min(self.shelf.tabs.len() - 1);
        let next = self.shelf.tabs.remove(self.shelf.shown);
        self.unpark(next);
        self.titled()?;
        self.rebuild()
    }

    /// The tabs with unsaved changes no save under way takes care of (asked with `then`), and
    /// whether any other one is still being saved.
    fn unsaved(&mut self, then: Then) -> (Vec<usize>, bool) {
        let (mut open, mut running) = (Vec::new(), false);
        for i in 0..self.tabs().0 {
            let n = self.shelved(i);
            let (dirty, revision, flow) = if i == self.shelf.shown {
                (self.doc.dirty(), self.doc.revision(), &mut self.flow)
            } else {
                let tab = &mut self.shelf.tabs[n];
                (tab.dirty(), tab.doc.revision(), &mut tab.flow)
            };
            if !dirty || flow.given_up == Some(revision) {
                continue;
            }
            if flow.saves.covers(revision, then) {
                running = true;
            } else {
                open.push(i);
            }
        }
        (open, running)
    }

    /// The window was asked to close: `Out::Close` now, or after the "save changes?" answer.
    pub fn close_requested(&mut self) -> Result<(), UiError> {
        if self.leave_print()? || self.ask.is_some() {
            return Ok(());
        }
        let (open, running) = self.unsaved(Then::Close);
        match open.as_slice() {
            [] if running => return Ok(()),
            [] => {
                self.out.push(Out::Close);
                return Ok(());
            }
            [one] => {
                self.show_tab(*one)?;
                self.ask = Some(Ask::Unsaved(Then::Close));
            }
            _ => self.ask = Some(Ask::Many),
        }
        self.shelf.asked = open;
        self.rebuild()
    }

    /// The names of the documents with unsaved changes, for the question about all of them.
    pub(super) fn unsaved_names(&self) -> Vec<String> {
        let untitled = || self.ui.translator().t("editor.untitled").into_owned();
        (0..self.tabs().0)
            .map(|i| self.tab_state(i))
            .filter(|(_, dirty)| *dirty)
            .map(|(name, _)| name.unwrap_or_else(untitled))
            .collect()
    }

    /// "Don't save" as the window closes: the changes asked about are given up; a save still
    /// under way in another tab is waited for.
    pub(super) fn give_up(&mut self) -> Result<(), UiError> {
        for i in std::mem::take(&mut self.shelf.asked) {
            let n = self.shelved(i);
            if i == self.shelf.shown {
                self.flow.given_up = Some(self.doc.revision());
            } else if let Some(tab) = self.shelf.tabs.get_mut(n) {
                tab.flow.given_up = Some(tab.doc.revision());
            }
        }
        self.rebuild()?;
        self.close_requested()
    }

    /// "Save all": one tab after the other; a new document asks for its name in its turn.
    pub(super) fn save_all(&mut self) -> Result<(), UiError> {
        self.shelf.save_all = true;
        self.rebuild()?;
        self.close_on()
    }

    /// The person took an answer back, or a save failed: the window stays, nothing more is
    /// saved on its own.
    pub(super) fn stay(&mut self) {
        self.shelf.save_all = false;
    }

    /// A tab was saved because the window closes: on with the next one.
    pub(super) fn close_on(&mut self) -> Result<(), UiError> {
        if !self.shelf.save_all {
            return self.close_requested();
        }
        let (open, running) = self.unsaved(Then::Close);
        match open.first() {
            Some(next) => {
                self.show_tab(*next)?;
                self.save(Then::Close)
            }
            None if running => Ok(()),
            None => {
                self.out.push(Out::Close);
                Ok(())
            }
        }
    }
}

impl Editor {
    /// The tabs as the next start brings them back.
    fn session(&mut self) -> Session {
        let mut session = Session::default();
        let shown = self.shelf.shown;
        let mut tabs: Vec<Option<Entry>> = Vec::new();
        for tab in &mut self.shelf.tabs {
            let waiting = tab.waiting.clone();
            tabs.push(waiting.or_else(|| entry_of(&mut tab.doc, tab.first, &tab.recovery)));
        }
        let own = entry_of(&mut self.doc, self.view.first, &self.keep.recovery);
        tabs.insert(shown, own);
        for (i, tab) in tabs.into_iter().enumerate() {
            if i <= shown {
                session.shown = session.tabs.len();
            }
            session.tabs.extend(tab);
        }
        session.shown = session.shown.min(session.tabs.len().saturating_sub(1));
        session
    }

    /// Time passes (`now` from any steady clock): copies of unsaved text and the session.
    pub fn tick(&mut self, now: Duration) {
        if self.keep.found.is_none() {
            self.keep.recovery.tick(&self.doc, now);
        }
        for tab in self.shelf.tabs.iter_mut().filter(|t| t.waiting.is_none()) {
            tab.recovery.tick(&tab.doc, now);
        }
        if self.shelf.store.as_ref().is_some_and(|s| s.due(now)) {
            let session = self.session();
            if let Some(store) = &mut self.shelf.store {
                store.tick(&session, now);
            }
        }
    }

    /// The window closes in order: nothing unsaved is left that the person wants back; the
    /// files that were open are remembered for the next start.
    pub fn closed(&mut self) {
        let mut session = self.session();
        session.only_files();
        self.keep.recovery.clear();
        for tab in &mut self.shelf.tabs {
            tab.recovery.clear();
        }
        if let Some(store) = &mut self.shelf.store {
            store.close(&session);
        }
    }
}
