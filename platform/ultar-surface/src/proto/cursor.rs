//! The pointer image an app asks for over its own window content.

use crate::wire::{Reader, WireError, Writer};

/// The shape of the pointer over a window's content
/// ([`Request::SetCursorShape`](super::Request::SetCursorShape)). The compositor draws
/// the image itself; over title bars, panels and while it moves or resizes a window the
/// pointer stays the compositor's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorShape {
    /// The arrow.
    #[default]
    Default,
    /// The text bar (editable or selectable text).
    Text,
    /// The pointing hand (a link).
    Hand,
    /// Resize left–right.
    ResizeEw,
    /// Resize up–down.
    ResizeNs,
    /// Resize along the top-left to bottom-right diagonal.
    ResizeNwse,
    /// Resize along the top-right to bottom-left diagonal.
    ResizeNesw,
    /// Move in every direction.
    Move,
    /// The cross (precise selection).
    Crosshair,
    /// The action is not possible here.
    NotAllowed,
}

impl CursorShape {
    /// Every shape, in wire order.
    pub const ALL: [CursorShape; 10] = [
        CursorShape::Default,
        CursorShape::Text,
        CursorShape::Hand,
        CursorShape::ResizeEw,
        CursorShape::ResizeNs,
        CursorShape::ResizeNwse,
        CursorShape::ResizeNesw,
        CursorShape::Move,
        CursorShape::Crosshair,
        CursorShape::NotAllowed,
    ];

    /// The byte on the wire.
    pub fn encode(self, w: &mut Writer) {
        w.u8(match self {
            CursorShape::Default => 0,
            CursorShape::Text => 1,
            CursorShape::Hand => 2,
            CursorShape::ResizeEw => 3,
            CursorShape::ResizeNs => 4,
            CursorShape::ResizeNwse => 5,
            CursorShape::ResizeNesw => 6,
            CursorShape::Move => 7,
            CursorShape::Crosshair => 8,
            CursorShape::NotAllowed => 9,
        });
    }

    /// Reads one byte; unknown shapes are refused.
    pub fn decode(r: &mut Reader<'_>) -> Result<CursorShape, WireError> {
        CursorShape::ALL
            .get(usize::from(r.u8()?))
            .copied()
            .ok_or(WireError::BadValue)
    }
}
