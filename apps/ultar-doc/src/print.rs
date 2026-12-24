//! Printing the document (Ctrl+P, "Print"; OFFEN-PLAN 11.20): the same pages the export to PDF
//! makes, changes that are not saved yet included. The dialog is the one all apps share
//! (`ultar-printing`).

use crate::app::App;
use crate::export;
use std::io;
use std::sync::Arc;
use ultar_printing::{Paper, PrintPort};
use ultar_ui::event::Action;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

impl App {
    /// The print service (`None`: no bus; "Print" is not offered).
    pub fn set_printer(&mut self, port: Option<Arc<dyn PrintPort>>) -> Result<(), UiError> {
        self.io.print.set_port(port);
        self.rebuild()
    }

    /// The print dialog is open; a step of it is under way.
    pub fn printing(&self) -> (bool, bool) {
        (self.io.print.is_open(), self.io.print.busy())
    }

    /// A question or the print dialog is open: keys and clicks belong to it, not to the text.
    pub(crate) fn asking(&self) -> bool {
        self.ask.is_some() || self.io.print.is_open()
    }

    /// Opens the print dialog for the document as it is now.
    pub(crate) fn open_print(&mut self) -> Result<(), UiError> {
        if !self.io.print.offered() {
            return Ok(());
        }
        let untitled = || self.ui.translator().t("doc.untitled").into_owned();
        let name = self.doc.name().unwrap_or_else(untitled);
        let (document, title) = (self.doc.document.clone(), name.clone());
        let make = move || {
            export::pages(&document, &title).map_err(|_| io::Error::from(io::ErrorKind::NotFound))
        };
        // the window's pages are the paper's only in the page view
        let caret = self.lay.as_ref().and_then(|l| l.caret(&self.doc.cursor));
        let page = caret.filter(|_| self.doc.page_view).map(|c| c.page + 1);
        let paper = Paper {
            current: page.and_then(|p| u32::try_from(p).ok()),
            ..Paper::made(&name, Arc::new(make))
        };
        self.io.print.open(&mut self.ui, paper)
    }

    /// An action of the print dialog; `false`: not one of them.
    pub(crate) fn print_action(&mut self, action: &Action) -> Result<bool, UiError> {
        let open = self.io.print.is_open();
        let mine = self.io.print.action(&mut self.ui, action)?;
        self.back_to_text(open);
        Ok(mine)
    }

    /// Takes what the print dialog's threads finished; call it every turn of the loop.
    pub fn poll_print(&mut self) -> Result<(), UiError> {
        let open = self.io.print.is_open();
        if self.io.print.poll(&mut self.ui)? {
            self.say(Label::key("print.sent"))?;
        }
        self.back_to_text(open);
        Ok(())
    }

    /// The window is to close: the print dialog goes first; `true`: a job is still being handed
    /// over, the window waits for it.
    pub(crate) fn leave_print(&mut self) -> Result<bool, UiError> {
        self.io.print.close(&mut self.ui)?;
        let waits = self.io.print.holds();
        if waits {
            self.say(Label::key("print.wait"))?;
        }
        Ok(waits)
    }

    /// The dialog that was `open` is closed: the person goes on writing.
    fn back_to_text(&mut self, open: bool) {
        if let Some(text) = self.nodes.text.filter(|_| open && !self.asking()) {
            let _ = self.ui.focus(text);
        }
    }
}
