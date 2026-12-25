//! A cut picture is about to be left (part of [`crate::app::ImagesApp`]): it exists nowhere
//! but in this window, so the person is asked before it goes – another picture, the slide
//! show, the end of the window.

use crate::app::ImagesApp;
use crate::command::Command;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, Text, Toast, Tone};

/// Id of the toast "the printer still gets the picture" (the print part's).
const TOAST: u32 = 2;

/// What the person wanted when the question came up; it follows the answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Then {
    /// Nothing: the picture stays.
    #[default]
    Stay,
    /// A command that shows something else.
    Run(Command),
    /// The end of the window.
    Close,
}

/// The answers to the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaveCommand {
    /// Stay with the picture.
    Cancel,
    /// Go on without it.
    Drop,
    /// Save it first.
    Save,
}

/// What the window keeps for the question.
#[derive(Default)]
pub(crate) struct Leave {
    ask: Option<Then>,
    dialog: Option<NodeId>,
    buttons: Vec<(NodeId, LeaveCommand)>,
    /// The person answered: the window may go.
    close: bool,
}

impl ImagesApp {
    /// The question is open.
    pub fn asks(&self) -> bool {
        self.tools.leave.ask.is_some()
    }

    /// The node of an answer.
    pub fn answer(&self, command: LeaveCommand) -> Option<NodeId> {
        let found = self.tools.leave.buttons.iter().find(|(_, c)| *c == command);
        found.map(|(n, _)| *n)
    }

    /// The window was asked to close; `false`: it stays – the person is asked about a cut that
    /// is not saved, or a save or a print job is still under way (and the window says so).
    pub fn may_close(&mut self) -> Result<bool, UiError> {
        self.print.close(&mut self.ui)?;
        if self.showing() {
            self.end_show()?;
        }
        if !self.free_to(Then::Close)? {
            return Ok(false);
        }
        if self.saving() {
            // it goes when the new file is whole
            self.tools.leave.close = true;
            return Ok(false);
        }
        let waits = self.print.holds();
        if waits {
            self.tools.leave.close = true;
            let toast = Toast::new(TOAST, Tone::Info, Label::key("print.wait"));
            self.ui.show_toast(toast)?;
        }
        Ok(!waits)
    }

    /// The window has nothing left to do after the person answered the question at its end.
    pub fn done(&self) -> bool {
        self.tools.leave.close && !self.saving() && !self.print.holds()
    }

    /// The picture shown is about to go: `true` when nothing of it gets lost. Else the person
    /// is asked, and `then` follows the answer.
    pub(crate) fn free_to(&mut self, then: Then) -> Result<bool, UiError> {
        if !self.tools.changes.unsaved() {
            return Ok(true);
        }
        if !self.follows_save(then) {
            self.tools.leave.ask = Some(then);
            self.rebuild()?;
        }
        Ok(false)
    }

    /// Does what the person wanted; the picture is saved, or need not be.
    pub(crate) fn go(&mut self, then: Then) -> Result<(), UiError> {
        match then {
            Then::Stay => Ok(()),
            Then::Run(command) => {
                self.tools.changes.keep();
                self.command(command)
            }
            Then::Close => {
                self.tools.changes.keep();
                self.tools.leave.close = true;
                Ok(())
            }
        }
    }

    /// The question comes (back) into a tree that was built anew.
    pub(crate) fn leave_rebuilt(&mut self) -> Result<(), UiError> {
        self.tools.leave.buttons.clear();
        self.tools.leave.dialog = None;
        if !self.asks() {
            return Ok(());
        }
        let title = Label::key_with("images.leave.title", &[("name", self.name())]);
        let root = self.ui.root();
        let dialog = self.ui.add(root, Dialog::new(title))?;
        let message = Text::new(Label::key("images.leave.message"));
        self.ui.add(dialog, message)?;
        let row = Flex::row().wrap().gap(Space::S8).main(MainAlign::End);
        let row = self.ui.add(dialog, row)?;
        let mut answers = vec![
            (LeaveCommand::Cancel, "images.cancel"),
            (LeaveCommand::Drop, "images.leave.drop"),
        ];
        if self.can_pick() {
            answers.push((LeaveCommand::Save, "images.save"));
        }
        for (command, key) in answers {
            let variant = match command {
                LeaveCommand::Save => ButtonVariant::Primary,
                _ => ButtonVariant::Plain,
            };
            let button = Button::new(Label::key(key)).variant(variant);
            let node = self.ui.add(row, button)?;
            self.tools.leave.buttons.push((node, command));
        }
        self.tools.leave.dialog = Some(dialog);
        let save = self.answer(LeaveCommand::Save);
        self.ui.set_default_action(dialog, save)?;
        let cancel = self.answer(LeaveCommand::Cancel);
        self.ui.set_cancel_action(dialog, cancel)?;
        self.ui.open_dialog(dialog)?;
        match save.or(cancel) {
            Some(first) => self.ui.focus(first),
            None => Ok(()),
        }
    }

    /// An action of the question; `false`: not one of its own.
    pub(crate) fn leave_action(&mut self, action: &Action) -> Result<bool, UiError> {
        let leave = &self.tools.leave;
        let command = match action.kind {
            ActionKind::Closed if leave.dialog == Some(action.node) => LeaveCommand::Cancel,
            ActionKind::Activated => {
                let hit = leave.buttons.iter().find(|(n, _)| *n == action.node);
                match hit {
                    Some((_, command)) => *command,
                    None => return Ok(false),
                }
            }
            _ => return Ok(false),
        };
        let then = self.tools.leave.ask.take().unwrap_or_default();
        self.rebuild()?;
        match command {
            LeaveCommand::Cancel => {}
            LeaveCommand::Drop => self.go(then)?,
            LeaveCommand::Save => self.ask_save(then),
        }
        Ok(true)
    }
}
