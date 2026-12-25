//! Printing (OFFEN-PLAN 11.20, `docs/archiv/integration/ultar-print.md`): the reader prints the
//! document as it is shown (changes included) with the dialog all apps share
//! (`ultar-printing`). A printer that takes PDF gets the document's bytes, any other the
//! pages as pictures; a document opened with a password only ever leaves as pictures.

use crate::apart::Pdf;
use crate::app::App;
use crate::worker::{self, Bytes, Source};
use std::io;
use std::sync::Arc;
use ultar_printing::paper::Pages;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label};

pub use ultar_printing::{BusPrinter, Feed, Paper, PrintPort};

/// The document as it is shown: the bytes with the changes so far, or where it came from.
struct Shown(Option<Bytes>, Option<Source>);

impl Shown {
    fn bytes(&self) -> io::Result<Bytes> {
        let source = match (&self.0, &self.1) {
            (Some(bytes), _) => return Ok(Arc::clone(bytes)),
            (None, Some(source)) => source.clone(),
            (None, None) => return Err(io::ErrorKind::NotFound.into()),
        };
        worker::load(source).map_err(|_| io::ErrorKind::InvalidData.into())
    }
}

/// A document from elsewhere is drawn in a process apart.
impl Pages for Pdf {
    fn sizes(&self) -> Vec<(f32, f32)> {
        self.sizes.clone()
    }

    fn draw(&mut self, i: usize, dpi: u32, color: bool) -> Option<(u32, u32, Vec<u8>)> {
        self.print(i, dpi, color)
    }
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
        let (shown, password) = (Arc::new(Shown(have, source)), self.system.password.clone());
        let (drawn, with) = (Arc::clone(&shown), password.clone().unwrap_or_default());
        let open = move || {
            let doc = Pdf::open(drawn.bytes()?, &with, &|| false);
            let doc = doc.map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
            Ok(Box::new(doc) as Box<dyn Pages>)
        };
        Paper {
            name: self.title_name().unwrap_or_default(),
            pages: u32::try_from(self.doc.sizes.len()).ok(),
            current: u32::try_from(self.view.page + 1).ok(),
            password,
            pdf: Arc::new(move || Ok(shown.bytes()?.to_vec())),
            open: Some(Arc::new(open)),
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
