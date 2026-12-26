//! The origin tag of a window without the compositor's title bar (UI plan §3.3, S22): an app
//! that draws its own header (right `ui.client-header`, GTK) or a fullscreen window still
//! shows where it comes from (Android, Windows, Linux, Helper). The compositor draws a small
//! pill hanging over the window's top edge at the reading start, after the window's pixels:
//! the client cannot paint over it, and nothing of the client can cover it. A fullscreen
//! window shows it for [`FLASH_MS`] whenever it gets the focus, so it stays out of a film
//! or a game but is never hidden.

use crate::decor_marks::Badge;
use crate::geom::Rect;
use crate::output::Output;
use crate::pixels::{self, Image};
use crate::state::{State, Window};
use ultar_surface::proto::WindowState;
use ultar_ui::tokens::Space;

/// Height of the tag (logical points).
pub const HEIGHT: f32 = Space::S24.points();
/// How far it hangs above the window's top edge (logical points; the window's painted area
/// grows by it).
pub const ABOVE: i32 = Space::S12.points() as i32;
/// Longest name in the tag (logical points).
pub const MAX_TEXT: f32 = 4.0 * Space::S32.points();
/// How long a fullscreen window shows its tag after it got the focus (ms).
pub const FLASH_MS: u64 = 3000;

/// What a cached tag was rendered for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagKey {
    /// The badge.
    pub badge: Badge,
    /// Scale of the output in thousandths.
    pub scale_milli: u32,
}

/// Whether `w` with origin `badge` shows the tag at `now` (ms).
pub fn shown(w: &Window, badge: Option<Badge>, now: u64) -> bool {
    if badge.is_none() || w.secure || !w.visible() || w.place.bare {
        return false;
    }
    match w.state {
        WindowState::Fullscreen => now < w.title.tag_until,
        _ => w.title.client_drawn,
    }
}

/// Where the tag of size `size` (device pixels) goes for the window frame `f` (device) on
/// the output `screen` (device): at the reading start, hanging `above` pixels over the top
/// edge – inside the screen, where the top edge is the screen's.
pub fn place(
    f: Rect,
    size: (i32, i32),
    screen: Rect,
    (above, inset): (i32, i32),
    rtl: bool,
) -> Rect {
    let (w, h) = size;
    let x = if rtl {
        f.max_x() - inset - w
    } else {
        f.x + inset
    };
    let y = (f.y - above).max(screen.y + inset.min(above));
    Rect::new(x, y, w, h)
}

/// Whether the tag of `badge` hangs at the right. The headers GTK draws follow the reading direction,
/// and so does the tag; Wine draws the buttons of its windows at the right in every language, and the
/// tag would lie over them.
fn at_right(badge: Badge, rtl: bool) -> bool {
    // physical
    rtl && badge != Badge::Windows
}

/// Renders the tags of the windows on `o` that show one and have none for this scale.
pub fn refresh(state: &mut State, o: &Output) {
    let now = state.now;
    let mut work = Vec::new();
    for (i, w) in state.windows.iter().enumerate() {
        let badge = crate::render::badge_of(state, w);
        let Some(badge) = badge.filter(|_| shown(w, badge, now)) else {
            continue;
        };
        let key = TagKey {
            badge,
            scale_milli: o.scale_milli,
        };
        if w.title.tag.as_ref().is_none_or(|(k, _)| *k != key) {
            work.push((i, key));
        }
    }
    for (i, key) in work {
        let image = state
            .decor
            .as_mut()
            .and_then(|d| d.render_tag(key.badge, key.scale_milli));
        if let (Some(image), Some(w)) = (image, state.windows.get_mut(i)) {
            w.title.tag = Some((key, image));
        }
    }
}

/// Paints the tag of `w` (after the window's own pixels).
pub fn paint(state: &State, o: &Output, w: &Window, frame: &mut Image, clip: &Rect) {
    if !shown(w, crate::render::badge_of(state, w), state.now) {
        return;
    }
    let Some((key, image)) = w.title.tag.as_ref() else {
        return;
    };
    if key.scale_milli != o.scale_milli {
        return;
    }
    let f = crate::render::to_device(o, w.frame);
    let px = |v: f32| (f64::from(v) * o.scale()).round() as i32;
    let size = (image.width() as i32, image.height() as i32);
    let gaps = (px(ABOVE as f32), px(Space::S8.points()));
    let screen = Rect::new(0, 0, frame.width() as i32, frame.height() as i32);
    let at = place(f, size, screen, gaps, at_right(key.badge, state.rtl())); // physical
    pixels::blend(frame, at.x, at.y, image, image.bounds(), clip);
}

/// The logical area the tag of `w` may take (for damage when it comes or goes).
pub fn area(w: &Window) -> Rect {
    let h = HEIGHT.ceil() as i32 + ABOVE + Space::S8.points() as i32;
    Rect::new(w.frame.x, w.frame.y - ABOVE, w.frame.w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tag_hangs_over_the_top_edge_at_the_reading_start() {
        let screen = Rect::new(0, 0, 800, 600);
        let f = Rect::new(100, 100, 400, 300);
        let ltr = place(f, (60, 24), screen, (12, 8), false);
        assert_eq!((ltr.x, ltr.y), (108, 88), "over the edge, at the start");
        let rtl = place(f, (60, 24), screen, (12, 8), true);
        assert_eq!(rtl.max_x(), 492);
        // a window at the top of the screen: the tag stays on the screen
        let top = place(Rect::new(0, 0, 800, 600), (60, 24), screen, (12, 8), false);
        assert!(top.y >= 0);
    }

    #[test]
    fn the_tag_leaves_the_buttons_of_a_windows_program_free() {
        assert!(at_right(Badge::Linux, true) && at_right(Badge::Android, true));
        assert!(!at_right(Badge::Windows, true), "Wine's buttons are there");
        assert!(!at_right(Badge::Linux, false));
    }
}
