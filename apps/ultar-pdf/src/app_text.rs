//! The text bar (OFFEN-PLAN 5.2b, 5.7): copy the selected text or that of the page – as it stands
//! or as a table – and read the text of pages that are pictures. What the text recognition service
//! reads there is laid over the page as hidden text (`ultar_office::pdfedit::lay_text`): from then
//! on the document can be searched, selected and copied like any other, and "Save" keeps the text
//! in the file.

use crate::apart::{self, Pdf};
use crate::app::{App, Out};
use crate::doc::DocState;
use crate::edit::{error_key, ChangeWork, Changed};
use crate::edit_build::plain;
use crate::wire::{Bytes, Work};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use ultar_office::hidden::HiddenLine;
use ultar_office::pdfedit::EditError;
use ultar_textscan::{words, Reader, Shot, TextError};
use ultar_ui::layout::{CrossAlign, Flex, Padding};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Text};

/// How fine a page is drawn for the recognition.
const DPI: u32 = 200;

/// How far the reading of the pages is, shared with its thread.
#[derive(Default)]
struct Progress {
    /// Pages read, and how many there are to read.
    done: AtomicUsize,
    all: AtomicUsize,
    /// The person has enough: what was read so far is kept.
    stop: AtomicBool,
}

/// The state of the text bar.
#[derive(Default)]
pub(crate) struct TextPart {
    /// It is shown.
    pub open: bool,
    /// The pages being read.
    run: Option<Arc<Progress>>,
    /// The message shown last (it is only changed when it says something else).
    said: Option<Label>,
}

/// The text bar's nodes.
#[derive(Default)]
pub(crate) struct TextNodes {
    pub toggle: Option<NodeId>,
    message: Option<NodeId>,
    copy: Option<NodeId>,
    table: Option<NodeId>,
    scan: Option<NodeId>,
    stop: Option<NodeId>,
    save: Option<NodeId>,
    close: Option<NodeId>,
}

/// The lines of text on a page that is a picture, as hidden text for it.
fn read_page(doc: &mut Pdf, page: usize, reader: &Reader) -> Result<Vec<HiddenLine>, TextError> {
    let (w, h, rgb) = doc.print(page, DPI, true).ok_or(TextError::Failed)?;
    let shot = Shot::new(w, h, rgb);
    if shot.blank() {
        return Ok(Vec::new());
    }
    let size = doc.sizes.get(page).copied().unwrap_or_default();
    let lines = shot.read(reader)?;
    let hidden = lines.iter().map(|l| words::hidden(l, (w, h), size));
    Ok(hidden.collect())
}

/// Reads every page of the document `bytes` that has no text and lays what was read over it.
fn read_pages(
    bytes: &Bytes,
    reader: &Reader,
    progress: &Progress,
) -> Result<Changed, &'static str> {
    let (never, unreadable) = (|| false, error_key(EditError::Unreadable));
    let doc = Pdf::open(Arc::clone(bytes), "", &never);
    let mut doc = doc.map_err(|_| unreadable)?;
    let mut pages: Vec<usize> = (0..doc.sizes.len()).collect();
    pages.retain(|p| doc.words(*p, &never).is_empty());
    if pages.is_empty() {
        return Err("pdf.text.all_have");
    }
    progress.all.store(pages.len(), Ordering::Relaxed);
    let mut found = Vec::new();
    for page in pages {
        if progress.stop.load(Ordering::Relaxed) {
            break;
        }
        match read_page(&mut doc, page, reader) {
            Ok(lines) if lines.is_empty() => {}
            Ok(lines) => found.push((page, lines)),
            // what was read before is kept
            Err(_) if !found.is_empty() => break,
            Err(e) => return Err(e.key()),
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    if found.is_empty() {
        return Err("pdf.text.none");
    }
    let new = apart::change(bytes, Work::Lay(found));
    new.map(|n| Changed::words(n.bytes)).map_err(error_key)
}

impl App {
    /// Who reads the text of pages that are pictures (`None`: nobody does on this device).
    pub fn set_reader(&mut self, reader: Option<Arc<Reader>>) -> Result<(), UiError> {
        self.system.reader = reader;
        self.rebuild()
    }

    /// "Text" in the tool bar.
    pub(crate) fn build_text_tool(&mut self, bar: NodeId) -> Result<(), UiError> {
        let toggle = plain("pdf.text").toggled(self.pick.text.open);
        let toggle = self.ui.add(bar, toggle)?;
        self.nodes.text.toggle = Some(toggle);
        self.ui
            .set_disabled(toggle, self.doc.state != DocState::Open)
    }

    /// The text bar, while it is switched on and a document is open.
    pub(crate) fn build_text_bar(&mut self, root: NodeId) -> Result<(), UiError> {
        if !self.pick.text.open || self.doc.state != DocState::Open {
            return Ok(());
        }
        let row = Flex::row()
            .wrap()
            .gap(Space::S4)
            .padding(Padding::all(Space::S8))
            .cross(CrossAlign::Center);
        let bar = self.ui.add(root, row)?;
        let said = self.text_message();
        let message = Text::new(said.clone()).color(ColorRole::TextMuted);
        self.nodes.text.message = Some(self.ui.add(bar, message)?);
        self.pick.text.said = Some(said);
        let reading = self.pick.text.run.is_some();
        if reading {
            self.nodes.text.stop = Some(self.ui.add(bar, plain("pdf.text.stop"))?);
        } else if self.system.reader.is_some() {
            let scan = self.ui.add(bar, plain("pdf.text.scan"))?;
            self.ui.set_disabled(scan, self.edit.busy())?;
            self.nodes.text.scan = Some(scan);
        }
        self.nodes.text.copy = Some(self.ui.add(bar, plain("pdf.text.copy"))?);
        self.nodes.text.table = Some(self.ui.add(bar, plain("pdf.text.copy_table"))?);
        if reading || self.edit.dirty() {
            let save = self.ui.add(bar, Button::new(Label::key("pdf.edit.save")))?;
            self.ui.set_disabled(save, reading || self.edit.busy())?;
            self.nodes.text.save = Some(save);
        }
        let close = Button::new(Label::key("pdf.text.close")).variant(ButtonVariant::Quiet);
        self.nodes.text.close = Some(self.ui.add(bar, close)?);
        self.text_buttons()
    }

    /// What the bar says: how far the reading is, how the last change went, what is selected.
    fn text_message(&self) -> Label {
        if let Some(run) = &self.pick.text.run {
            let all = run.all.load(Ordering::Relaxed).max(1);
            let page = (run.done.load(Ordering::Relaxed) + 1).min(all);
            let (page, pages) = (page.to_string(), all.to_string());
            let how = [("page", page.as_str()), ("pages", pages.as_str())];
            return Label::key_with("pdf.text.reading", &how);
        }
        if let Some(sel) = self.pick.selection {
            let words = sel.last.saturating_sub(sel.first) + 1;
            return Label::key_count("pdf.text.selected", "count", words as i64);
        }
        if let Some(status) = self.edit.status {
            return self.status_label(status);
        }
        let picture = self.doc.text(self.view.page).is_some_and(|t| t.is_empty());
        Label::key(match (picture, self.system.reader.is_some()) {
            (true, true) => "pdf.text.picture",
            (true, false) => "pdf.text.empty",
            (false, _) => "pdf.text.hint",
        })
    }

    /// The copy buttons are for a page that has text, and wait while it is being read.
    fn text_buttons(&mut self) -> Result<(), UiError> {
        let text = self.doc.text(self.view.page);
        let none = self.pick.selection.is_none() && text.is_none_or(|t| t.is_empty());
        let none = none || self.pick.text.run.is_some();
        let copy = [self.nodes.text.copy, self.nodes.text.table];
        for id in copy.into_iter().flatten() {
            self.ui.set_disabled(id, none)?;
        }
        Ok(())
    }

    /// Brings the bar up to date with the page, the selection and the reading, without building
    /// the window again.
    pub(crate) fn sync_text(&mut self) -> Result<(), UiError> {
        let Some(node) = self.nodes.text.message else {
            return Ok(());
        };
        let said = self.text_message();
        if self.pick.text.said.as_ref() != Some(&said) {
            self.ui.set_label(node, said.clone())?;
            self.pick.text.said = Some(said);
        }
        self.text_buttons()
    }

    /// The reading ended (its change was taken): the buttons come back.
    pub(crate) fn text_read(&mut self) {
        self.pick.text.run = None;
    }

    /// A click of the text bar or its button; `false`: none of them.
    pub(crate) fn text_click(&mut self, node: NodeId) -> Result<bool, UiError> {
        let node = Some(node);
        let n = &self.nodes.text;
        if node == n.toggle || node == n.close {
            self.pick.text.open = !self.pick.text.open;
            self.rebuild()?;
        } else if node == n.scan {
            self.read_text()?;
        } else if node == n.stop {
            if let Some(run) = &self.pick.text.run {
                run.stop.store(true, Ordering::Relaxed);
            }
        } else if node == n.copy {
            self.copy_page_text(None)?;
        } else if node == n.table {
            self.copy_table();
        } else if node == n.save {
            self.save()?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// Offers the selected words, or those of the page, as a table: its rows as lines, its cells
    /// parted by tabs.
    fn copy_table(&mut self) {
        let sel = self.pick.selection;
        let page = sel.map_or(self.view.page, |s| s.page);
        let Some(text) = self.doc.text(page).filter(|t| !t.is_empty()) else {
            return;
        };
        let (first, last) = sel.map_or((0, text.words.len() - 1), |s| (s.first, s.last));
        self.out.push(Out::Copy(text.table(first, last)));
    }

    /// "Read the text": every page without any is read, beside the window.
    fn read_text(&mut self) -> Result<(), UiError> {
        let Some(reader) = self.system.reader.clone().filter(|_| self.can_edit()) else {
            return Ok(());
        };
        let progress = Arc::new(Progress::default());
        let shared = Arc::clone(&progress);
        let work: ChangeWork = Box::new(move |b| read_pages(&b, &*reader, &shared));
        self.pick.selection = None;
        self.run_change(work, None, ("pdf.edit.working", "pdf.text.found"));
        self.pick.text.run = self.edit.busy().then_some(progress);
        self.rebuild()
    }
}
