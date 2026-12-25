//! The questions of the window (unsaved changes, a file changed from outside, a name, the
//! copy after a crash, the assistant's request) and the actions of the widgets. Saving itself is
//! in [`crate::saving`], the system picker in [`crate::pick`].

use crate::app::{Out, SheetApp, State};
use crate::cmd::Cmd;
use crate::file::{DocError, Format};
use crate::recover::{Found, Recovery};
use std::path::PathBuf;
use ultar_office::sheet_refs::{MAX_COLS, MAX_ROWS};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{plain_name, Overflow};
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
    /// The file holds parts a save here loses (`crate::losses`).
    Lossy,
    /// A list longer than a sheet: what stands behind the last row is not shown.
    Beyond,
    /// The assistant wants to change the workbook: what it wants.
    Agent(String),
    /// A word the dictionaries do not know (`crate::spell`).
    Spell,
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
        let name = self.core.book.name();
        let name = name.unwrap_or_else(|| self.t("sheet.untitled"));
        let plain = |title, ok_key, message: Option<Label>| DialogParts {
            title,
            ok_key,
            field: None,
            message,
        };
        let named = |title, ok_key, field: (&'static str, String)| DialogParts {
            title: Label::key(title),
            ok_key,
            field: Some(field),
            message: None,
        };
        let of = |key: &str| Label::key_seen(key, &[("name", &name)]);
        let said = |key: &'static str| Some(Label::key(key));
        match ask {
            Ask::Unsaved(_) => {
                let message = said("sheet.ask.message");
                plain(of("sheet.ask.title"), "sheet.ask.save", message)
            }
            Ask::Outside(_) => {
                let message = said("sheet.outside.message");
                plain(of("sheet.outside.title"), "sheet.outside.copy", message)
            }
            Ask::Name(_) => {
                let field = ("sheet.name.field", String::new());
                named("sheet.name.title", "sheet.name.ok", field)
            }
            Ask::Open => {
                let field = ("sheet.name.field", String::new());
                named("sheet.open.title", "sheet.open.ok", field)
            }
            Ask::Rename(i) => {
                let cur = self.core.book.wb.sheets.get(*i).map(|s| s.name.clone());
                let field = ("sheet.rename.field", cur.unwrap_or_default());
                named("sheet.rename.title", "sheet.rename.ok", field)
            }
            Ask::Recover(_) => {
                let message = said("sheet.recover.message");
                plain(
                    Label::key("sheet.recover.title"),
                    "sheet.recover.ok",
                    message,
                )
            }
            Ask::Agent(what) => {
                let message = Label::key_with("sheet.agent.message", &[("what", what)]);
                let title = Label::key("sheet.agent.title");
                plain(title, "sheet.agent.allow", Some(message))
            }
            Ask::Beyond => self.beyond(),
            // (these two build their own view)
            Ask::Lossy => plain(Label::key("sheet.lossy.title"), "sheet.lossy.ok", None),
            Ask::Spell => plain(Label::key("spell.title"), "spell.skip", None),
        }
    }

    /// What is said of a list that is longer or wider than a sheet.
    fn beyond(&self) -> DialogParts {
        let (rows, cols) = self.core.book.sheet().extent();
        let numbers = [rows, cols, MAX_ROWS, MAX_COLS].map(|n| self.number(n as usize));
        let [rows, cols, max_rows, max_cols] = &numbers;
        let message = Label::key_with(
            "sheet.beyond.message",
            &[
                ("rows", rows),
                ("cols", cols),
                ("max_rows", max_rows),
                ("max_cols", max_cols),
            ],
        );
        DialogParts {
            title: Label::key("sheet.beyond.title"),
            ok_key: "sheet.beyond.ok",
            field: None,
            message: Some(message),
        }
    }

    pub(crate) fn build_dialog(&mut self) -> Result<(), UiError> {
        let Some(ask) = self.ask.clone() else {
            return Ok(());
        };
        match ask {
            Ask::Spell => return self.ask_spell(),
            Ask::Lossy => return self.show_losses(),
            _ => {}
        }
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
        let cancel = match ask {
            Ask::Beyond => None,
            Ask::Recover(_) => Some("sheet.recover.discard"),
            Ask::Agent(_) => Some("sheet.agent.deny"),
            _ => Some("sheet.ask.cancel"),
        };
        if let Some(key) = cancel {
            let cancel = Button::new(Label::key(key)).variant(ButtonVariant::Plain);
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
            let neutral = self.nodes.dialog_cancel.or(Some(ok));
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
    pub fn offer_recovery(&mut self) {
        if let Some(found) = self.upkeep.recovery.find() {
            self.ask = Some(Ask::Recover(found));
        }
    }

    /// Says that a sheet does not show everything of the list, when nothing else is asked first.
    pub(crate) fn warn_beyond(&mut self) {
        let (rows, cols) = self.core.book.sheet().extent();
        if self.ask.is_none() && (rows > MAX_ROWS || cols > MAX_COLS) {
            self.ask = Some(Ask::Beyond);
        }
    }

    /// Offers the copy of a new workbook of an earlier run (start without a file).
    pub fn offer_recovery_new(&mut self) -> Result<(), UiError> {
        self.offer_recovery();
        if self.ask.is_some() {
            self.rebuild()?;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- saving (see `saving.rs`)

    pub(crate) fn say_failed(&mut self, name: &str, e: DocError) {
        let (name, why) = (plain_name(name), self.t(e.key()));
        self.core.message = Some(Label::key_with(
            "sheet.save_failed",
            &[("name", &name), ("reason", &why)],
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
                    self.warn_beyond();
                }
                Err(e) => self.say_failed(&self.t("sheet.recover.title"), e),
            },
            Ask::Lossy | Ask::Beyond | Ask::Spell => {}
            Ask::Agent(_) => {
                let reply = self.core.agent_answer(true);
                self.waiting.agent_reply = Some(reply);
            }
        }
        self.rebuild()
    }

    fn answer_cancel(&mut self) -> Result<(), UiError> {
        match self.ask.take() {
            Some(Ask::Recover(_)) => {
                self.upkeep.recovery.clear();
                self.warn_beyond();
            }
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
            if self.print_action(&a)? || self.spell_action(&a)? {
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
                ActionKind::Closed if matches!(self.ask, Some(Ask::Lossy | Ask::Beyond)) => {
                    self.answer_ok()?;
                }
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
