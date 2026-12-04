//! Outlines of the pointer shapes an app can ask for (`Request::SetCursorShape`), in
//! units of 1/24 of the pointer edge like the arrow, each with its hot spot: the point
//! of the image that stands on the pointer position.

use crate::cursor::ARROW;
use ultar_surface::proto::CursorShape;

/// One closed outline.
type Polygon = &'static [(f32, f32)];

/// The middle of the grid: the hot spot of the symmetric shapes.
const MIDDLE: (f32, f32) = (12.0, 12.0);

/// The text bar: a stem between two serifs.
const TEXT: [Polygon; 3] = [
    &[(10.0, 1.0), (14.0, 1.0), (14.0, 23.0), (10.0, 23.0)],
    &[(6.0, 1.0), (18.0, 1.0), (18.0, 5.0), (6.0, 5.0)],
    &[(6.0, 19.0), (18.0, 19.0), (18.0, 23.0), (6.0, 23.0)],
];

/// The pointing hand; the finger tip is at the top.
const HAND: [Polygon; 1] = [&[
    (8.0, 1.0),
    (12.0, 1.0),
    (12.0, 9.0),
    (20.0, 11.0),
    (20.0, 18.0),
    (17.0, 23.0),
    (8.0, 23.0),
    (3.0, 16.0),
    (3.0, 12.0),
    (6.0, 12.0),
    (8.0, 14.0),
]];
const HAND_TIP: (f32, f32) = (10.0, 1.0);

/// A bar with an arrow head at both ends, left to right.
const RESIZE_EW: [Polygon; 1] = [&[
    (1.0, 12.0),
    (7.0, 6.0),
    (7.0, 10.0),
    (17.0, 10.0),
    (17.0, 6.0),
    (23.0, 12.0),
    (17.0, 18.0),
    (17.0, 14.0),
    (7.0, 14.0),
    (7.0, 18.0),
]];

/// The same, top to bottom.
const RESIZE_NS: [Polygon; 1] = [&[
    (12.0, 1.0),
    (6.0, 7.0),
    (10.0, 7.0),
    (10.0, 17.0),
    (6.0, 17.0),
    (12.0, 23.0),
    (18.0, 17.0),
    (14.0, 17.0),
    (14.0, 7.0),
    (18.0, 7.0),
]];

/// The same, top left to bottom right.
const RESIZE_NWSE: [Polygon; 1] = [&[
    (3.0, 3.0),
    (11.0, 3.0),
    (8.4, 5.6),
    (18.4, 15.6),
    (21.0, 13.0),
    (21.0, 21.0),
    (13.0, 21.0),
    (15.6, 18.4),
    (5.6, 8.4),
    (3.0, 11.0),
]];

/// The same, top right to bottom left.
const RESIZE_NESW: [Polygon; 1] = [&[
    (21.0, 3.0),
    (13.0, 3.0),
    (15.6, 5.6),
    (5.6, 15.6),
    (3.0, 13.0),
    (3.0, 21.0),
    (11.0, 21.0),
    (8.4, 18.4),
    (18.4, 8.4),
    (21.0, 11.0),
]];

/// Arrows in the four directions: two crossed double arrows with smaller heads.
const MOVE: [Polygon; 2] = [
    &[
        (1.0, 12.0),
        (6.0, 7.0),
        (6.0, 10.0),
        (18.0, 10.0),
        (18.0, 7.0),
        (23.0, 12.0),
        (18.0, 17.0),
        (18.0, 14.0),
        (6.0, 14.0),
        (6.0, 17.0),
    ],
    &[
        (12.0, 1.0),
        (7.0, 6.0),
        (10.0, 6.0),
        (10.0, 18.0),
        (7.0, 18.0),
        (12.0, 23.0),
        (17.0, 18.0),
        (14.0, 18.0),
        (14.0, 6.0),
        (17.0, 6.0),
    ],
];

/// The cross: two bars.
const CROSSHAIR: [Polygon; 2] = [
    &[(2.0, 10.0), (22.0, 10.0), (22.0, 14.0), (2.0, 14.0)],
    &[(10.0, 2.0), (14.0, 2.0), (14.0, 22.0), (10.0, 22.0)],
];

/// A ring with a bar across. The ring is one outline: the outer octagon, then the inner
/// one; the step between them is walked both ways, so it cancels out (even–odd filling).
const NOT_ALLOWED: [Polygon; 2] = [
    &[
        (7.5, 1.0),
        (16.5, 1.0),
        (23.0, 7.5),
        (23.0, 16.5),
        (16.5, 23.0),
        (7.5, 23.0),
        (1.0, 16.5),
        (1.0, 7.5),
        (7.5, 1.0),
        (9.0, 5.0),
        (15.0, 5.0),
        (19.0, 9.0),
        (19.0, 15.0),
        (15.0, 19.0),
        (9.0, 19.0),
        (5.0, 15.0),
        (5.0, 9.0),
        (9.0, 5.0),
    ],
    &[(5.6, 8.4), (8.4, 5.6), (18.4, 15.6), (15.6, 18.4)],
];

/// The outlines a shape is filled from (a point inside any of them is inside the shape).
pub(crate) fn outlines(shape: CursorShape) -> &'static [Polygon] {
    const ARROW_ONLY: [Polygon; 1] = [&ARROW];
    match shape {
        CursorShape::Default => &ARROW_ONLY,
        CursorShape::Text => &TEXT,
        CursorShape::Hand => &HAND,
        CursorShape::ResizeEw => &RESIZE_EW,
        CursorShape::ResizeNs => &RESIZE_NS,
        CursorShape::ResizeNwse => &RESIZE_NWSE,
        CursorShape::ResizeNesw => &RESIZE_NESW,
        CursorShape::Move => &MOVE,
        CursorShape::Crosshair => &CROSSHAIR,
        CursorShape::NotAllowed => &NOT_ALLOWED,
    }
}

/// The hot spot of a shape on the 24 grid: the image's origin for the arrow (as it
/// always was drawn), the finger tip of the hand, the middle of every other shape.
pub(crate) fn hot_spot(shape: CursorShape) -> (f32, f32) {
    match shape {
        CursorShape::Default => (0.0, 0.0),
        CursorShape::Hand => HAND_TIP,
        _ => MIDDLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cursor::{cursor_image_of, cursor_rect_of, hot_spot_px};
    use ultar_surface::proto::PointerSize;

    const FILL: u32 = 0xffff_ffff;
    const OUTLINE: u32 = 0xff00_0000;

    #[test]
    fn every_shape_is_its_own_image_with_fill_and_outline() {
        let images: Vec<_> = CursorShape::ALL
            .iter()
            .map(|&s| cursor_image_of(s, 1.0, FILL, OUTLINE).unwrap())
            .collect();
        for (i, img) in images.iter().enumerate() {
            let shape = CursorShape::ALL[i];
            assert_eq!((img.width(), img.height()), (24, 24), "{shape:?}");
            let count = |c: u32| img.data().iter().filter(|&&p| p == c).count();
            assert!(count(FILL) >= 20, "{shape:?} has a filled core");
            assert!(count(OUTLINE) >= 40, "{shape:?} has an outline");
            assert!(count(0) >= 100, "{shape:?} is not a block");
            assert!(images[..i].iter().all(|other| other != img), "{shape:?}");
        }
    }

    #[test]
    fn hot_spots_stand_on_the_shape_and_the_area_covers_the_image() {
        for shape in CursorShape::ALL {
            for size in [PointerSize::Normal, PointerSize::Large, PointerSize::Larger] {
                let img = cursor_image_of(shape, size.factor(), FILL, OUTLINE).unwrap();
                let edge = img.width() as i32;
                let (hx, hy) = hot_spot_px(shape, img.width());
                assert!((0..edge).contains(&hx) && (0..edge).contains(&hy));
                if shape != CursorShape::Default {
                    let at = img.pixel(hx, hy.max(1)).unwrap();
                    assert_ne!(at, 0, "{shape:?}: the hot spot is on the drawing");
                }
                let area = cursor_rect_of(shape, 100.6, 50.2, size);
                let drawn = crate::geom::Rect::new(100 - hx, 50 - hy, edge, edge);
                assert_eq!(area.intersect(&drawn), Some(drawn), "{shape:?} {size:?}");
            }
        }
        let arrow = cursor_rect_of(CursorShape::Default, 10.5, 20.2, PointerSize::Large);
        assert_eq!(
            arrow,
            crate::cursor::cursor_rect(10.5, 20.2, PointerSize::Large)
        );
        assert_eq!(hot_spot_px(CursorShape::Default, 48), (0, 0));
        assert_eq!(hot_spot_px(CursorShape::Text, 48), (24, 24));
        assert_eq!(hot_spot_px(CursorShape::Hand, 24), (10, 1));
    }
}
