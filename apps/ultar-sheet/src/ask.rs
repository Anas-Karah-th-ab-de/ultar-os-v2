//! The questions of the window (unsaved changes, a file changed from outside, a name, the
//! copy after a crash, the assistant's request), the system picker, and the actions of the
//! widgets. Saving itself is in [`crate::saving`].

use crate::app::{Out, SheetApp, State};
use crate::cmd::Cmd;
use crate::file::{self, DocError, Format};
use crate::recover::{Found, Recovery};
use std::path::PathBuf;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, Text, TextField};

/// What happens after a question is answered and the workbook is saved or given up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Then {
    /// Nothing.
    #[default]
    Nothing,
    /// The window closes.
    Close,
    /// A new, empty workbook.
    New,
    /// Another workbook is read.
    Load(PathBuf),
    /// The person is asked for another workbook in the system picker.
    Pick,
}

/// What the system picker was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picking {
    /// A workbook to open.
    Open,
    /// A place to save; afterwards this happens.
    Save(Then),
}

/// A workbook of the system picker that was read on its thread.
pub(crate) struct ReadPick {
    file: ultar_pick::Kept,
    name: String,
    seen: Option<ultar_office::stamp::Stamp>,
    result: Result<file::Opened, DocError>,
}

/// An open question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Unsaved changes.
    Unsaved(Then),
    /// The file was written by another program since it was read or saved here.
    Outside(Then),
    /// The name to save under.
    Name(Then),
    /// The name of a workbook to open.
    Open,
    /// A new name for sheet `i`.
    Rename(usize),
    /// A copy of unsaved changes of an earlier run.
    Recover(Found),
    /// The file holds parts a save here loses.
    Lossy,
    /// The assistant wants to change the workbook: what it wants.
    Agent(String),
}

/// What a question shows besides its buttons.
struct DialogParts {
    title: Label,
    ok_key: &'static str,
    /// A text field: its label key and the text it starts with.
    field: Option<(&'static str, String)>,
    message: Option<Label>,
}

impl SheetApp {
    // ---------------------------------------------------------------- dialogs

    /// Title, OK key, optional text field (key and start text) and message of a question.
    fn dialog_parts(&self, ask: &Ask) -> DialogParts {
        let name = self
            .core
            .book
            .name()
            .unwrap_or_else(|| self.t("sheet.untitled"));
        match ask {
            Ask::Unsaved(_) => DialogParts {
                title: Label::key_with("sheet.ask.title", &[("name", &name)]),
                ok_key: "sheet.ask.save",
                field: None,
                message: Some(Label::key("sheet.ask.message")),
            },
            Ask::Outside(_) => DialogParts {
                title: Label::key_with("sheet.outside.title", &[("name", &name)]),
                ok_key: "sheet.outside.copy",
                field: None,
                message: Some(Label::key("sheet.outside.message")),
            },
            Ask::Name(_) => DialogParts {
                title: Label::key("sheet.name.title"),
                ok_key: "sheet.name.ok",
                field: Some(("sheet.name.field", String::new())),
                message: None,
            },
            Ask::Open => DialogParts {
                title: Label::key("sheet.open.title"),
                ok_key: "sheet.open.ok",
                field: Some(("sheet.name.field", String::new())),
                message: None,
            },
            Ask::Rename(i) => {
                let cur = self.core.book.wb.sheets.get(*i).map(|s| s.name.clone());
                DialogParts {
                    title: Label::key("sheet.rename.title"),
                    ok_key: "sheet.rename.ok",
                    field: Some(("sheet.rename.field", cur.unwrap_or_default())),
                    message: None,
                }
            }
            Ask::Recover(_) => DialogParts {
                title: Label::key("sheet.recover.title"),
                ok_key: "sheet.recover.ok",
                field: None,
                message: Some(Label::key("sheet.recover.message")),
            },
            Ask::Lossy => DialogParts {
                title: Label::key("sheet.lossy.title"),
                ok_key: "sheet.lossy.ok",
                field: None,
                message: Some(self.lossy_message(&name)),
            },
            Ask::Agent(what) => DialogParts {
                title: Label::key("sheet.agent.title"),
                ok_key: "sheet.agent.allow",
                field: None,
                message: Some(Label::key_with("sheet.agent.message", &[("what", what)])),
            },
        }
    }

    pub(crate) fn build_dialog(&mut self) -> Result<(), UiError> {
        let Some(ask) = self.ask.clone() else {
            return Ok(());
        };
        let parts = self.dialog_parts(&ask);
        let root = self.ui.root();
        let dialog = self.ui.add(root, Dialog::new(parts.title))?;
        if let Some(m) = parts.message {
            let long = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
            let text = Text::new(m).color(ColorRole::TextMuted).spec(long);
            self.ui.add(dialog, text)?;
        }
        if let Some((key, text)) = parts.field {
            let f = TextField::new(Label::key(key)).labelled().text(&text);
            self.nodes.dialog_field = Some(self.ui.add_sized(dialog, f, Sizing::grow(1))?);
        }
        let row = self
            .ui
            .add(dialog, Flex::row().gap(Space::S8).main(MainAlign::End))?;
        let cancel_key = match ask {
            Ask::Recover(_) => "sheet.recover.discard",
            Ask::Agent(_) => "sheet.agent.deny",
            _ => "sheet.ask.cancel",
        };
        // (a notice has only "OK")
        if ask != Ask::Lossy {
            let cancel = Button::new(Label::key(cancel_key)).variant(ButtonVariant::Plain);
            self.nodes.dialog_cancel = Some(self.ui.add(row, cancel)?);
        }
        let discard = match ask {
            Ask::Unsaved(_) => Some("sheet.ask.discard"),
            Ask::Outside(_) => Some("sheet.outside.overwrite"),
            _ => None,
        };
        if let Some(key) = discard {
            let d = self.ui.add(
                row,
                Button::new(Label::key(key)).variant(ButtonVariant::Danger),
            )?;
            self.nodes.dialog_discard = Some(d);
        }
        let ok = self.ui.add(row, Button::new(Label::key(parts.ok_key)))?;
        self.nodes.dialog_ok = Some(ok);
        self.ui.set_default_action(dialog, Some(ok))?;
        if !matches!(ask, Ask::Recover(_)) {
            // Escape is the neutral answer – never "discard the recovery copy"
            let neutral = self.nodes.dialog_cancel.or(self.nodes.dialog_ok);
            self.ui.set_cancel_action(dialog, neutral)?;
        }
        self.ui.open_dialog(dialog)?;
        if let Some(f) = self.nodes.dialog_field {
            self.ui.focus(f)?;
        }
        Ok(())
    }

    /// Asks where to save: in the system picker when the window has one (the person
    /// chooses the place, the app gets the new file open), else for a name in Documents.
    pub(crate) fn ask_name(&mut self, then: Then) -> Result<(), UiError> {
        if !self.waiting.picker {
            self.ask = Some(Ask::Name(then));
            return self.rebuild();
        }
        let name = self.suggested_name();
        self.waiting.picking = Some(Picking::Save(then));
        self.ask = None;
        self.out.push(Out::PickSave(name));
        self.rebuild()
    }

    /// Asks for a workbook to open: in the system picker when the window has one (unsaved
    /// changes are asked about first), else for its name in Documents.
    pub(crate) fn ask_open(&mut self) -> Result<(), UiError> {
        if !self.waiting.picker {
            self.ask = Some(Ask::Open);
        } else if self.covered(Then::Pick) {
            return Ok(());
        } else if self.core.book.dirty() && self.state == State::Ready {
            self.ask = Some(Ask::Unsaved(Then::Pick));
        } else {
            self.after(Then::Pick)?;
        }
        self.rebuild()
    }

    pub(crate) fn ask_rename(&mut self) -> Result<(), UiError> {
        self.ask = Some(Ask::Rename(self.core.book.active));
        self.rebuild()
    }

    /// Offers the copy of an earlier run of this workbook, when there is one.
    pub fn offer_recovery(&mut self, path: &std::path::Path) {
        if let Some(found) = self.upkeep.recovery.find(Some(path)) {
            self.ask = Some(Ask::Recover(found));
        }
    }

    /// Offers the copy of a new workbook of an earlier run (start without a file).
    pub fn offer_recovery_new(&mut self) -> Result<(), UiError> {
        if let Some(found) = self.upkeep.recovery.find(None) {
            self.ask = Some(Ask::Recover(found));
            self.rebuild()?;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- saving (see `saving.rs`)

    pub(crate) fn say_failed(&mut self, name: &str, e: DocError) {
        let why = self.t(e.key());
        self.core.message = Some(Label::key_with(
            "sheet.save_failed",
            &[("name", name), ("reason", &why)],
        ));
    }

    /// How the workbook is stored under `name`: by its ending; delimited text keeps the
    /// encoding, separator and line ends it was read with.
    pub(crate) fn format_for(&self, name: &std::path::Path) -> Format {
        match (Format::of_name(name), self.core.book.format) {
            (Format::Csv { .. }, kept @ Format::Csv { .. }) => kept,
            (format, _) => format,
        }
    }

    pub(crate) fn recovery_path(&self) -> PathBuf {
        self.upkeep.recovery.dir().to_owned()
    }

    pub(crate) fn after(&mut self, then: Then) -> Result<(), UiError> {
        match then {
            Then::Nothing => {}
            Then::Close => self.out.push(Out::Close),
            Then::New => {
                self.ask = None;
                self.reset()?;
            }
            Then::Load(path) => self.start_load(path)?,
            Then::Pick => {
                self.ask = None;
                self.waiting.picking = Some(Picking::Open);
                self.out.push(Out::PickOpen);
            }
        }
        Ok(())
    }

    // ---------------------------------------------------------------- the system picker

    /// Says whether the window has a system picker: with one, "open" and "save as" ask the
    /// person in the Files window and the app gets the file open, without a path.
    pub fn set_picker(&mut self, available: bool) {
        self.waiting.picker = available;
    }

    /// The picker handed over the workbook the person chose to edit, open: it is read on a
    /// thread of its own ([`SheetApp::take_picked`] takes the result), and saving goes into
    /// this same file.
    pub fn picked_open(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        if self.waiting.picking.take() != Some(Picking::Open) {
            return Ok(());
        }
        let (file, name) = (file.into(), name.to_owned());
        let shown = name.clone();
        let (done, reading) = std::sync::mpsc::channel();
        let read = move || {
            // taken before reading: a write in between is asked about, never lost
            let seen = ultar_office::stamp::Stamp::of_file(file.file());
            let result = file::read_from(&mut file.file(), &name);
            let _ = done.send(ReadPick {
                file,
                name,
                seen,
                result,
            });
        };
        let thread = std::thread::Builder::new().name("sheet-read".into());
        if thread.spawn(read).is_err() {
            self.waiting.picking = Some(Picking::Open);
            return self.pick_failed();
        }
        self.waiting.reading = Some(reading);
        self.loading(&shown)
    }

    /// Shows the workbook of the picker once it has been read.
    pub fn take_picked(&mut self) -> Result<(), UiError> {
        let reading = self.waiting.reading.as_ref();
        let Some(read) = reading.and_then(|r| r.try_recv().ok()) else {
            return Ok(());
        };
        self.waiting.reading = None;
        match read.result {
            Ok(opened) => {
                let mut book = crate::book::Book::of(opened.book, None, opened.format);
                book.keep(read.file, &read.name);
                book.stamp = read.seen;
                self.waiting.saves.forget();
                self.upkeep.recovery.clear();
                self.core = crate::core::Core::new(book);
                self.upkeep.recovery = Recovery::new(&self.recovery_path(), None);
                self.core.book.lossy = opened.lossy;
                self.state = State::Ready;
                self.ask = None;
                self.warn_lossy();
            }
            Err(DocError::TooBig) => self.state = State::TooBig,
            Err(e) => self.state = State::Damaged(e),
        }
        self.upkeep.title_version = u64::MAX;
        self.rebuild()
    }

    /// The picker handed over the new file the launcher made where the person chose: the
    /// workbook is saved into it and lives there from now on.
    pub fn picked_save(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        let Some(Picking::Save(then)) = self.waiting.picking.take() else {
            return Ok(());
        };
        self.finish_edit();
        self.save_new(ultar_pick::Next {
            kept: file.into(),
            name: name.to_owned(),
            then,
        })
    }

    /// The picker handed nothing over though it was asked (no bus, no right).
    pub fn pick_failed(&mut self) -> Result<(), UiError> {
        if self.waiting.picking.take().is_some() {
            self.core.say("sheet.reason.denied");
        }
        self.refresh()
    }

    /// Reads another workbook in the background.
    pub(crate) fn start_load(&mut self, path: PathBuf) -> Result<(), UiError> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.ask = None;
        self.out.push(Out::Load(path));
        self.loading(&name)
    }

    /// Opens the workbook a `files://` URI names (also from the assistant).
    pub fn open_uri(&mut self, uri: &str) -> Result<(), UiError> {
        let (base, spot) = crate::place::split(uri);
        let Some(path) = crate::place::path_of(base, &self.areas) else {
            self.core.say("sheet.reason.missing");
            return self.refresh();
        };
        self.waiting.spot = Some(spot);
        if self.covered(Then::Load(path.clone())) {
            return Ok(());
        }
        if self.core.book.dirty() && self.state == State::Ready {
            self.ask = Some(Ask::Unsaved(Then::Load(path)));
            return self.rebuild();
        }
        self.start_load(path)
    }

    // ---------------------------------------------------------------- answers

    fn field(&self) -> String {
        self.nodes
            .dialog_field
            .and_then(|f| self.ui.text(f).ok())
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    fn answer_ok(&mut self) -> Result<(), UiError> {
        let Some(ask) = self.ask.take() else {
            return Ok(());
        };
        match ask {
            Ask::Unsaved(then) => {
                self.rebuild()?;
                return self.save(then);
            }
            Ask::Outside(then) => {
                self.rebuild()?;
                return self.save_copy(then);
            }
            Ask::Name(then) => {
                let name = self.field();
                match crate::place::new_path(&name, &self.areas) {
                    Some(p) => return self.save_to(p, then),
                    None => self.say_failed(&name, DocError::BadName),
                }
            }
            Ask::Open => {
                let name = self.field();
                match crate::place::new_path(&name, &self.areas) {
                    Some(p) if self.core.book.dirty() && self.state == State::Ready => {
                        self.ask = Some(Ask::Unsaved(Then::Load(p)));
                    }
                    Some(p) => return self.start_load(p),
                    None => self.say_failed(&name, DocError::BadName),
                }
            }
            Ask::Rename(i) => {
                let name = self.field();
                match self.core.rename_sheet(i, &name) {
                    Ok(()) => {}
                    Err(e) => {
                        let key = match e {
                            ultar_office::sheet_edit::NameError::Taken => "sheet.rename.taken",
                            _ => "sheet.rename.bad",
                        };
                        self.core.say(key);
                    }
                }
            }
            Ask::Recover(found) => match Recovery::load(&found) {
                Ok(wb) => {
                    self.core.book.adopt(wb);
                    self.core.say("sheet.recovered");
                }
                Err(e) => self.say_failed(&self.t("sheet.recover.title"), e),
            },
            Ask::Lossy => {}
            Ask::Agent(_) => {
                let reply = self.core.agent_answer(true);
                self.waiting.agent_reply = Some(reply);
            }
        }
        self.rebuild()
    }

    fn answer_cancel(&mut self) -> Result<(), UiError> {
        match self.ask.take() {
            Some(Ask::Recover(_)) => self.upkeep.recovery.clear(),
            Some(Ask::Agent(_)) => self.waiting.agent_reply = Some(self.core.agent_answer(false)),
            _ => {}
        }
        self.rebuild()
    }

    fn answer_discard(&mut self) -> Result<(), UiError> {
        let then = match self.ask.take() {
            Some(Ask::Unsaved(t)) => t,
            Some(Ask::Outside(t)) => {
                self.rebuild()?;
                return self.save_over(t);
            }
            _ => Then::Nothing,
        };
        if then == Then::Pick {
            // the changes are given up only when another workbook comes: a cancelled picker
            // leaves them here, still unsaved
            self.after(then)?;
            return self.rebuild();
        }
        self.core.book.mark_saved();
        self.upkeep.recovery.clear();
        match then {
            Then::Close => {
                self.out.push(Out::Close);
                self.rebuild()
            }
            other => {
                self.after(other)?;
                self.rebuild()
            }
        }
    }

    /// The actions of the widget tree.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for a in actions {
            // (it lies above a question that came up meanwhile)
            if self.print_action(&a)? {
                continue;
            }
            let node = Some(a.node);
            match a.kind {
                ActionKind::Activated | ActionKind::Submitted => {
                    if self.ask.is_some() {
                        if node == self.nodes.dialog_cancel {
                            self.answer_cancel()?;
                        } else if node == self.nodes.dialog_discard {
                            self.answer_discard()?;
                        } else if node == self.nodes.dialog_ok || node == self.nodes.dialog_field {
                            self.answer_ok()?;
                        }
                    } else if node == self.nodes.formula && a.kind == ActionKind::Submitted {
                        self.finish_edit();
                        self.core.sel.advance(true, false);
                        self.focus_grid();
                        self.refresh()?;
                    } else if node == self.nodes.find && a.kind == ActionKind::Submitted {
                        self.run(Cmd::FindNext)?;
                    } else if let Some(&(_, cmd)) = self.cmds.iter().find(|(n, _)| Some(*n) == node)
                    {
                        self.run(cmd)?;
                    }
                }
                ActionKind::TextChanged => self.text_changed(a.node)?,
                // the recovery offer has no neutral answer: Escape closed only the dialog
                // while the app kept the question, so it comes back and waits for an answer
                // – never "discard" (OFFEN-PLAN 11.1)
                ActionKind::Closed if matches!(self.ask, Some(Ask::Recover(_))) => {
                    self.rebuild()?;
                }
                ActionKind::Closed if self.ask == Some(Ask::Lossy) => self.answer_ok()?,
                ActionKind::Closed if self.tools_open => {
                    self.tools_open = false;
                    self.rebuild()?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn text_changed(&mut self, node: ultar_ui::ui::NodeId) -> Result<(), UiError> {
        let text = self.ui.text(node).unwrap_or_default().to_owned();
        if Some(node) == self.nodes.formula {
            // typing in the formula bar edits the active cell
            let at = self.core.sel.active;
            let caret = text.len();
            self.core.edit = Some(crate::draw::Editing { at, text, caret });
            self.draw_grid()?;
        } else if Some(node) == self.nodes.find {
            self.core.find.needle = text;
        } else if Some(node) == self.nodes.with {
            self.core.find.with = text;
        }
        Ok(())
    }

    pub(crate) fn focus_grid(&mut self) {
        if let Some(g) = self.nodes.grid {
            let _ = self.ui.focus(g);
        }
    }
}
