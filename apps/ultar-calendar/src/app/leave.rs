//! Leaving the form or the window: nothing that was typed is lost without a question.

use super::{CalendarApp, Effect};
use crate::sheet::{Leaving, Sheet};
use crate::view::Target;
use ultar_ui::ui::UiError;

impl CalendarApp {
    /// "Cancel", "Close" or Escape: what stands above the month goes. A form with something in it
    /// that is not kept asks first (board *CalendarForm*); that question leads back to it.
    pub(super) fn leave_sheet(&mut self) {
        self.sheet = match self.sheet.take() {
            Some(Sheet::Leave(editing, _)) => Some(Sheet::Form(editing)),
            Some(Sheet::Form(editing)) if editing.changed() && !editing.sent => {
                Some(Sheet::Leave(editing, Leaving::Form))
            }
            _ => None,
        };
    }

    /// The person closes the window: `true` when nothing typed is lost with it; else it asks.
    pub fn may_close(&mut self) -> Result<bool, UiError> {
        match self.sheet.take() {
            Some(Sheet::Form(editing)) if editing.changed() => {
                self.sheet = Some(Sheet::Leave(editing, Leaving::Window));
                self.rebuild()?;
                Ok(false)
            }
            // (the question stands there already: its answer is meant for the window now)
            Some(Sheet::Leave(editing, _)) => {
                self.sheet = Some(Sheet::Leave(editing, Leaving::Window));
                Ok(false)
            }
            sheet => {
                self.sheet = sheet;
                Ok(true)
            }
        }
    }

    /// The answer to that question.
    pub(super) fn leave(&mut self, target: Target) {
        let Some(Sheet::Leave(editing, leaving)) = self.sheet.take() else {
            return;
        };
        let window = leaving == Leaving::Window;
        if target == Target::Discard {
            if window {
                self.work.effects.push(Effect::Close);
            }
            return;
        }
        self.sheet = Some(Sheet::Form(editing));
        if target == Target::KeepAndClose {
            self.keep();
            let sent = matches!(&self.sheet, Some(Sheet::Form(e)) if e.sent);
            self.work.closing = window && sent;
        }
    }
}
