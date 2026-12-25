//! What the window says about tracking protection, and its switches. The window promises only
//! what the engine does ([`Filter`]): a bundle of the engine can come without a list of ads and
//! trackers, and with a new list the first start has to translate it.

use super::{Chrome, View};
use crate::engine::Filter;
use ultar_ui::icon::IconId;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{IconButton, Label, Row, Switch};

/// Where the button stands in the toolbar: after back, forward, reload and the address.
const PLACE: usize = 4;

/// Whether ads and trackers are blocked on the shown page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protection {
    /// They are.
    On,
    /// The person switched it off, for every page or for this site.
    Off,
    /// Not yet: the engine translates its list.
    Preparing,
    /// They are not: there is no list.
    Missing,
}

impl Protection {
    /// For a page the person wants protected (`wanted`), or not, with what the engine has.
    pub fn of(filter: Filter, wanted: bool) -> Protection {
        match (filter, wanted) {
            (Filter::Missing, _) => Protection::Missing,
            (_, false) => Protection::Off,
            (Filter::Preparing, true) => Protection::Preparing,
            (Filter::Active, true) => Protection::On,
        }
    }

    /// Name of the toolbar's button.
    fn name(self) -> &'static str {
        match self {
            Protection::On => "web.shield.on",
            Protection::Off => "web.shield.off",
            Protection::Preparing => "web.shield.preparing",
            Protection::Missing => "web.shield.missing",
        }
    }

    /// The line on the start page.
    fn note(self) -> &'static str {
        match self {
            Protection::On => "web.start.note",
            Protection::Off => "web.start.off",
            Protection::Preparing => "web.start.preparing",
            Protection::Missing => "web.start.missing",
        }
    }

    /// The toolbar's button: only what is blocked now is marked as done.
    pub(super) fn button(self) -> IconButton {
        let (second, color) = match self {
            Protection::On => (IconId::Check, ColorRole::Success),
            Protection::Preparing => (IconId::Ring, ColorRole::TextMuted),
            Protection::Off | Protection::Missing => (IconId::Close, ColorRole::TextMuted),
        };
        IconButton::new(IconId::Block, Label::key(self.name())).status(second, color)
    }
}

/// What the start page says below its search field.
pub(super) fn start_note(view: &View) -> Label {
    match view.tabs.get(view.active) {
        Some(tab) if tab.private => Label::key("web.start.private"),
        _ => Label::key(view.protection.note()),
    }
}

/// A row with a switch of the protection, named `key`. Without a list there is nothing to
/// switch: it is off and locked, and the row says why.
pub(super) fn add_switch(
    ui: &mut Ui,
    parent: NodeId,
    key: &'static str,
    on: bool,
    filter: Filter,
) -> Result<NodeId, UiError> {
    let mut row = Row::new(Label::key(key));
    match filter {
        Filter::Missing => row = row.sublabel(Label::key("web.protection.missing")),
        Filter::Preparing => row = row.sublabel(Label::key("web.protection.preparing")),
        Filter::Active => {}
    }
    let row = ui.add(parent, row)?;
    let locked = filter == Filter::Missing;
    let switch = ui.add(row, Switch::new(Label::key(key), on && !locked))?;
    ui.set_disabled(switch, locked)?;
    Ok(switch)
}

impl Chrome {
    /// What the window says of the protection changes in place: the engine can be ready with its
    /// list while the person types.
    pub(super) fn show_protection(&mut self, ui: &mut Ui, view: &View) -> Result<(), UiError> {
        if !self.is_compact() {
            self.swap_shield(ui, view)?;
        }
        if let Some(note) = self.built.note {
            ui.set_label(note, start_note(view))?;
        }
        self.built.protection = view.protection;
        Ok(())
    }

    fn swap_shield(&mut self, ui: &mut Ui, view: &View) -> Result<(), UiError> {
        let focused = ui.focused() == Some(self.shield);
        ui.remove(self.shield)?;
        self.shield = ui.add(self.toolbar, view.protection.button())?;
        let last = ui.children(self.toolbar).len().saturating_sub(1);
        ui.move_child(self.toolbar, last, PLACE)?;
        if focused {
            let _ = ui.focus(self.shield);
        }
        Ok(())
    }
}
