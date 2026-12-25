//! The widgets of the print dialog: what is printed, then one row each for the printer, the
//! copies, the pages, the sides and the colour; adding and forgetting a printer; what came of
//! the last step. What a printer cannot do stays in the lists, greyed, with the reason.

use crate::dialog::{Can, Printing, Which};
use ultar_office::pwg::Sides;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Dialog, Label, Scroll, Select, Text, TextDirection, TextField,
};

/// The controls of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spot {
    Printer,
    Fewer,
    More,
    Pages,
    Range,
    Sides,
    Color,
    /// "Add printer" (shows the address field).
    Add,
    Address,
    AddOk,
    /// A printer found in the home network, by its place in the list.
    Found(usize),
    Forget,
    Cancel,
    Print,
}

/// The dialog's nodes.
#[derive(Default)]
pub(crate) struct Nodes {
    pub dialog: Option<NodeId>,
    pub body: Option<NodeId>,
    pub spots: Vec<(NodeId, Spot)>,
    /// What was used last: it gets the focus back in a new tree.
    pub last: Option<Spot>,
    /// What gets the focus next (a field that just appeared or holds something wrong).
    pub next: Option<Spot>,
    /// The app's node that had the focus before the dialog opened.
    pub before: Option<NodeId>,
}

/// Longest address typed.
const MAX_ADDRESS: usize = 256;
/// Longest list of pages typed.
const MAX_RANGE: usize = 200;
/// Width of the names before the controls.
const NAMES: f32 = 2.0 * Space::S48.points();
/// Smallest height the rows keep in a low window (they scroll).
const LOW: f32 = 2.0 * Space::S48.points();
/// Distance of a dialog from the window's edges (`ultar-ui`).
const MARGIN: f32 = Space::S24.points();

const WHICH: [Which; 3] = [Which::All, Which::This, Which::Typed];
const SIDES: [Sides; 3] = [Sides::One, Sides::LongEdge, Sides::ShortEdge];

fn key(key: &str) -> Label {
    Label::key(key)
}

fn plain(name: &str) -> Button {
    Button::new(key(name)).variant(ButtonVariant::Plain)
}

fn muted(label: Label) -> Text {
    Text::new(label).color(ColorRole::TextMuted)
}

/// A text field with room for its focus ring (the rows clip what goes beyond them).
fn field_in(ui: &mut Ui, parent: NodeId, field: TextField) -> Result<NodeId, UiError> {
    let sides = Padding {
        start: Some(Space::S4),
        end: Some(Space::S4),
        ..Padding::NONE
    };
    let room = ui.add(parent, Flex::column().padding(sides))?;
    ui.add(room, field)
}

impl Nodes {
    fn put(&mut self, node: NodeId, spot: Spot) {
        self.spots.push((node, spot));
    }

    fn spot(&self, node: NodeId) -> Option<Spot> {
        self.spots.iter().find(|(n, _)| *n == node).map(|s| s.1)
    }

    fn node(&self, spot: Spot) -> Option<NodeId> {
        self.spots.iter().find(|(_, s)| *s == spot).map(|s| s.0)
    }
}

impl Printing {
    /// Builds the dialog as it is now in place of the one before.
    pub(crate) fn build(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        let focused = ui.focused().and_then(|n| self.nodes.spot(n));
        let focus = self.nodes.next.take().or(focused).or(self.nodes.last);
        self.drop_dialog(ui);
        if self.paper.is_none() {
            let before = std::mem::take(&mut self.nodes).before;
            // (that node may be gone or have become unavailable meanwhile)
            before.map(|n| ui.focus(n));
            return Ok(());
        }
        self.lay(ui, None)?;
        ui.layout();
        // in a low window the rows scroll between the title and the buttons
        let bottom = self.nodes.node(Spot::Print).and_then(|n| ui.rect(n));
        let body = self.nodes.body.and_then(|n| ui.rect(n));
        if let (Some(last), Some(body)) = (bottom, body) {
            let over = last.y + last.h + MARGIN - (ui.size().h - MARGIN);
            if over > 0.0 {
                self.drop_dialog(ui);
                self.lay(ui, Some((body.h - over).max(LOW)))?;
            }
        }
        let wanted = focus.and_then(|s| self.nodes.node(s));
        if wanted.is_some_and(|n| ui.focus(n).is_ok()) {
            return Ok(());
        }
        match self.nodes.node(Spot::Cancel) {
            Some(cancel) => ui.focus(cancel),
            None => Ok(()),
        }
    }

    fn drop_dialog(&mut self, ui: &mut Ui) {
        if let Some(dialog) = self.nodes.dialog.take() {
            // it is in this tree: `Printing::rebuilt` forgot the nodes of an older one
            let _ = ui.remove(dialog);
        }
        self.nodes.spots.clear();
        self.nodes.body = None;
    }

    /// Lays the dialog out; `high`: the height of the rows in a low window.
    fn lay(&mut self, ui: &mut Ui, high: Option<f32>) -> Result<(), UiError> {
        let root = ui.root();
        let dialog = ui.add(root, Dialog::new(key("print.title")))?;
        self.nodes.dialog = Some(dialog);
        let sizing = high.map_or(Sizing::AUTO, |h| Sizing::AUTO.with_height(h));
        // the bar of rows that scroll lies beside them
        let beside = Padding {
            end: high.map(|_| Space::S12),
            ..Padding::NONE
        };
        let rows = Flex::column().gap(Space::S12).padding(beside);
        let rows = Scroll::new().flex(rows);
        let body = ui.add_sized(dialog, rows, sizing)?;
        self.nodes.body = Some(body);
        self.what(ui, body)?;
        self.rows(ui, body)?;
        self.adding(ui, body)?;
        if let Some(status) = self.status {
            ui.add(body, muted(key(status)))?;
        }
        let row = ui.add(dialog, Flex::row().gap(Space::S8).main(MainAlign::End))?;
        let cancel = ui.add(row, plain("print.cancel"))?;
        let print = Button::new(key("print.print")).variant(ButtonVariant::Primary);
        let print = ui.add(row, print)?;
        self.nodes.put(cancel, Spot::Cancel);
        self.nodes.put(print, Spot::Print);
        let ready = !self.busy() && self.printer().is_some() && self.pages.is_some();
        ui.set_disabled(print, !ready)?;
        ui.set_default_action(dialog, Some(print))?;
        ui.set_cancel_action(dialog, Some(cancel))?;
        ui.open_dialog(dialog)
    }

    /// The document's name and how many pages it has.
    fn what(&mut self, ui: &mut Ui, body: NodeId) -> Result<(), UiError> {
        let name = self.paper.as_ref().map_or("", |p| p.name.as_str());
        let what = match self.pages {
            Some(n) => {
                let n = i64::try_from(n).unwrap_or(i64::MAX);
                Label::key_with("print.what", &[("name", name)]).count("count", n)
            }
            None if self.making.is_some() => key("print.making"),
            None => Label::data(name),
        };
        ui.add(body, muted(what))?;
        Ok(())
    }

    /// A row: a name and its control.
    fn row(&mut self, ui: &mut Ui, body: NodeId, name: &str) -> Result<NodeId, UiError> {
        let flex = Flex::row().wrap().gap(Space::S8).cross(CrossAlign::Center);
        let row = ui.add(body, flex)?;
        ui.add_sized(row, Text::new(key(name)), Sizing::width(NAMES))?;
        Ok(row)
    }

    fn select(
        &mut self,
        ui: &mut Ui,
        body: NodeId,
        (name, spot): (&str, Spot),
        select: Select,
    ) -> Result<(), UiError> {
        let row = self.row(ui, body, name)?;
        let node = ui.add(row, select)?;
        ui.set_disabled(node, self.job.is_some())?;
        self.nodes.put(node, spot);
        Ok(())
    }

    /// The printer and how it prints.
    fn rows(&mut self, ui: &mut Ui, body: NodeId) -> Result<(), UiError> {
        let Some(printer) = self.printer().cloned() else {
            return Ok(());
        };
        let can = Can::of(&printer);
        let names = self.printers.all.iter().map(|p| Label::data(&p.name));
        let at = |id| self.printers.all.iter().position(|p| p.id == id);
        let select = Select::new(key("print.printer"), names.collect())
            .selected(at(printer.id).unwrap_or(0));
        self.select(ui, body, ("print.printer", Spot::Printer), select)?;
        if !printer.secure {
            ui.add(body, muted(key("print.open_way")))?;
        }
        let row = self.row(ui, body, "print.copies")?;
        let fewer = ui.add(row, plain("print.fewer"))?;
        let copies = self.choice.copies.to_string();
        ui.add(row, Text::new(Label::data(&copies)))?;
        let more = ui.add(row, plain("print.more"))?;
        // the buttons show only a sign: their names say what they do
        ui.set_accessible_name(fewer, Some(key("print.fewer_name")))?;
        ui.set_accessible_name(more, Some(key("print.more_name")))?;
        ui.set_disabled(fewer, self.choice.copies <= 1)?;
        self.nodes.put(fewer, Spot::Fewer);
        self.nodes.put(more, Spot::More);
        // one page has no part and no back
        if self.pages.is_none_or(|n| n > 1) {
            self.pages_row(ui, body, &can)?;
            self.sides_row(ui, body, &can)?;
        }
        self.color_row(ui, body, &can)
    }

    fn pages_row(&mut self, ui: &mut Ui, body: NodeId, can: &Can) -> Result<(), UiError> {
        let names = ["print.pages_all", "print.pages_this", "print.pages_some"];
        let mut select = Select::new(key("print.pages"), names.map(key).to_vec());
        let current = self.paper.as_ref().and_then(|p| p.current);
        if !can.parts {
            select = select
                .unavailable(1, key("print.whole_only"))
                .unavailable(2, key("print.whole_only"));
        } else if current.is_none() {
            select.options.remove(1);
        }
        let shown = WHICH
            .iter()
            .filter(|w| **w != Which::This || self.has_this());
        let at = shown.clone().position(|w| *w == self.choice.which);
        let select = select.selected(at.filter(|_| can.parts).unwrap_or(0));
        self.select(ui, body, ("print.pages", Spot::Pages), select)?;
        if self.choice.which != Which::Typed || !can.parts {
            return Ok(());
        }
        let field = TextField::new(key("print.range"))
            .labelled()
            .direction(TextDirection::Ltr)
            .max_len(MAX_RANGE)
            .text(&self.choice.typed);
        let field = field_in(ui, body, field)?;
        if self.wrong {
            let last = self.pages.unwrap_or(1).to_string();
            let wrong = Label::key_with("print.range_bad", &[("pages", &last)]);
            ui.set_error(field, Some(wrong))?;
        }
        self.nodes.put(field, Spot::Range);
        Ok(())
    }

    /// "This page" is one of the choices.
    fn has_this(&self) -> bool {
        let printer = self.printer().map(Can::of);
        let current = self.paper.as_ref().and_then(|p| p.current);
        current.is_some() || printer.is_some_and(|c| !c.parts)
    }

    fn sides_row(&mut self, ui: &mut Ui, body: NodeId, can: &Can) -> Result<(), UiError> {
        let names = ["print.sides_one", "print.sides_long", "print.sides_short"];
        let mut select = Select::new(key("print.sides"), names.map(key).to_vec());
        for (i, is) in [(1, can.long_edge), (2, can.short_edge)] {
            if !is {
                select = select.unavailable(i, key("print.one_sided_only"));
            }
        }
        let sides = can.sides(self.choice.sides);
        let at = SIDES.iter().position(|s| *s == sides).unwrap_or(0);
        let select = select.selected(at);
        self.select(ui, body, ("print.sides", Spot::Sides), select)
    }

    fn color_row(&mut self, ui: &mut Ui, body: NodeId, can: &Can) -> Result<(), UiError> {
        let names = ["print.color_full", "print.color_gray"];
        let mut select = Select::new(key("print.color"), names.map(key).to_vec());
        if !can.color {
            select = select.unavailable(0, key("print.gray_only"));
        }
        let gray = self.choice.gray || !can.color;
        let select = select.selected(usize::from(gray));
        self.select(ui, body, ("print.color", Spot::Color), select)
    }

    /// "Add printer" with its address field and what was found, and "Remove".
    fn adding(&mut self, ui: &mut Ui, body: NodeId) -> Result<(), UiError> {
        let busy = self.job.is_some();
        let flex = Flex::row().wrap().gap(Space::S8).cross(CrossAlign::End);
        let row = ui.add(body, flex)?;
        if self.printers.adding {
            let field = TextField::new(key("print.address"))
                .labelled()
                .direction(TextDirection::Ltr)
                .max_len(MAX_ADDRESS)
                .text(&self.printers.address);
            let field = field_in(ui, row, field)?;
            let ok = ui.add(row, plain("print.add_ok"))?;
            ui.set_disabled(ok, busy)?;
            self.nodes.put(field, Spot::Address);
            self.nodes.put(ok, Spot::AddOk);
            self.found(ui, body)?;
        } else {
            let add = ui.add(row, plain("print.add"))?;
            ui.set_disabled(add, busy)?;
            self.nodes.put(add, Spot::Add);
        }
        if self.printers.chosen.is_some() {
            let forget = ui.add(row, plain("print.remove"))?;
            ui.set_disabled(forget, busy)?;
            self.nodes.put(forget, Spot::Forget);
        }
        Ok(())
    }

    /// The printers the search found: one tap adds one (the system dialog still asks).
    fn found(&mut self, ui: &mut Ui, body: NodeId) -> Result<(), UiError> {
        if self.printers.found.is_empty() {
            return Ok(());
        }
        let list = ui.add(body, Flex::column().gap(Space::S4))?;
        ui.add(list, muted(key("print.found")))?;
        for (i, found) in self.printers.found.iter().enumerate() {
            let button = Button::new(Label::data(&found.name)).variant(ButtonVariant::Plain);
            let id = ui.add(list, button)?;
            ui.set_disabled(id, self.job.is_some())?;
            self.nodes.put(id, Spot::Found(i));
        }
        Ok(())
    }

    /// An action of the window; `false`: not one of the dialog.
    pub(crate) fn act(&mut self, ui: &mut Ui, a: &Action) -> Result<bool, UiError> {
        if Some(a.node) == self.nodes.dialog && matches!(a.kind, ActionKind::Closed) {
            self.close(ui)?;
            return Ok(true);
        }
        let Some(spot) = self.nodes.spot(a.node) else {
            return Ok(false);
        };
        self.nodes.last = Some(spot);
        match (spot, &a.kind) {
            (Spot::Range, ActionKind::TextChanged) => {
                self.choice.typed = ui.text(a.node).unwrap_or("").to_owned();
                self.wrong = false;
                ui.set_error(a.node, None)?;
                return Ok(true);
            }
            (Spot::Address, ActionKind::TextChanged) => {
                self.printers.address = ui.text(a.node).unwrap_or("").to_owned();
                return Ok(true);
            }
            (Spot::Range, ActionKind::Submitted) => self.print(),
            (Spot::Address, ActionKind::Submitted) | (Spot::AddOk, ActionKind::Activated) => {
                let address = self.printers.address.clone();
                self.add(&address);
            }
            (_, ActionKind::Selected(i)) => self.chose(spot, *i),
            (Spot::Cancel, ActionKind::Activated) => {
                self.close(ui)?;
                return Ok(true);
            }
            (_, ActionKind::Activated) => self.pressed(spot),
            _ => return Ok(true),
        }
        self.build(ui)?;
        Ok(true)
    }

    /// An option of a list was chosen.
    fn chose(&mut self, spot: Spot, i: usize) {
        self.wrong = false;
        match spot {
            Spot::Printer => {
                self.printers.chosen = self.printers.all.get(i).map(|p| p.id);
            }
            Spot::Pages => {
                let this = self.has_this();
                let mut shown = WHICH.iter().filter(|w| **w != Which::This || this);
                self.choice.which = shown.nth(i).copied().unwrap_or_default();
                if self.choice.which == Which::Typed {
                    self.nodes.next = Some(Spot::Range);
                }
            }
            Spot::Sides => self.choice.sides = SIDES.get(i).copied().unwrap_or_default(),
            Spot::Color => self.choice.gray = i == 1,
            _ => {}
        }
    }

    fn pressed(&mut self, spot: Spot) {
        match spot {
            Spot::Fewer | Spot::More => self.copies(spot == Spot::More),
            Spot::Add => self.search(),
            Spot::Found(i) => {
                if let Some(address) = self.printers.found.get(i).map(|f| f.address.clone()) {
                    self.add(&address);
                }
            }
            Spot::Forget => self.forget(),
            Spot::Print => self.print(),
            _ => {}
        }
    }
}
