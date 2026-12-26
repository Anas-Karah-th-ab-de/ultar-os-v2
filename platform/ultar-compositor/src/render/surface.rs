//! One placed surface on an output: shadow, title bar, picture, corners and marks.
//!
//! A picture that was drawn for the scale of the output goes on it pixel by pixel, never stretched or squeezed. A layer
//! larger than the room it gets is cut off at its edge (N-170: a sheet higher than the screen was squeezed into it,
//! lines were missing and clicks went beside what they showed). And where the place of a picture comes out larger than
//! the picture – edges that touch are rounded together, or the app has not drawn its new size yet –, its last column
//! and row go on. Only a picture of another scale is resampled: a window between two displays, a mirrored one.

use super::{paint_secure_frame, to_device};
use crate::geom::Rect;
use crate::output::Output;
use crate::pixels::{self, CornerMask, Image, Shadow};
use crate::state::{Placed, State};
use ultar_ui::tokens::Radius;

/// Paints one placed surface (with shadow and title bar for windows).
pub(super) fn paint(
    state: &State,
    o: &Output,
    placed: &Placed,
    frame: &mut Image,
    clip: &Rect,
    (mask, shadow): (&CornerMask, Option<&Shadow>),
) {
    let Some(surface) = state.surface(placed.key) else {
        return;
    };
    let Some(image) = surface.image.as_ref() else {
        return;
    };
    let seen = to_device(o, placed.content);
    let visible = seen.intersect(clip);
    if visible.is_none() && placed.window.is_none() {
        return;
    }
    let window = placed.window.and_then(|i| state.windows.get(i));
    let corners = window.filter(|w| w.floating()).map(|_| mask);
    if let Some(w) = window {
        let f = to_device(o, w.frame);
        if let Some(shadow) = shadow {
            shadow.paint(frame, clip, (&f, mask.radius() as i32));
        }
        if let Some((_, title)) = w.title.cache.as_ref().filter(|_| w.decorated()) {
            let piece = Piece {
                dest: Rect::new(f.x, f.y, f.w, seen.y - f.y),
                src: title,
                opaque: true,
            };
            paint_part(frame, clip, &piece, corners.map(|m| (m, false)));
        }
    }
    if let Some(visible) = visible {
        let piece = Piece {
            dest: to_device(o, state.whole(placed)),
            src: image,
            opaque: surface.opaque,
        };
        if surface.scale_milli == o.scale_milli {
            paint_picture(frame, &visible, &piece, corners);
        } else {
            pixels::scale(frame, piece.dest, &visible, image, piece.opaque);
        }
    }
    if let Some(w) = window {
        crate::viewed_frame::paint_window(state, o, (w, mask.radius()), frame, clip);
        crate::origin_tag::paint(state, o, w, frame, clip);
    }
    if let Some(w) = window.filter(|w| w.framed() && w.decorated()) {
        paint_secure_frame(state, o, (w, mask.radius()), frame, clip);
    }
}

/// Pixels to put somewhere.
#[derive(Clone, Copy)]
struct Piece<'a> {
    dest: Rect,
    src: &'a Image,
    opaque: bool,
}

/// Paints one part of a window (title bar or content); `corners` rounds
/// the top corners, or the bottom ones when its flag is set.
fn paint_part(
    frame: &mut Image,
    clip: &Rect,
    piece: &Piece<'_>,
    corners: Option<(&CornerMask, bool)>,
) {
    let dest = piece.dest;
    let Some(visible) = dest.intersect(clip) else {
        return;
    };
    let draw = |frame: &mut Image, area: Rect| {
        if let Some(a) = area.intersect(&visible) {
            let src_rect = a.translate(-dest.x, -dest.y);
            if piece.opaque {
                pixels::copy(frame, a.x, a.y, piece.src, src_rect, &a);
            } else {
                pixels::blend(frame, a.x, a.y, piece.src, src_rect, &a);
            }
        }
    };
    let Some((mask, bottom)) = corners else {
        draw(frame, dest);
        return;
    };
    let n = mask.radius() as i32;
    if dest.h < n || dest.w < 2 * n {
        draw(frame, dest);
        return;
    }
    // Rows with corners: middle strip; other rows: everything.
    let (corner_y, rest_y) = if bottom {
        (dest.max_y() - n, dest.y)
    } else {
        (dest.y, dest.y + n)
    };
    draw(frame, Rect::new(dest.x + n, corner_y, dest.w - 2 * n, n));
    draw(frame, Rect::new(dest.x, rest_y, dest.w, dest.h - n));
    mask.apply(frame, dest, &visible, piece.src, bottom);
}

/// Most pixels rounding makes a place larger than its picture; more: the app has yet to draw the new size.
const ROUNDED: i32 = 2;

/// Paints a picture from the top left corner of its place on, pixel by pixel; where the place is larger, the last column
/// and row go on (up to the round corners).
fn paint_picture(frame: &mut Image, clip: &Rect, piece: &Piece<'_>, corners: Option<&CornerMask>) {
    let (dest, src) = (piece.dest, piece.src);
    let (w, h) = (src.width() as i32, src.height() as i32);
    let (more_x, more_y) = ((dest.w - w).max(0), (dest.h - h).max(0));
    let corners = corners.filter(|_| more_x.max(more_y) <= ROUNDED);
    let own = Piece {
        dest: Rect::new(dest.x, dest.y, w, h),
        ..*piece
    };
    paint_part(frame, clip, &own, corners.map(|m| (m, true)));
    let round = corners.map_or(0, |m| m.radius() as i32);
    let mut put = |x: i32, y: i32, from: Rect| {
        let paint = if piece.opaque {
            pixels::copy
        } else {
            pixels::blend
        };
        paint(frame, dest.x + x, dest.y + y, src, from, clip);
    };
    for x in w..w + more_x {
        put(x, 0, Rect::new(w - 1, 0, 1, h - round));
    }
    for y in h..h + more_y {
        put(round, y, Rect::new(round, h - 1, w - 2 * round, 1));
        for x in w..w + if round == 0 { more_x } else { 0 } {
            put(x, y, Rect::new(w - 1, h - 1, 1, 1));
        }
    }
}

/// Whether `placed` hides everything below it inside `clip`.
pub(super) fn covers(state: &State, o: &Output, placed: &Placed, clip: &Rect) -> bool {
    let Some(s) = state.surface(placed.key) else {
        return false;
    };
    if !s.opaque || s.image.is_none() {
        return false;
    }
    let content = to_device(o, placed.content);
    let window = placed.window.and_then(|i| state.windows.get(i));
    let solid = match window {
        Some(w) if w.floating() => {
            let r = (Radius::Card.points() as f64 * o.scale()).ceil() as i32;
            Rect::new(content.x, content.y, content.w, content.h - r - ROUNDED)
        }
        _ => content,
    };
    s.scale_milli == o.scale_milli && solid.contains_rect(clip)
}
