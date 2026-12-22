//! The split tile of the quick settings ("Ultar Klar", plan §3.4: "Kachel = Schalter + Pfeil"):
//! the switch part (icon, name, state; gold when on) and, when the function has a list, the
//! arrow part that opens it in the same sheet. Both look like one tile but are two targets
//! with their own accessible names. Built from [`BrickKind::QuickTile`] and
//! [`BrickKind::QuickMore`]; shells and phone use this one builder.

use super::{Brick, BrickKind, Label};
use crate::icon::IconId;
use crate::layout::{Flex, Sizing};
use crate::ui::{NodeId, Ui, UiError};

/// A split tile before it is added.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitTile {
    icon: IconId,
    name: Label,
    state: Label,
    on: bool,
    more: Option<Label>,
    unavailable: bool,
}

/// The nodes of an added split tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitTileNodes {
    /// The row holding both parts.
    pub cell: NodeId,
    /// The switch part (toggles the function).
    pub toggle: NodeId,
    /// The arrow part (opens the list), when there is one.
    pub more: Option<NodeId>,
}

impl SplitTile {
    /// A tile for a function: its icon, name, state line and whether it is on.
    pub fn new(icon: IconId, name: Label, state: Label, on: bool) -> SplitTile {
        SplitTile {
            icon,
            name,
            state,
            on,
            more: None,
            unavailable: false,
        }
    }

    /// The same tile with an arrow part named `name` (it opens the function's list).
    pub fn more(mut self, name: Label) -> SplitTile {
        self.more = Some(name);
        self
    }

    /// The same tile drawn as one that cannot switch now (it stays operable).
    pub fn unavailable(mut self) -> SplitTile {
        self.unavailable = true;
        self
    }

    /// Adds the tile under `parent` (growing along the parent's main axis).
    pub fn add(self, ui: &mut Ui, parent: NodeId) -> Result<SplitTileNodes, UiError> {
        let cell = ui.add_sized(parent, Flex::row(), Sizing::grow(1))?;
        let kind = BrickKind::QuickTile {
            icon: self.icon,
            state: self.state,
            on: self.on,
            joined: self.more.is_some(),
            unavailable: self.unavailable,
        };
        let toggle = ui.add_sized(cell, Brick::new(kind, self.name), Sizing::grow(1))?;
        let more = match self.more {
            Some(name) => {
                let kind = BrickKind::QuickMore {
                    on: self.on,
                    unavailable: self.unavailable,
                };
                Some(ui.add(cell, Brick::new(kind, name))?)
            }
            None => None,
        };
        Ok(SplitTileNodes { cell, toggle, more })
    }
}
