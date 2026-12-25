//! The camera's round button (boards CameraMic, CompactCameraMic): a ring in the colour of the
//! text, and in it what a press does – take a picture, start a film, end what runs. The three
//! differ in shape and size as well, not only in colour.

use super::style::{self, Visual};
use crate::geom::{Rect, Size};
use crate::paint::Painter;
use crate::tokens::{size, ColorRole, Radius, Space};

/// What a press on the camera's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShutterLook {
    /// Takes a picture: a large disc in the colour of the text.
    #[default]
    Photo,
    /// Starts a film: a red disc.
    Record,
    /// Ends what runs, a film or the countdown: a small red square.
    Stop,
}

/// Edge of the button (board: 64).
const SIDE: f32 = 16.0 * Space::S4.points();

impl ShutterLook {
    /// Edge, corners and colour of the inner mark (board: 40 for the red disc).
    const fn mark(self) -> (f32, Radius, ColorRole) {
        let unit = Space::S4.points();
        match self {
            Self::Photo => (12.0 * unit, Radius::Round, ColorRole::Text),
            Self::Record => (10.0 * unit, Radius::Round, ColorRole::Danger),
            Self::Stop => (6.0 * unit, Radius::Control, ColorRole::Danger),
        }
    }
}

pub(super) fn measure() -> Size {
    Size::new(SIDE, SIDE)
}

/// The square of `side` points in the middle of `rect`.
fn centred(rect: Rect, side: f32) -> Rect {
    let (x, y) = ((rect.w - side) / 2.0, (rect.h - side) / 2.0);
    Rect::new(rect.x + x, rect.y + y, side, side)
}

pub(super) fn paint(p: &mut Painter<'_>, rect: Rect, v: &Visual, look: ShutterLook) {
    let side = rect.w.min(rect.h);
    let ring = centred(rect, side);
    if v.hovered || v.pressed {
        let ground = p.color(style::neutral_background(v));
        p.fill(ring, Some(Radius::Round), ground);
    }
    let edge = p.color(ColorRole::Text);
    p.stroke(ring, Some(Radius::Round), size::FOCUS_RING, edge);
    let (mark, corners, role) = look.mark();
    let colour = p.color(role);
    p.fill(centred(rect, mark * side / SIDE), Some(corners), colour);
}
