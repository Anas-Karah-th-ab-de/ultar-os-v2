//! Printing (OFFEN-PLAN 11.20, `docs/archiv/integration/ultar-print.md`): the reader prints the
//! document as it is shown (changes included) with the dialog all apps share
//! (`ultar-printing`). A printer that takes PDF gets the document's bytes, any other the
//! pages as pictures; a document opened with a password only ever leaves as pictures.

use crate::app::App;
use crate::worker::{self, Source};
use std::io;
use std::sync::Arc;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label};

pub use ultar_printing::{BusPrinter, Feed, Paper, PrintPort};

fn load(source: Source) -> io::Result<Vec<u8>> {
    let bytes = worker::load(source);
    let bytes = bytes.map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    Ok(bytes.to_vec())
}

impl App {
    /// The print service (`None`: no bus; "Print" is not offered).
    pub fn set_printer(&mut self, port: Option<Arc<dyn PrintPort>>) -> Result<(), UiError> {
        self.system.print.set_port(port);
        self.rebuild()
    }

    /// "Print" at the end of the tool bar (only with a print service).
    pub(crate) fn build_print_tool(&mut self, bar: NodeId) -> Result<(), UiError> {
        if !self.system.print.offered() {
            return Ok(());
        }
        let button = Button::new(Label::key("print.open")).variant(ButtonVariant::Plain);
        let tool = self.ui.add(bar, button)?;
        self.nodes.print = Some(tool);
        self.ui.set_disabled(tool, !self.can_edit())
    }

    /// The document as shown, for the dialog.
    fn paper(&self) -> Paper {
        let have = self.edit.bytes.clone();
        let source = match self.edit.origin.as_ref() {
            Some(origin) => origin.source(),
            None => self.doc.source().cloned(),
        };
        Paper {
            name: self.title_name().unwrap_or_default(),
            pages: u32::try_from(self.doc.sizes.len()).ok(),
            current: u32::try_from(self.view.page + 1).ok(),
            password: self.system.password.clone(),
            pdf: Arc::new(move || match (&have, &source) {
                (Some(bytes), _) => Ok(bytes.to_vec()),
                (None, Some(source)) => load(source.clone()),
                (None, None) => Err(io::Error::from(io::ErrorKind::NotFound)),
            }),
        }
    }

    /// "Print" (Ctrl+P): the dialog, with the printers the person added.
    pub(crate) fn print_open(&mut self) -> Result<(), UiError> {
        if !self.can_edit() {
            return Ok(());
        }
        let paper = self.paper();
        self.system.print.open(&mut self.ui, paper)
    }

    /// A click of the print dialog or of "Print"; `false`: not one of them.
    pub(crate) fn print_action(&mut self, a: &Action) -> Result<bool, UiError> {
        if Some(a.node) == self.nodes.print && matches!(a.kind, ActionKind::Activated) {
            self.print_open()?;
            return Ok(true);
        }
        self.system.print.action(&mut self.ui, a)
    }

    /// Takes what the dialog's threads finished; call it every turn of the loop.
    pub(crate) fn print_poll(&mut self) -> Result<(), UiError> {
        if self.system.print.poll(&mut self.ui)? {
            self.edit.status = Some("print.sent");
            self.rebuild()?;
        }
        Ok(())
    }
}
