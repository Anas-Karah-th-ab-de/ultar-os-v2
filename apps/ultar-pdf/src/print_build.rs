//! The print dialog (`print.rs`): "Print" in the tool bar, the printers the person added
//! (one chosen), copies, adding a printer by its address, forgetting one, and what came of
//! the last step.

use crate::app::App;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{CrossAlign, Flex, MainAlign};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, Text, TextField};

/// The print dialog's nodes.
#[derive(Default)]
pub(crate) struct PrintNodes {
    /// "Print" in the tool bar.
    pub tool: Option<NodeId>,
    pub dialog: Option<NodeId>,
    /// One button per printer, with its number.
    pub printers: Vec<(NodeId, u32)>,
    pub fewer: Option<NodeId>,
    pub more: Option<NodeId>,
    /// "Add printer" (shows the address field).
    pub add: Option<NodeId>,
    pub field: Option<NodeId>,
    pub add_ok: Option<NodeId>,
    /// One button per printer found in the home network, with its address.
    pub found: Vec<(NodeId, String)>,
    pub remove: Option<NodeId>,
    pub cancel: Option<NodeId>,
    pub print: Option<NodeId>,
}

/// Longest address typed.
const MAX_ADDRESS: usize = 256;

fn plain(key: &str) -> Button {
    Button::new(Label::key(key)).variant(ButtonVariant::Plain)
}

impl App {
    /// "Print" at the end of the tool bar (only with a print service).
    pub(crate) fn build_print_tool(&mut self, bar: NodeId) -> Result<(), UiError> {
        if self.system.print.port.is_none() {
            return Ok(());
        }
        let tool = self.ui.add(bar, plain("pdf.print"))?;
        self.nodes.print.tool = Some(tool);
        self.ui.set_disabled(tool, !self.can_edit())
    }

    /// The print dialog, while it is open.
    pub(crate) fn build_print_dialog(&mut self) -> Result<(), UiError> {
        if !self.system.print.open {
            return Ok(());
        }
        let root = self.ui.root();
        let dialog = self
            .ui
            .add(root, Dialog::new(Label::key("pdf.print.title")))?;
        self.nodes.print.dialog = Some(dialog);
        self.print_choices(dialog)?;
        let field = self.print_adding(dialog)?;
        if let Some(key) = self.system.print.status {
            let text = Text::new(Label::key(key)).color(ColorRole::TextMuted);
            self.ui.add(dialog, text)?;
        }
        let row = self.ui.add(
            dialog,
            Flex::row().wrap().gap(Space::S8).main(MainAlign::End),
        )?;
        let cancel = self.ui.add(row, plain("pdf.edit.cancel"))?;
        let print = self
            .ui
            .add(row, Button::new(Label::key("pdf.print.print")))?;
        let p = &self.system.print;
        self.ui
            .set_disabled(print, p.busy() || p.printer().is_none())?;
        self.nodes.print.cancel = Some(cancel);
        self.nodes.print.print = Some(print);
        self.ui.set_default_action(dialog, Some(print))?;
        self.ui.open_dialog(dialog)?;
        self.ui.focus(field.unwrap_or(cancel))
    }

    /// The printers to choose from and the copies.
    fn print_choices(&mut self, dialog: NodeId) -> Result<(), UiError> {
        let busy = self.system.print.busy();
        let list = self.ui.add(dialog, Flex::column().gap(Space::S4))?;
        for printer in self.system.print.printers.clone() {
            let chosen = self.system.print.chosen == Some(printer.id);
            let button = Button::new(Label::data(&printer.name))
                .variant(ButtonVariant::Plain)
                .toggled(chosen);
            let id = self.ui.add(list, button)?;
            self.ui.set_disabled(id, busy)?;
            self.nodes.print.printers.push((id, printer.id));
        }
        if self.system.print.printers.is_empty() {
            return Ok(());
        }
        let row = self
            .ui
            .add(dialog, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
        self.ui
            .add(row, Text::new(Label::key("pdf.print.copies")))?;
        let fewer = self.ui.add(row, plain("pdf.print.fewer"))?;
        let copies = self.system.print.copies.to_string();
        self.ui.add(row, Text::new(Label::data(&copies)))?;
        let more = self.ui.add(row, plain("pdf.print.more"))?;
        self.nodes.print.fewer = Some(fewer);
        self.nodes.print.more = Some(more);
        Ok(())
    }

    /// "Add printer" with its address field, and "Remove".
    fn print_adding(&mut self, dialog: NodeId) -> Result<Option<NodeId>, UiError> {
        let busy = self.system.print.busy();
        let row = self.ui.add(
            dialog,
            Flex::row().wrap().gap(Space::S8).cross(CrossAlign::End),
        )?;
        let mut focus = None;
        if self.system.print.adding {
            let field = TextField::new(Label::key("pdf.print.address"))
                .labelled()
                .max_len(MAX_ADDRESS);
            let field = self.ui.add(row, field)?;
            let ok = self.ui.add(row, plain("pdf.print.add_ok"))?;
            self.ui.set_disabled(ok, busy)?;
            self.nodes.print.field = Some(field);
            self.nodes.print.add_ok = Some(ok);
            focus = Some(field);
            self.print_found(dialog)?;
        } else {
            let add = self.ui.add(row, plain("pdf.print.add"))?;
            self.ui.set_disabled(add, busy)?;
            self.nodes.print.add = Some(add);
        }
        if self.system.print.chosen.is_some() {
            let remove = self.ui.add(row, plain("pdf.print.remove"))?;
            self.ui.set_disabled(remove, busy)?;
            self.nodes.print.remove = Some(remove);
        }
        Ok(focus)
    }

    /// The printers the search found: one tap adds one (the system dialog still asks).
    fn print_found(&mut self, dialog: NodeId) -> Result<(), UiError> {
        if self.system.print.found.is_empty() {
            return Ok(());
        }
        let busy = self.system.print.busy();
        let list = self.ui.add(dialog, Flex::column().gap(Space::S4))?;
        let title = Text::new(Label::key("pdf.print.found")).color(ColorRole::TextMuted);
        self.ui.add(list, title)?;
        for found in self.system.print.found.clone() {
            let button = Button::new(Label::data(&found.name)).variant(ButtonVariant::Plain);
            let id = self.ui.add(list, button)?;
            self.ui.set_disabled(id, busy)?;
            self.nodes.print.found.push((id, found.address));
        }
        Ok(())
    }

    /// A click of the print dialog or of "Print"; `false`: not one of them.
    pub(crate) fn print_action(&mut self, a: &Action) -> Result<bool, UiError> {
        let node = Some(a.node);
        let n = &self.nodes.print;
        let clicked = matches!(a.kind, ActionKind::Activated);
        let closed = node == n.dialog && matches!(a.kind, ActionKind::Closed);
        let entered = node == n.field && matches!(a.kind, ActionKind::Submitted);
        if clicked && node == n.tool {
            self.print_open()?;
        } else if closed || (clicked && node == n.cancel) {
            self.system.print.open = false;
            self.rebuild()?;
        } else if (clicked && node == n.add_ok) || entered {
            let typed = n
                .field
                .and_then(|f| self.ui.text(f).ok())
                .unwrap_or("")
                .to_owned();
            self.print_add(&typed)?;
        } else if !clicked {
            return Ok(false);
        } else if let Some(&(_, id)) = n.printers.iter().find(|(b, _)| Some(*b) == node) {
            self.system.print.chosen = Some(id);
            self.rebuild()?;
        } else if let Some((_, address)) = n.found.iter().find(|(b, _)| Some(*b) == node) {
            let address = address.clone();
            self.print_add(&address)?;
        } else if node == n.add {
            self.print_search()?;
        } else if node == n.remove {
            self.print_remove()?;
        } else if node == n.fewer || node == n.more {
            self.print_copies(node == n.more)?;
        } else if node == n.print {
            self.print_now()?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }
}
