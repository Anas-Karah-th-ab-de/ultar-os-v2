//! Printing the shown document (Ctrl+P, "Print"; OFFEN-PLAN 11.20): the text as pages with
//! the document's name and the page numbers, changes that are not saved yet included. The
//! dialog is the one all apps share (`ultar-printing`).

use super::Editor;
use std::sync::Arc;
use ultar_printing::{text, Paper, PrintPort};
use ultar_ui::event::Action;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

impl Editor {
    /// The print service (`None`: no bus; "Print" is not offered).
    pub fn set_printer(&mut self, port: Option<Arc<dyn PrintPort>>) -> Result<(), UiError> {
        self.tools.print.set_port(port);
        self.rebuild()
    }

    /// The print dialog is open; a step of it is under way.
    pub fn printing(&self) -> (bool, bool) {
        (self.tools.print.is_open(), self.tools.print.busy())
    }

    /// A question or the print dialog is open: keys and clicks belong to it, not to the text.
    pub(super) fn asking(&self) -> bool {
        self.ask.is_some() || self.tools.print.is_open()
    }

    /// Opens the print dialog for the document as it is now.
    pub(super) fn open_print(&mut self) -> Result<(), UiError> {
        let tr = self.ui.translator();
        let untitled = || tr.t("editor.untitled").into_owned();
        let name = self.doc.name().unwrap_or_else(untitled);
        let (text, title) = (self.doc.buffer.text.clone(), name.clone());
        let lang = self.ui.env().lang;
        let make = Arc::new(move || text::pdf(&text, &title, lang));
        self.tools
            .print
            .open(&mut self.ui, Paper::made(&name, make))
    }

    /// The window is to close: the print dialog goes first; `true`: a job is still being handed
    /// over, the window waits for it.
    pub(super) fn leave_print(&mut self) -> Result<bool, UiError> {
        self.tools.print.close(&mut self.ui)?;
        let waits = self.tools.print.holds();
        if waits {
            self.say(Label::key("print.wait"))?;
        }
        Ok(waits)
    }

    /// An action of the print dialog; `false`: not one of them.
    pub(super) fn print_action(&mut self, action: &Action) -> Result<bool, UiError> {
        let open = self.tools.print.is_open();
        let mine = self.tools.print.action(&mut self.ui, action)?;
        self.back_to_text(open);
        Ok(mine)
    }

    /// Takes what the print dialog's threads finished; call it every turn of the loop.
    pub fn poll_print(&mut self) -> Result<(), UiError> {
        let open = self.tools.print.is_open();
        if self.tools.print.poll(&mut self.ui)? {
            self.say(Label::key("print.sent"))?;
        }
        self.back_to_text(open);
        Ok(())
    }

    /// The dialog that was `open` is closed: the person goes on writing.
    fn back_to_text(&mut self, open: bool) {
        if let Some(text) = self.nodes.text.filter(|_| open && !self.asking()) {
            let _ = self.ui.focus(text);
        }
    }
}
