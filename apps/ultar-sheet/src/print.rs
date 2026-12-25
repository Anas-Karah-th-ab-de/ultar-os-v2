//! Printing the shown sheet (Ctrl+P, "Print"; OFFEN-PLAN 11.20): its used part as pages
//! ([`crate::paper`]), changes that are not saved yet included. The dialog is the one all apps
//! share (`ultar-printing`).

use crate::app::{SheetApp, State};
use crate::paper::{self, Printed};
use std::sync::Arc;
use ultar_printing::{Paper, PrintPort};
use ultar_ui::event::Action;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

impl SheetApp {
    /// The print service (`None`: no bus; "Print" is not offered).
    pub fn set_printer(&mut self, port: Option<Arc<dyn PrintPort>>) -> Result<(), UiError> {
        self.print.set_port(port);
        self.rebuild()
    }

    /// The print dialog is open; a step of it is under way.
    pub fn printing(&self) -> (bool, bool) {
        (self.print.is_open(), self.print.busy())
    }

    /// The print service has the job.
    pub fn printed(&self) -> bool {
        self.core.message == Some(Label::key("print.sent"))
    }

    /// A question or the print dialog is open: keys and clicks belong to it, not to the grid.
    pub(crate) fn asking(&self) -> bool {
        self.ask.is_some() || self.print.is_open()
    }

    /// Opens the print dialog for the shown sheet as it is now.
    pub(crate) fn open_print(&mut self) -> Result<(), UiError> {
        if !self.print.offered() || self.state != State::Ready {
            return Ok(());
        }
        // what is being typed belongs to the sheet
        self.finish_edit();
        let book = &self.core.book;
        let title = book.name().unwrap_or_else(|| self.t("sheet.untitled"));
        let printed = Printed {
            wb: book.wb.clone(),
            active: book.active,
            names: book.names.clone(),
            title: title.clone(),
            lang: self.ui.env().lang,
        };
        let paper = Paper::made(&title, Arc::new(move || paper::pdf(&printed)));
        self.rebuild()?;
        self.print.open(&mut self.ui, paper)
    }

    /// An action of the print dialog; `false`: not one of them.
    pub(crate) fn print_action(&mut self, action: &Action) -> Result<bool, UiError> {
        let open = self.print.is_open();
        let mine = self.print.action(&mut self.ui, action)?;
        self.back_to_grid(open);
        Ok(mine)
    }

    /// Takes what the print dialog's threads finished; call it every turn of the loop.
    pub fn poll_print(&mut self) -> Result<(), UiError> {
        let open = self.print.is_open();
        if self.print.poll(&mut self.ui)? {
            self.core.say("print.sent");
            self.refresh()?;
        }
        self.back_to_grid(open);
        Ok(())
    }

    /// The window is to close: the print dialog goes first; `true`: a job is still being handed
    /// over, the window waits for it.
    pub(crate) fn leave_print(&mut self) -> Result<bool, UiError> {
        self.print.close(&mut self.ui)?;
        let waits = self.print.holds();
        if waits {
            self.core.say("print.wait");
            self.refresh()?;
        }
        Ok(waits)
    }

    /// The dialog that was `open` is closed: the grid has the keyboard again.
    fn back_to_grid(&mut self, open: bool) {
        if open && !self.asking() {
            self.focus_grid();
        }
    }
}
