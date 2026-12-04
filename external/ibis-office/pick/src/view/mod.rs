//! The dialog's widget tree, from `ultar-ui` only: the places at the start side, the folder
//! (heading, breadcrumbs, entries with all their states) and the bar with the name, the
//! format and the two buttons. Each builder records what its nodes mean
//! ([`Built::targets`]).

mod bar;
mod folder;
mod places;

use crate::action::Target;
use crate::state::State;
use std::collections::HashMap;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::{layout, size, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{BarEdge, Card, Label};

/// Width of the list of places (as the sidebar of Files: 4 × 48 + 16).
pub const SIDEBAR: f32 = 4.0 * Space::S48.points() + Space::S16.points();

/// A built tree: what each node means and the nodes the glue needs again.
#[derive(Debug, Default)]
pub struct Built {
    /// Meaning of each operable node.
    pub targets: HashMap<NodeId, Target>,
    /// The table of entries (one node, however many rows).
    pub items: Option<NodeId>,
    /// The names of its rows, in order.
    pub rows: Vec<String>,
    /// The name field of `save`.
    pub name: Option<NodeId>,
    /// The main button.
    pub primary: Option<NodeId>,
    /// The open "Replace?" question.
    pub dialog: Option<NodeId>,
}

impl Built {
    pub(crate) fn mark(&mut self, id: NodeId, target: Target) -> NodeId {
        self.targets.insert(id, target);
        id
    }

    /// The node of `target`.
    pub fn node(&self, target: &Target) -> Option<NodeId> {
        self.targets
            .iter()
            .find(|(_, t)| *t == target)
            .map(|(n, _)| *n)
    }
}

/// `true` for a window too narrow for the places beside the folder.
pub fn is_compact(ui: &Ui) -> bool {
    ui.size().w <= layout::COMPACT_MAX
}

/// The name of the area called `name`: the dialog's word for it, or the folder's own name.
pub fn place_label(name: &str) -> Label {
    match crate::update::place_key(name) {
        Some(key) => Label::key(key),
        None => Label::data(name),
    }
}

/// Builds the whole dialog for `s`.
pub fn build(ui: &mut Ui, s: &State) -> Result<Built, UiError> {
    ui.clear();
    ui.set_root_flex(Flex::row().cross(CrossAlign::Stretch));
    let mut b = Built::default();
    let root = ui.root();
    let compact = is_compact(ui);
    if !compact && !s.places.is_empty() {
        places::sidebar(ui, &mut b, root, s)?;
    }
    let main = ui.add_sized(root, Flex::column(), Sizing::grow(1))?;
    folder::header(ui, &mut b, main, s, compact)?;
    ui.add_sized(
        main,
        Card::bar(BarEdge::Top),
        Sizing::AUTO.with_height(size::BORDER),
    )?;
    folder::body(ui, &mut b, main, s)?;
    bar::build(ui, &mut b, main, s, compact)?;
    bar::replace(ui, &mut b, s)?;
    Ok(b)
}
