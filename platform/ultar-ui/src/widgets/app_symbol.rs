//! The app symbol ("Ultar Klar", plan §3.2, B9): a rounded square in the colour of the app's
//! group with the white outline sign in the middle; in high contrast the square carries a
//! `line` edge (the muted tiles alone stay below 3:1 on black). One painter for the bar, the
//! app grid, the desktop shortcuts and the phone.

use crate::geom::Rect;
use crate::icon::family::AppGroup;
use crate::icon::{IconId, QuarterTurns};
use crate::paint::Painter;
use crate::tokens::{size, ColorRole, Radius};

/// Share of the square the sign takes (derived: the 24-point sign in a 40-point square, the
/// proportion of `size.icon` to `target_touch_min` less the outline's air).
const SIGN_SHARE: f32 = size::ICON / (size::TARGET_TOUCH_MIN - 2.0 * size::FOCUS_RING);

/// Paints the symbol of the app whose sign is `icon` into the square `square`.
pub(crate) fn paint(p: &mut Painter<'_>, square: Rect, icon: IconId) {
    let group = AppGroup::for_icon(icon);
    let tile = p.color(group.role());
    p.fill(square, Some(Radius::Control), tile);
    if p.env().high_contrast {
        let edge = p.color(ColorRole::Line);
        p.stroke(square, Some(Radius::Control), p.hairline(), edge);
    }
    let sign = p.color(ColorRole::OnApp);
    let points = (square.w.min(square.h) * SIGN_SHARE).round();
    p.icon(icon, square, points, QuarterTurns::None, sign);
}
