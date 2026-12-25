//! Printing the picture (Ctrl+P, "More", "Print"; OFFEN-PLAN 11.20) as it is turned in the
//! window, an animation with the picture that is shown. The dialog is the one all apps share
//! (`ultar-printing`). Part of [`crate::app::ImagesApp`].

use crate::app::{ImagesApp, Shown};
use crate::paper;
use std::sync::Arc;
use ultar_printing::{Paper, PrintPort};
use ultar_ui::event::Action;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Label, Toast, Tone};

/// Id of the "sent to the printer" toast.
const TOAST: u32 = 2;

impl ImagesApp {
    /// The print service (`None`: no bus; "Print" is not offered).
    pub fn set_printer(&mut self, port: Option<Arc<dyn PrintPort>>) -> Result<(), UiError> {
        self.print.set_port(port);
        self.rebuild()
    }

    /// The print dialog is open; a step of it is under way.
    pub fn printing(&self) -> (bool, bool) {
        (self.print.is_open(), self.print.busy())
    }

    /// Opens the print dialog for the picture as it is shown.
    pub(crate) fn open_print(&mut self) -> Result<(), UiError> {
        let Shown::Picture(picture) = &self.shown else {
            return Ok(());
        };
        let name = self.position().map_or("", |(name, _, _)| name).to_owned();
        let (picture, turn, title) = (picture.clone(), self.view.turn, name.clone());
        let make = move || paper::pdf(&picture, turn, &title);
        self.print
            .open(&mut self.ui, Paper::made(&name, Arc::new(make)))
    }

    /// An action of the print dialog; `false`: not one of them.
    pub(crate) fn print_action(&mut self, action: &Action) -> Result<bool, UiError> {
        self.print.action(&mut self.ui, action)
    }

    /// Takes what the print dialog's threads finished; `true` when the window changed.
    pub(crate) fn poll_print(&mut self) -> Result<bool, UiError> {
        let was = self.print.busy();
        if self.print.poll(&mut self.ui)? {
            let toast = Toast::new(TOAST, Tone::Success, Label::key("print.sent"));
            self.ui.show_toast(toast)?;
        }
        Ok(was && !self.print.busy())
    }

    /// The window was asked to close; `false`: a print job is still being handed over, the
    /// window waits for it (and says so).
    pub fn may_close(&mut self) -> Result<bool, UiError> {
        self.print.close(&mut self.ui)?;
        let waits = self.print.holds();
        if waits {
            let toast = Toast::new(TOAST, Tone::Info, Label::key("print.wait"));
            self.ui.show_toast(toast)?;
        }
        Ok(!waits)
    }
}
