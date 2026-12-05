//! The signs of the system in a title bar (UI plan §3.3, rule R8): the security header of a
//! system dialog ("Ultar asks" with the shield, in the protected colour) and the origin
//! badge of a window (Android, Windows, Linux from the launcher; Helper from the shell).
//!
//! Only the compositor draws title bars, and what goes into them comes from the kernel's
//! peer credentials and the system's files – never from anything an app sends: a title,
//! an app id or a role an app may choose never makes a mark appear.

use crate::decor::{BUTTON, BUTTON_GAP};
use ultar_ui::icon::{IconId, QuarterTurns};
use ultar_ui::paint::{Painter, TextSpec};
use ultar_ui::text::{Overflow, TextAlign};
use ultar_ui::tokens::{size, ColorRole, Radius, Space, TypeSize};

/// The label beside a window's title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Badge {
    /// An Android app (cell of the Linux area).
    Android,
    /// A Windows program (Wine in the Linux area).
    Windows,
    /// A Linux program of the Linux area.
    Linux,
    /// The helper operates this window now.
    Helper,
}

impl Badge {
    /// The origin as the launcher writes it (`android`, `windows`, `linux`); anything else
    /// is no origin. `Helper` is never an origin: only the shell marks it.
    pub fn from_origin(word: &str) -> Option<Badge> {
        match word {
            "android" => Some(Badge::Android),
            "windows" => Some(Badge::Windows),
            "linux" => Some(Badge::Linux),
            _ => None,
        }
    }

    /// Its icon: the cell for apps of other systems ("runs sealed off"), the helper's spark.
    pub fn icon(self) -> IconId {
        match self {
            Badge::Helper => IconId::Spark,
            _ => IconId::Cells,
        }
    }
}

/// Width of the frame around a system dialog (logical points).
pub const FRAME: f32 = size::FOCUS_RING;

/// Physical x of a box of `w` that starts `from_start` points from the start edge.
fn at_start(from_start: f32, w: f32, width: f32, rtl: bool) -> f32 {
    if rtl {
        width - from_start - w
    } else {
        from_start
    }
}

/// Draws the security header at the start of a system dialog's title bar: the shield and
/// `asks` ("Ultar asks") in the protected colour. Returns the points it takes from the
/// start edge.
pub fn draw_secure_header(painter: &mut Painter<'_>, asks: &str, width: f32, rtl: bool) -> f32 {
    let bar = crate::decor::TITLEBAR as f32 - size::BORDER;
    let edge = (BUTTON + 2 * BUTTON_GAP) as f32;
    let color = painter.color(ColorRole::Protected);
    let shield = ultar_ui::Rect::new(at_start(0.0, edge, width, rtl), 0.0, edge, bar);
    painter.icon(
        IconId::Shield,
        shield,
        size::ICON_SMALL,
        QuarterTurns::None,
        color,
    );
    let spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Ellipsis);
    let room = (width / 3.0).max(0.0);
    let layout = painter.layout(asks, spec, Some(room));
    let w = layout.width.min(room);
    let text = ultar_ui::Rect::new(at_start(edge, w, width, rtl), 0.0, w, bar);
    painter.text(&layout, text, TextAlign::Center, color);
    edge + w + Space::S8.points()
}

/// Draws the origin badge at the start of a title bar: a pill with the badge's icon and
/// `label`. Returns the points it takes from the start edge.
pub fn draw_badge(
    painter: &mut Painter<'_>,
    badge: Badge,
    label: &str,
    width: f32,
    rtl: bool,
) -> f32 {
    let (s4, s8) = (Space::S4.points(), Space::S8.points());
    let height = Space::S24.points();
    let spec = TextSpec::new(TypeSize::S13).overflow(Overflow::Ellipsis);
    let room = (width / 4.0).max(0.0);
    let layout = painter.layout(label, spec, Some(room));
    let text_w = layout.width.min(room);
    let pill_w = s8 + size::ICON_SMALL + s4 + text_w + s8;
    let y = (crate::decor::TITLEBAR as f32 - height) / 2.0;
    let pill = ultar_ui::Rect::new(at_start(s8, pill_w, width, rtl), y, pill_w, height);
    painter.fill(pill, Some(Radius::Round), painter.color(ColorRole::Hover));
    let ink = painter.color(ColorRole::TextMuted);
    let icon_at = ultar_ui::Rect::new(
        at_start(s8 + s8, size::ICON_SMALL, width, rtl),
        y,
        size::ICON_SMALL,
        height,
    );
    painter.icon(
        badge.icon(),
        icon_at,
        size::ICON_SMALL,
        QuarterTurns::None,
        ink,
    );
    let text_from = s8 + s8 + size::ICON_SMALL + s4;
    let text = ultar_ui::Rect::new(at_start(text_from, text_w, width, rtl), y, text_w, height);
    painter.text(&layout, text, TextAlign::Center, ink);
    s8 + pill_w + s8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_launchers_words_are_origins() {
        assert_eq!(Badge::from_origin("android"), Some(Badge::Android));
        assert_eq!(Badge::from_origin("windows"), Some(Badge::Windows));
        assert_eq!(Badge::from_origin("linux"), Some(Badge::Linux));
        assert_eq!(Badge::from_origin("helper"), None);
        assert_eq!(Badge::from_origin("ultar"), None);
        assert_eq!(Badge::Helper.icon(), IconId::Spark);
        assert_eq!(Badge::Android.icon(), IconId::Cells);
    }

    #[test]
    fn marks_start_at_the_reading_start() {
        assert_eq!(at_start(8.0, 20.0, 400.0, false), 8.0);
        assert_eq!(at_start(8.0, 20.0, 400.0, true), 372.0);
    }
}
