//! The editor window: a tool bar (New, Open, Save, Undo, Redo, Find, the document's name), the
//! text as a picture drawn by [`TextView`], a status line (line and column, encoding, line
//! ends, the last message) and the questions ([`dialog`]): "save changes?" before closing, the
//! name of a new document, find and replace, and what to do when the file was changed from
//! outside since it was opened.

use crate::doc::{Doc, DocError};
use crate::find::Find;
use crate::keys::{self, Effect};
use crate::place;
use std::path::PathBuf;
use ultar_textview::{Marks, Pos, Source, TextView, ViewError};
use ultar_ui::event::{Action, ActionKind, Event, PointerButton};
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, PixelArea, Text};

mod dialog;
mod files;
mod menu;
mod recovery;
mod saving;
mod spell;

pub use menu::{item as menu_item, PasteFrom};

/// What the window has to do for the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// Offer this text on the clipboard.
    Copy(String),
    /// Ask for the clipboard text (it comes back through [`Editor::pasted`]).
    Paste,
    /// Show this title.
    Title(String),
    /// The window may close now.
    Close,
    /// Ask the person for a file to open (the picker; answered by [`Editor::picked_open`]).
    PickOpen,
    /// Ask the person where to save, suggesting this name (answered by
    /// [`Editor::picked_save`]).
    PickSave(String),
}

/// What follows once the document is saved (or its changes are given up).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Then {
    /// Nothing: the document stays open (Ctrl+S, "Save").
    #[default]
    Stay,
    /// The window closes.
    Close,
    /// A new, empty document.
    New,
    /// The person chooses another file in the picker (Ctrl+O).
    Open,
}

/// An open question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// Unsaved changes; after the answer the editor goes on with [`Then`].
    Unsaved(Then),
    /// The name of a new document; after saving the editor goes on with [`Then`].
    Name(Then),
    /// The file was written by another program since it was opened or saved here:
    /// overwrite it, save a copy, or cancel; after saving the editor goes on with [`Then`].
    Outside(Then),
    /// Find and replace (`true`: opened to replace, the replacement field has the focus).
    Find(bool),
    /// A copy with unsaved text was found at the start: restore it, discard it, or later.
    Recover,
    /// A word the dictionaries do not know (F7): a suggestion, skip, ignore, or close.
    Spell,
}

#[derive(Default)]
struct Nodes {
    text: Option<NodeId>,
    status: Option<NodeId>,
    new: Option<NodeId>,
    open: Option<NodeId>,
    save: Option<NodeId>,
    save_as: Option<NodeId>,
    /// Undo and redo.
    steps: [Option<NodeId>; 2],
    find: Option<NodeId>,
    title: Option<NodeId>,
    dialog: Option<NodeId>,
    name_field: Option<NodeId>,
    ask_save: Option<NodeId>,
    ask_discard: Option<NodeId>,
    ask_cancel: Option<NodeId>,
    finder: dialog::FindNodes,
}

/// The editor: its tree, its document and its text view.
pub struct Editor {
    /// The widget tree (the window draws it).
    pub ui: Ui,
    /// The open document.
    pub doc: Doc,
    view: TextView,
    areas: PathBuf,
    nodes: Nodes,
    ask: Option<Ask>,
    message: Option<Label>,
    selecting: bool,
    out: Vec<Out>,
    /// Find and replace.
    find: Find,
    /// The save that is under way, and what waits for the picker's answer.
    flow: saving::Flow,
    /// The spelling check (F7).
    spell: spell::Spelling,
    /// Another device's entry on the clipboard (the menu says "Paste from …").
    paste_from: Option<PasteFrom>,
    /// The copy of unsaved text (crash, end of the session).
    recovery: crate::recover::Recovery,
    /// The copy found at the start, while it is asked about.
    found: Option<crate::recover::Found>,
}

impl Editor {
    /// An editor over `ui` for `doc`; `areas` is where the user's places are bound.
    pub fn new(ui: Ui, doc: Doc, areas: PathBuf) -> Result<Editor, ViewError> {
        let mut view = TextView::new(*ui.env(), true)?;
        view.numbers = true;
        let mut e = Editor {
            ui,
            doc,
            view,
            areas,
            nodes: Nodes::default(),
            ask: None,
            message: None,
            selecting: false,
            out: Vec::new(),
            find: Find::default(),
            flow: saving::Flow::default(),
            spell: spell::Spelling::default(),
            paste_from: None,
            recovery: crate::recover::Recovery::default(),
            found: None,
        };
        e.rebuild().map_err(|err| ViewError(format!("{err:?}")))?;
        let title = e.title();
        e.out.push(Out::Title(title));
        Ok(e)
    }

    /// Opens `uri` (a `files://` URI) or starts a new document; a file that cannot be read
    /// gives a new document and the reason (show it with [`Editor::open_failed`]).
    pub fn open(uri: Option<&str>, areas: &std::path::Path) -> (Doc, Option<DocError>) {
        let Some(uri) = uri else {
            return (Doc::new(), None);
        };
        let opened = place::path_of(uri, areas)
            .ok_or(DocError::Missing)
            .and_then(|p| Doc::open(&p));
        match opened {
            Ok(mut doc) => {
                if let Some(line) = place::line_of(uri) {
                    doc.go_to_line(line);
                }
                (doc, None)
            }
            Err(e) => (Doc::new(), Some(e)),
        }
    }

    /// Scrolls to the caret (a document opened at a line, once the window has its size).
    pub fn show_caret(&mut self) -> Result<(), UiError> {
        let rows = self.rows();
        self.view.reveal(self.doc.caret().line, rows);
        self.status()?;
        self.draw_text()
    }

    /// Says in the status line why the file did not open.
    pub fn open_failed(&mut self, e: DocError) -> Result<(), UiError> {
        let message = if e == DocError::TooBig {
            Label::key_with(
                "editor.too_big",
                &[("mb", &(crate::doc::MAX_BYTES >> 20).to_string())],
            )
        } else {
            self.reason("editor.open_failed", "", e)
        };
        self.say(message)
    }

    fn reason(&self, key: &'static str, name: &str, e: DocError) -> Label {
        let why = self.ui.translator().t(e.key()).into_owned();
        Label::key_with(key, &[("name", name), ("reason", &why)])
    }

    /// Shows `message` in the status line.
    pub fn say(&mut self, message: Label) -> Result<(), UiError> {
        self.message = Some(message);
        self.status()
    }

    /// The window title: the document's name, with a dot while unsaved.
    pub fn title(&self) -> String {
        let tr = self.ui.translator();
        let name = self
            .doc
            .name()
            .unwrap_or_else(|| tr.t("editor.untitled").into_owned());
        let dot = if self.doc.dirty() { "• " } else { "" };
        format!("{dot}{name} – {}", tr.t("app.editor.name"))
    }

    /// What the window has to do (taken once).
    pub fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    /// Builds the whole tree (also after a size change).
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        // the tree is built anew and its node numbers are given out again: a number kept
        // from the last tree would name another widget (the "Save" of the name question was
        // taken for the "Don't save" of the question before it)
        self.nodes = Nodes::default();
        let ui = &mut self.ui;
        ui.clear();
        ui.set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let root = ui.root();
        let bar = ui.add(
            root,
            Flex::row()
                .gap(Space::S8)
                .padding(Padding::all(Space::S8))
                .cross(CrossAlign::Center),
        )?;
        let plain = |key| Button::new(Label::key(key)).variant(ButtonVariant::Plain);
        self.nodes.new = Some(ui.add(bar, plain("editor.new"))?);
        self.nodes.open = Some(ui.add(bar, plain("editor.open"))?);
        self.nodes.save = Some(ui.add(bar, Button::new(Label::key("editor.save")))?);
        self.nodes.save_as = Some(ui.add(bar, plain("editor.save_as"))?);
        self.nodes.steps[0] = Some(ui.add(bar, plain("editor.undo"))?);
        self.nodes.steps[1] = Some(ui.add(bar, plain("editor.redo"))?);
        self.nodes.find = Some(ui.add(bar, plain("editor.find"))?);
        self.nodes.finder.spell.open = Some(ui.add(bar, plain("editor.spell"))?);
        let name = self
            .doc
            .name()
            .map_or_else(|| Label::key("editor.untitled"), |n| Label::data(&n));
        self.nodes.title = Some(ui.add_sized(
            bar,
            Text::new(name).color(ColorRole::TextMuted),
            Sizing::grow(1),
        )?);
        let text = ui.add_sized(
            root,
            PixelArea::new(Label::key("editor.text")),
            Sizing::grow(1),
        )?;
        self.nodes.text = Some(text);
        let row = Flex::row().padding(Padding::all(Space::S4));
        let row = ui.add(root, row.main(MainAlign::Start))?;
        let status = Text::new(Label::data("")).color(ColorRole::TextMuted);
        self.nodes.status = Some(ui.add(row, status)?);
        self.build_dialog()?;
        if self.ask.is_none() {
            let _ = self.ui.focus(text);
        }
        self.buttons()?;
        self.status()?;
        self.set_menu()?;
        self.draw_text()
    }

    fn buttons(&mut self) -> Result<(), UiError> {
        let b = &self.doc.buffer;
        let states = [
            (self.nodes.steps[0], !b.can_undo()),
            (self.nodes.steps[1], !b.can_redo()),
        ];
        for (node, off) in states {
            if let Some(n) = node {
                self.ui.set_disabled(n, off)?;
            }
        }
        Ok(())
    }

    fn status(&mut self) -> Result<(), UiError> {
        let Some(node) = self.nodes.status else {
            return Ok(());
        };
        let (line, col) = self.doc.line_col();
        let tr = self.ui.translator();
        let place = Label::key_with(
            "editor.status",
            &[("line", &line.to_string()), ("col", &col.to_string())],
        );
        let place = place.resolve(tr).into_owned();
        let b = &self.doc.buffer;
        let mut text = format!("{place}  ·  {}  ·  {}", b.enc.label(), b.eol.label());
        if let Some(m) = &self.message {
            text = format!("{text}  ·  {}", m.resolve(tr));
        }
        self.ui.set_label(node, Label::data(&text))
    }

    /// Pixel size of the text picture (after layout).
    fn text_size(&mut self) -> Option<(u32, u32)> {
        self.ui.layout();
        let rect = self.ui.rect(self.nodes.text?)?;
        let s = self.ui.env().scale;
        let (w, h) = ((rect.w * s).round(), (rect.h * s).round());
        (w >= 1.0 && h >= 1.0).then_some((w as u32, h as u32))
    }

    /// Draws the visible text into the picture.
    pub fn draw_text(&mut self) -> Result<(), UiError> {
        let (Some(node), Some((w, h))) = (self.nodes.text, self.text_size()) else {
            return Ok(());
        };
        self.view.set_env(*self.ui.env());
        let marks = Marks {
            caret: Some(self.doc.caret()),
            selection: self.doc.selection(),
        };
        let frame = self
            .view
            .render(w, h, &self.doc, &marks)
            .map_err(|_| UiError::InvalidSize)?;
        let said = self.view.said((w, h), &self.doc, &marks);
        self.ui.set_picture_text(node, Some(said))?;
        self.ui.set_picture(node, frame)
    }

    fn rows(&mut self) -> usize {
        let h = self.text_size().map_or(1, |s| s.1);
        self.view.rows(h)
    }

    fn after(&mut self, effect: Effect) -> Result<(), UiError> {
        match effect {
            Effect::None => return Ok(()),
            Effect::Copy(text) => self.out.push(Out::Copy(text)),
            Effect::Paste => self.out.push(Out::Paste),
            Effect::Save => return self.save(Then::Stay),
            Effect::New => return self.new_doc(),
            Effect::Open => return self.ask_open(),
            Effect::Find(replace) => return self.open_find(replace),
            Effect::Spell => return self.open_spell(),
            Effect::SaveAs => {
                let name = self.doc.name().unwrap_or_default();
                self.flow.pick_then = None;
                self.out.push(Out::PickSave(name));
            }
            Effect::Page(down) => {
                let rows = self.rows() as isize;
                let step = if down { rows - 1 } else { 1 - rows };
                let total = self.doc.lines();
                self.view.scroll(step, total, rows as usize);
                let caret = self.doc.caret();
                let line = (caret.line as isize + step).clamp(0, total as isize - 1) as usize;
                self.doc.buffer.anchor = None;
                self.doc.buffer.cur = self.doc.offset_of(Pos::new(line, caret.byte));
            }
            Effect::Moved => {}
            Effect::Changed => {
                self.message = None;
                let title = self.title();
                self.out.push(Out::Title(title));
            }
        }
        let rows = self.rows();
        self.view.reveal(self.doc.caret().line, rows);
        self.buttons()?;
        self.status()?;
        self.set_menu()?;
        self.draw_text()
    }

    /// A key the widgets did not use (with the text focused, every key comes here).
    pub fn key(&mut self, event: Event) -> Result<(), UiError> {
        if self.ask.is_some() {
            return Ok(());
        }
        let Event::Key { key, modifiers } = event else {
            return Ok(());
        };
        let line = self.doc.caret().line;
        let rtl = self.view.is_rtl(&self.doc, line);
        let effect = keys::apply(&mut self.doc, key, modifiers, rtl);
        self.after(effect)
    }

    /// Clipboard text that arrived.
    pub fn pasted(&mut self, text: &str) -> Result<(), UiError> {
        let effect = keys::paste(&mut self.doc, text);
        self.after(effect)
    }

    /// `true` while the text has the keyboard (keys then bypass the widgets).
    pub fn text_focused(&self) -> bool {
        self.ask.is_none() && self.ui.focused().is_some() && self.ui.focused() == self.nodes.text
    }

    /// A pointer event (the widgets saw it too): caret, selection and scrolling in the text.
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        if self.ask.is_some() {
            return Ok(());
        }
        let Some(node) = self.nodes.text else {
            return Ok(());
        };
        let (pos, down) = match event {
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } => (pos, true),
            Event::PointerMove { pos } if self.selecting => (pos, false),
            Event::PointerUp { .. } => {
                self.selecting = false;
                return Ok(());
            }
            Event::Scroll { pos, lines } => {
                if self.ui.rect(node).is_some_and(|r| r.contains(pos)) {
                    let rows = self.rows();
                    let total = self.doc.lines();
                    self.view.scroll(lines.round() as isize * 3, total, rows);
                    self.draw_text()?;
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        let Some(rect) = self.ui.rect(node) else {
            return Ok(());
        };
        if down && !rect.contains(pos) {
            return Ok(());
        }
        let s = self.ui.env().scale;
        let width = (rect.w * s).round().max(1.0) as u32;
        let at = self
            .view
            .hit(width, (pos.x - rect.x) * s, (pos.y - rect.y) * s, &self.doc);
        let offset = self.doc.offset_of(at);
        let b = &mut self.doc.buffer;
        if down {
            b.anchor = Some(offset);
            self.selecting = true;
            let _ = self.ui.focus(node);
        }
        b.cur = offset;
        self.after(Effect::Moved)
    }

    /// The window was asked to close: `Out::Close` now, or after the "save changes?" answer.
    pub fn close_requested(&mut self) -> Result<(), UiError> {
        if !self.doc.dirty() {
            self.out.push(Out::Close);
            return Ok(());
        }
        if self.ask.is_none() && !self.flow.saves.covers(self.doc.revision(), Then::Close) {
            self.ask = Some(Ask::Unsaved(Then::Close));
            self.rebuild()?;
        }
        Ok(())
    }

    /// The actions of the widget tree.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for a in actions {
            if self.ask.is_some() {
                self.dialog_action(&a)?;
                continue;
            }
            if let ActionKind::MenuChosen(id) = a.kind {
                if Some(a.node) == self.nodes.text {
                    self.menu_chosen(id)?;
                }
                continue;
            }
            if !matches!(a.kind, ActionKind::Activated | ActionKind::Submitted) {
                continue;
            }
            let n = &self.nodes;
            let node = Some(a.node);
            if node == n.save {
                self.save(Then::Stay)?;
            } else if node == n.save_as {
                self.after(Effect::SaveAs)?;
            } else if node == n.new {
                self.after(Effect::New)?;
            } else if node == n.open {
                self.after(Effect::Open)?;
            } else if node == n.find {
                self.after(Effect::Find(false))?;
            } else if node == n.finder.spell.open {
                self.after(Effect::Spell)?;
            } else if node == n.steps[0] {
                let did = self.doc.buffer.undo();
                self.doc.reindex();
                self.after(if did { Effect::Changed } else { Effect::None })?;
            } else if node == n.steps[1] {
                let did = self.doc.buffer.redo();
                self.doc.reindex();
                self.after(if did { Effect::Changed } else { Effect::None })?;
            }
        }
        Ok(())
    }
}
