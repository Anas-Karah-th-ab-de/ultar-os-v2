//! The frame around what another device of the person sees (remote view,
//! `docs/archiv/integration/remote-view.md`): along the edges of the screen, or just inside the
//! edge of the one window it sees. The compositor draws it as long as the client that shows
//! the picture is there; no app and no shell can cover the screen's frame or take it away.

use crate::geom::Rect;
use crate::output::Output;
use crate::pixels::{self, Image};
use crate::render::to_device;
use crate::state::{Shown, State, Window};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{ColorRole, Space};

/// Device pixels of the frame on `o`.
pub fn width(o: &Output) -> i32 {
    ((f64::from(Space::S4.points()) * o.scale()).round() as i32).max(1)
}

/// The colour of the frame: the one of the mark for a shared screen (UI plan §3.3).
pub fn color(state: &State) -> u32 {
    let env = PaintEnv::new(state.config.lang, state.config.theme);
    crate::decor::to_pixel(env.palette().get(ColorRole::Info))
}

/// Paints the frame along the edges of `o` when the whole output is seen.
pub fn paint_screen(state: &State, o: &Output, frame: &mut Image, clip: &Rect) {
    if state.shown() != Some(Shown::Screen(o.id)) {
        return;
    }
    let (w, h, t) = (o.width as i32, o.height as i32, width(o));
    let color = color(state);
    for edge in [
        Rect::new(0, 0, w, t),
        Rect::new(0, h - t, w, t),
        Rect::new(0, t, t, h - 2 * t),
        Rect::new(w - t, t, t, h - 2 * t),
    ] {
        pixels::fill(frame, edge, clip, color);
    }
}

/// Paints the frame inside the edge of `w` when this window is the one that is seen;
/// `radius`: of its rounded corners in device pixels.
pub fn paint_window(
    state: &State,
    o: &Output,
    (w, radius): (&Window, u32),
    frame: &mut Image,
    clip: &Rect,
) {
    if state.shown() != Some(Shown::Window(w.id)) {
        return;
    }
    let (f, t) = (to_device(o, w.frame), width(o));
    let inner = Rect::new(f.x + t, f.y + t, f.w - 2 * t, f.h - 2 * t);
    let r = if w.floating() { radius as i32 - t } else { 0 };
    crate::secure_ring::paint(frame, clip, inner, t, r, color(state));
}
