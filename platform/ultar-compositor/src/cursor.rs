//! Images the compositor draws itself: the pointer and the recording
//! indicator (a dot at the top end corner of every output while the
//! screen is captured; apps cannot draw over it or hide it).

use crate::cursor_shapes;
use crate::geom::Rect;
use crate::output::Output;
use crate::pixels::{self, Image};
use ultar_surface::proto::{CursorShape, PointerSize};
use ultar_ui::tokens::{self, Space};

/// Edge of the pointer image in logical points (token `size.icon`).
pub const CURSOR: i32 = tokens::size::ICON as i32;

/// The logical area the arrow of `size` covers at a position.
pub fn cursor_rect(x: f64, y: f64, size: PointerSize) -> Rect {
    let edge = (f64::from(CURSOR) * size.factor()).ceil() as i32;
    Rect::new(
        x.floor() as i32 - 1,
        y.floor() as i32 - 1,
        edge + 2,
        edge + 2,
    )
}

/// The logical area the pointer image of a shape covers at a position: the image is
/// drawn with its hot spot on the position (one point more around than the arrow has,
/// for the rounding of the hot spot to device pixels).
pub fn cursor_rect_of(shape: CursorShape, x: f64, y: f64, size: PointerSize) -> Rect {
    let arrow = cursor_rect(x, y, size);
    let (hx, hy) = cursor_shapes::hot_spot(shape);
    if (hx, hy) == (0.0, 0.0) {
        return arrow;
    }
    let edge = f64::from(CURSOR) * size.factor();
    let back = |hot: f32| (f64::from(hot) * edge / 24.0).ceil() as i32 + 1;
    Rect::new(
        arrow.x - back(hx),
        arrow.y - back(hy),
        arrow.w + 2,
        arrow.h + 2,
    )
}

/// The hot spot of a shape in the pixels of its image of `edge` pixels: the image is
/// drawn that far up and left of the pointer position.
pub fn hot_spot_px(shape: CursorShape, edge: u32) -> (i32, i32) {
    let (hx, hy) = cursor_shapes::hot_spot(shape);
    let px = |hot: f32| (hot * edge as f32 / 24.0).round() as i32;
    (px(hx), px(hy))
}

/// Arrow outline in units of 1/24 of the cursor edge (the classic pointer).
pub(crate) const ARROW: [(f32, f32); 7] = [
    (1.0, 1.0),
    (1.0, 18.0),
    (5.0, 14.0),
    (8.0, 21.0),
    (11.0, 20.0),
    (8.0, 13.0),
    (13.0, 13.0),
];

fn inside(poly: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut odd = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// Draws the arrow at a scale: fill in the theme's text colour, outline
/// in its ground colour.
pub fn cursor_image(scale: f64, fill: u32, outline: u32) -> Option<Image> {
    cursor_image_of(CursorShape::Default, scale, fill, outline)
}

/// Draws the pointer image of a shape at a scale, like the arrow: fill in the theme's
/// text colour, outline in its ground colour.
pub fn cursor_image_of(shape: CursorShape, scale: f64, fill: u32, outline: u32) -> Option<Image> {
    let polys = cursor_shapes::outlines(shape);
    let hit = |x: f32, y: f32| polys.iter().any(|p| inside(p, x, y));
    let edge = ((f64::from(CURSOR) * scale).ceil() as u32).max(1);
    let mut img = Image::new(edge, edge, 0)?;
    let unit = edge as f32 / 24.0;
    let width = edge as usize;
    for y in 0..edge {
        for x in 0..edge {
            let (mut core, mut any) = (0u32, 0u32);
            for s in 0..4 {
                let px = (x as f32 + (s % 2) as f32 * 0.5 + 0.25) / unit;
                let py = (y as f32 + (s / 2) as f32 * 0.5 + 0.25) / unit;
                let near = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)]
                    .iter()
                    .any(|(dx, dy)| hit(px + dx, py + dy));
                core += u32::from(
                    hit(px, py)
                        && [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)]
                            .iter()
                            .all(|(dx, dy)| hit(px + dx * 0.9, py + dy * 0.9)),
                );
                any += u32::from(hit(px, py) || near);
            }
            let px = if core > 0 {
                pixels::over(scaled(outline, any * 64), scaled(fill, core * 64))
            } else {
                scaled(outline, any * 64)
            };
            img.data_mut()[y as usize * width + x as usize] = px;
        }
    }
    Some(img)
}

fn scaled(color: u32, amount: u32) -> u32 {
    let a = amount.min(255);
    let ch = |shift: u32| (((color >> shift) & 0xff) * a / 255) << shift;
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// Edge of the recording indicator in logical points.
const INDICATOR: i32 = Space::S12.points() as i32;

/// Where the recording indicator is drawn on an output (logical): its top
/// end corner (top left in right-to-left languages). It is the screen's mark
/// ([`MarkSlot::Screen`]).
pub fn indicator_rect(o: &Output, rtl: bool) -> Rect {
    mark_rect(o, rtl, MarkSlot::Screen)
}

/// The recording marks in their fixed order from the end edge (a mark never moves when
/// another one comes or goes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkSlot {
    /// Screen shared, seen from another device or recorded, location read (blue).
    Screen,
    /// Microphone (orange).
    Microphone,
    /// Camera (green).
    Camera,
}

/// Every slot.
pub const MARK_SLOTS: [MarkSlot; 3] = [MarkSlot::Screen, MarkSlot::Microphone, MarkSlot::Camera];

/// Where a recording mark is drawn on an output (logical): in a row along the top edge,
/// starting at the end corner (top left in right-to-left languages).
pub fn mark_rect(o: &Output, rtl: bool, slot: MarkSlot) -> Rect {
    let r = o.logical_rect();
    let margin = Space::S8.points() as i32;
    let step = (INDICATOR + Space::S4.points() as i32) * slot as i32;
    let x = if rtl {
        r.x + margin + step
    } else {
        r.max_x() - margin - INDICATOR - step
    };
    Rect::new(x, r.y + margin, INDICATOR, INDICATOR)
}

/// A filled dot of `color` (premultiplied) with a soft edge.
pub fn dot_image(edge: u32, color: u32) -> Option<Image> {
    let mut img = Image::new(edge, edge, 0)?;
    let c = edge as f32 / 2.0;
    for y in 0..edge {
        for x in 0..edge {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            let cover = (c - d + 0.5).clamp(0.0, 1.0);
            img.data_mut()[(y * edge + x) as usize] = scaled(color, (cover * 255.0) as u32);
        }
    }
    Some(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_is_drawn_with_outline() {
        let img = cursor_image(1.0, 0xffff_ffff, 0xff00_0000).unwrap();
        assert_eq!(img.width(), 24);
        assert_eq!(
            img.pixel(23, 23),
            Some(0),
            "outside the arrow is transparent"
        );
        let body = img.pixel(3, 10).unwrap();
        assert_eq!(body >> 24, 0xff);
        assert!(body & 0xff > 0x80, "inside is the fill colour");
        let big = cursor_image(2.0, 0xffff_ffff, 0xff00_0000).unwrap();
        assert_eq!(big.width(), 48);
        assert_eq!(
            cursor_rect(10.5, 20.2, PointerSize::Normal),
            Rect::new(9, 19, 26, 26)
        );
        assert_eq!(
            cursor_rect(10.5, 20.2, PointerSize::Large),
            Rect::new(9, 19, 38, 38)
        );
        assert_eq!(
            cursor_rect(10.5, 20.2, PointerSize::Larger),
            Rect::new(9, 19, 50, 50)
        );
        // A larger pointer image is drawn at the size's factor of the output scale.
        let large = cursor_image(PointerSize::Large.factor(), 0xffff_ffff, 0xff00_0000).unwrap();
        assert_eq!(large.width(), 36);
        assert!(inside(&ARROW, 2.0, 10.0));
        assert!(!inside(&ARROW, 20.0, 2.0));
        assert_eq!(scaled(0xff80_4020, 128), 0x8040_2010);
    }
}
