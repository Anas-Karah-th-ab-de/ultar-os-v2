//! How the lines of a picture lie: from the areas the model marked to strips, in reading order.
//!
//! An area longer than wide says itself which way it runs (the axis of its pixels). A short one –
//! a page number, a word – takes the direction most of the text on the picture has. A page that
//! lies on its side gives standing strips; whether it is to be read upwards or downwards only the
//! reading tells ([`crate::Engine`]).

use crate::picture::Strip;
use std::f32::consts::{FRAC_PI_2, PI};

/// From this ratio of length to height on an area says itself which way it runs.
const LONG: f32 = 5.0;
/// From this ratio on it has a voice in the direction of the picture.
const VOICE: f32 = 3.0;
/// A slant that lifts a line's end by less than this part of its height is none.
const LEVEL: f32 = 0.2;
/// Directions closer than this belong together (radians, about 6 degrees).
const TOGETHER: f32 = 0.1;

/// An area of likely text: its pixels, as places in the map.
pub type Area = Vec<usize>;

/// How an area lies: middle, axis, and its spread along and across the axis.
struct Shape {
    x: f32,
    y: f32,
    axis: f32,
    ratio: f32,
    len: f32,
}

/// `a` as a direction without sense: -90 to 90 degrees.
fn axis(a: f32) -> f32 {
    let a = a.rem_euclid(PI);
    if a > FRAC_PI_2 {
        a - PI
    } else {
        a
    }
}

/// How far two axes are apart.
fn apart(a: f32, b: f32) -> f32 {
    axis(a - b).abs()
}

fn shape(area: &[usize], w: usize) -> Shape {
    let n = area.len() as f32;
    let place = |p: &usize| ((p % w) as f32, (p / w) as f32);
    let (sx, sy) = area
        .iter()
        .map(place)
        .fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
    let (x, y) = (sx / n, sy / n);
    let (mut xx, mut yy, mut xy) = (0.0f32, 0.0f32, 0.0f32);
    for (px, py) in area.iter().map(place) {
        xx += (px - x) * (px - x);
        yy += (py - y) * (py - y);
        xy += (px - x) * (py - y);
    }
    let root = ((xx - yy) * (xx - yy) + 4.0 * xy * xy).sqrt();
    let (long, wide) = ((xx + yy + root) / 2.0 / n, (xx + yy - root) / 2.0 / n);
    Shape {
        x: x + 0.5,
        y: y + 0.5,
        axis: axis(0.5 * (2.0 * xy).atan2(xx - yy)),
        ratio: (long / wide.max(1e-3)).sqrt(),
        len: (12.0 * long).sqrt(),
    }
}

/// The direction most of the text runs in, by length: the axis with the most text around it.
fn common(shapes: &[Shape]) -> f32 {
    let voices = || shapes.iter().filter(|s| s.ratio >= VOICE);
    let around = |a: f32| -> f32 {
        let near = voices().filter(|s| apart(s.axis, a) < TOGETHER);
        near.map(|s| s.len).sum()
    };
    let best = voices().max_by(|a, b| around(a.axis).total_cmp(&around(b.axis)));
    let Some(best) = best.map(|s| s.axis) else {
        return 0.0;
    };
    // the mean of those around it, as offsets from it (an axis has no beginning to count from)
    let near = voices().filter(|s| apart(s.axis, best) < TOGETHER);
    let (sum, len) = near.fold((0.0, 0.0), |(sum, len), s| {
        (sum + axis(s.axis - best) * s.len, len + s.len)
    });
    axis(best + sum / len)
}

/// The strip around the pixels of `area` in the direction `turn`, without any margin.
fn strip(area: &[usize], w: usize, s: &Shape, turn: f32) -> Strip {
    let (sin, cos) = turn.sin_cos();
    let mut range = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
    for p in area {
        let (x, y) = ((p % w) as f32 + 0.5 - s.x, (p / w) as f32 + 0.5 - s.y);
        let (along, across) = (x * cos + y * sin, y * cos - x * sin);
        range = [
            range[0].min(along),
            range[1].max(along),
            range[2].min(across),
            range[3].max(across),
        ];
    }
    let (along, across) = ((range[0] + range[1]) / 2.0, (range[2] + range[3]) / 2.0);
    Strip {
        x: s.x + along * cos - across * sin,
        y: s.y + along * sin + across * cos,
        // (a pixel is as wide as it is, whichever way the line runs)
        w: range[1] - range[0] + 1.0,
        h: range[3] - range[2] + 1.0,
        turn,
    }
}

/// The strips of `areas` (of a map `w` wide), each in the direction it runs, and the direction
/// most of them have. `level`: a picture of a screen, all of them stand level whatever they look
/// like (a clock alone on it, the icons of a bar below each other).
pub fn strips(areas: &[Area], w: usize, level: bool) -> (Vec<Strip>, f32) {
    let shapes: Vec<Shape> = areas.iter().map(|a| shape(a, w)).collect();
    if level {
        let upright = |(area, s): (&Area, &Shape)| strip(area, w, s, 0.0);
        return (areas.iter().zip(&shapes).map(upright).collect(), 0.0);
    }
    let page = common(&shapes);
    let lying = |(area, s): (&Area, &Shape)| {
        // (an axis has two ends: all lines of a page are read from the same side)
        let own = if s.ratio >= LONG {
            page + axis(s.axis - page)
        } else {
            page
        };
        let found = strip(area, w, s, own);
        if own.tan().abs() * found.w < LEVEL * found.h {
            return strip(area, w, s, 0.0);
        }
        found
    };
    (areas.iter().zip(&shapes).map(lying).collect(), page)
}

/// Whether `a` and `b` touch each other in one row: pieces of one line.
pub fn touch(a: &Strip, b: &Strip) -> bool {
    let (sin, cos) = if a.w > b.w { a.turn } else { b.turn }.sin_cos();
    let (x, y) = (b.x - a.x, b.y - a.y);
    let (along, across) = (x * cos + y * sin, y * cos - x * sin);
    // (a short piece is grown less, so it is lower)
    let (low, high) = (a.h.min(b.h), a.h.max(b.h));
    let alike = low * 3.0 > high && across.abs() < high / 3.0;
    alike && along.abs() < (a.w + b.w) / 2.0
}

/// Sorts `items` as a person reads them on a page turned by `page`: row after row from the top,
/// within a row from the left, or from the `right`. `place`: where an item lies.
pub fn in_order<T>(items: Vec<T>, page: f32, right: bool, place: impl Fn(&T) -> Strip) -> Vec<T> {
    let (sin, cos) = page.sin_cos();
    let mut items: Vec<(f32, f32, f32, T)> = items
        .into_iter()
        .map(|item| {
            let s = place(&item);
            let along = s.x * cos + s.y * sin;
            let along = if right { -along } else { along };
            (s.y * cos - s.x * sin, along, s.h, item)
        })
        .collect();
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    // (rows first, each by itself then: "at about the same height" is no order to sort by)
    let mut rows: Vec<Vec<(f32, f32, f32, T)>> = Vec::new();
    for item in items {
        let row = rows.last_mut().filter(|row| {
            let first = &row[0];
            (item.0 - first.0).abs() < item.2.min(first.2) / 2.0
        });
        match row {
            Some(row) => row.push(item),
            None => rows.push(vec![item]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
    rows.into_iter().flatten().map(|item| item.3).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Strip {
        Strip {
            x,
            y,
            w: 80.0,
            h: 20.0,
            turn: 0.0,
        }
    }

    #[test]
    fn rows_begin_on_the_side_the_page_is_read_from() {
        let page = [
            ("price", at(200.0, 12.0)),
            ("name", at(20.0, 10.0)),
            ("tea", at(20.0, 40.0)),
            ("3,50", at(200.0, 43.0)),
        ];
        let order = |turn: f32, right: bool| -> Vec<&str> {
            let sorted = in_order(page.to_vec(), turn, right, |item| item.1);
            sorted.into_iter().map(|item| item.0).collect()
        };
        assert_eq!(order(0.0, false), ["name", "price", "tea", "3,50"]);
        assert_eq!(order(0.0, true), ["price", "name", "3,50", "tea"]);
        // seen from the other side everything comes the other way round
        assert_eq!(order(PI, false), ["3,50", "tea", "price", "name"]);
    }
}
