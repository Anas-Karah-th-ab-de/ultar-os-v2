//! Finding the lines: the model paints, for every pixel, how likely it belongs to text; the
//! connected likely areas are the lines. Each is given back as a strip that lies as the line does
//! ([`crate::lay`]), a little larger than the area (the model marks the core of a line, not its
//! full height).

use crate::lay;
use crate::picture::{Picture, Strip};
use std::path::Path;
use tract_onnx::prelude::*;

/// Side of the model's input (a multiple of 32); the picture is fitted into it.
pub const SIDE: usize = 960;
/// A pixel counts as text above this likelihood.
const TEXT: f32 = 0.3;
/// An area counts as a line when its mean likelihood is at least this.
const LINE: f32 = 0.6;
/// Most areas of a picture that are looked at, the largest of them: a page of a book has some
/// sixty lines, a full table on a screen some hundred cells. A picture of nothing but specks has
/// tens of thousands, and each is read on its own.
pub const MOST: usize = 400;
/// How much an area grows to cover the whole line (its area times this, spread over its edge).
const GROW: f32 = 1.6;
/// Mean and spread of the colours the model was trained with (blue, green, red).
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];

type Model = std::sync::Arc<TypedRunnableModel>;

/// The model that finds lines.
pub struct Finder {
    model: Model,
    npu: Option<ultar_hal_npu::Net>,
}

/// The connected areas of `mask` (`w` wide): the pixels of each.
fn areas(mask: &[bool], w: usize) -> Vec<lay::Area> {
    let h = mask.len() / w.max(1);
    let mut seen = vec![false; mask.len()];
    let mut out = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        let mut area = vec![start];
        seen[start] = true;
        let mut next = 0;
        while next < area.len() {
            let p = area[next];
            next += 1;
            let (x, y) = (p % w, p / w);
            let around = [
                (x > 0).then(|| p - 1),
                (x + 1 < w).then(|| p + 1),
                (y > 0).then(|| p - w),
                (y + 1 < h).then(|| p + w),
            ];
            for q in around.into_iter().flatten() {
                if mask[q] && !seen[q] {
                    seen[q] = true;
                    area.push(q);
                }
            }
        }
        out.push(area);
    }
    out
}

/// The strip around a whole line, for the one around its marked core.
fn grown(s: &Strip) -> Strip {
    let grow = s.w * s.h * GROW / (2.0 * (s.w + s.h));
    Strip {
        w: s.w + 2.0 * grow,
        h: s.h + 2.0 * grow,
        ..*s
    }
}

/// `areas` with the pieces of one line put together: a thin word at its end or the sign inside a
/// number parts what the model marks now and then. `strips`: where the areas lie.
fn joined(areas: Vec<lay::Area>, strips: &[Strip]) -> Vec<lay::Area> {
    let whole: Vec<Strip> = strips.iter().map(grown).collect();
    let mut line: Vec<usize> = (0..areas.len()).collect();
    for b in 1..areas.len() {
        for a in (0..b).filter(|a| lay::touch(&whole[*a], &whole[b])) {
            let (from, to) = (line[b].max(line[a]), line[b].min(line[a]));
            line.iter_mut()
                .filter(|l| **l == from)
                .for_each(|l| *l = to);
        }
    }
    let mut out = vec![lay::Area::new(); areas.len()];
    for (area, line) in areas.into_iter().zip(line) {
        out[line].extend(area);
    }
    out.retain(|area| !area.is_empty());
    out
}

/// The lines of a likelihood map `map` (`w` wide), in the map's pixels, from the top down as the
/// page lies, and which way its text runs (radians, clockwise from level). `level`: the picture of
/// a screen ([`lay::strips`]).
pub fn lines(map: &[f32], w: usize, level: bool) -> (Vec<Strip>, f32) {
    let mask: Vec<bool> = map.iter().map(|v| *v > TEXT).collect();
    let likely =
        |area: &lay::Area| area.iter().map(|p| map[*p]).sum::<f32>() / area.len() as f32 >= LINE;
    let mut found: Vec<lay::Area> = areas(&mask, w).into_iter().filter(likely).collect();
    found.sort_by_key(|area| std::cmp::Reverse(area.len()));
    found.truncate(MOST);
    let (strips, _) = lay::strips(&found, w, level);
    let (strips, page) = lay::strips(&joined(found, &strips), w, level);
    let lines = strips.iter().filter(|s| s.w >= 4.0 && s.h >= 4.0);
    (
        lay::in_order(lines.map(grown).collect(), page, false, |s| *s),
        page,
    )
}

/// How much smaller (or larger) `picture` is in the model's input.
fn fitted(picture: &Picture) -> f32 {
    (SIDE as f32 / picture.w as f32).min(SIDE as f32 / picture.h as f32)
}

impl Finder {
    /// Loads the model.
    pub fn load(
        path: &Path,
        npu: Option<&std::sync::Arc<ultar_hal_npu::Npu>>,
    ) -> TractResult<Finder> {
        let model = tract_onnx::onnx()
            // the file names sizes that only hold for its own free input size
            .with_ignore_output_shapes(true)
            .with_ignore_value_info(true)
            .model_for_path(path)?
            .with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into())?
            .into_optimized()?
            .into_runnable()?;
        let dir = path.parent().unwrap_or(Path::new("."));
        let npu = npu.and_then(|n| crate::npu::load(n, dir, "find"));
        Ok(Finder { model, npu })
    }

    /// Whether this model runs on the NPU.
    pub fn on_npu(&self) -> bool {
        self.npu.is_some()
    }

    /// How likely every place of `picture` belongs to text: the picture as it is fitted into
    /// [`SIDE`] x [`SIDE`] places, from its upper left corner.
    pub fn map(&mut self, picture: &Picture) -> TractResult<Vec<f32>> {
        let scale = fitted(picture);
        let (nw, nh) = (
            ((picture.w as f32 * scale) as usize).clamp(1, SIDE),
            ((picture.h as f32 * scale) as usize).clamp(1, SIDE),
        );
        let mut t = tract_ndarray::Array4::<f32>::zeros((1, 3, SIDE, SIDE));
        for y in 0..nh {
            for x in 0..nw {
                let c = picture.sample(
                    (x as f32 + 0.5) / scale - 0.5,
                    (y as f32 + 0.5) / scale - 0.5,
                );
                for k in 0..3 {
                    // the model takes blue, green, red
                    t[[0, k, y, x]] = (c[2 - k] / 255.0 - MEAN[k]) / SPREAD[k];
                }
            }
        }
        if let Some(net) = self.npu.as_mut() {
            return crate::npu::run(net, t.as_slice().unwrap_or(&[]));
        }
        let out = self.model.run(tvec!(t.into_tensor().into()))?;
        let map = out[0].to_plain_array_view::<f32>()?;
        Ok(map.iter().copied().collect())
    }

    /// Where the lines of text are in `picture`, from the top down as the page lies, and which way
    /// its text runs. `level`: it is a picture of a screen.
    pub fn find(&mut self, picture: &Picture, level: bool) -> TractResult<(Vec<Strip>, f32)> {
        let (scale, map) = (fitted(picture), self.map(picture)?);
        let (pw, ph) = (picture.w as f32, picture.h as f32);
        let (found, page) = lines(&map, SIDE, level);
        let found = found.into_iter().map(|s| {
            let s = Strip {
                x: s.x / scale,
                y: s.y / scale,
                w: s.w / scale,
                h: s.h / scale,
                ..s
            };
            // (a level line that touches the edge of the picture ends there)
            match s.turn == 0.0 {
                true => Strip::upright(s.bounds(pw, ph)),
                false => s,
            }
        });
        let found = found.filter(|s| s.w >= 4.0 && s.h >= 4.0);
        Ok((found.collect(), page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn likely_areas_become_lines_from_the_top_down() {
        let w = 64;
        let mut map = vec![0.05f32; w * 48];
        let mut paint = |x0: usize, y0: usize, x1: usize, y1: usize, v: f32| {
            for y in y0..y1 {
                for x in x0..x1 {
                    map[y * w + x] = v;
                }
            }
        };
        paint(10, 30, 50, 36, 0.9); // lower line
        paint(40, 8, 60, 14, 0.9); // upper line, end
        paint(4, 9, 28, 15, 0.9); // upper line, start
        paint(2, 44, 4, 46, 0.9); // a speck
        paint(40, 40, 60, 46, 0.4); // unsure
        let (found, page) = lines(&map, w, false);
        assert_eq!(found.len(), 3);
        assert_eq!(page, 0.0);
        assert!(found.iter().all(|s| s.turn == 0.0));
        assert!(found[0].x < found[1].x && (found[0].y - found[1].y).abs() < 3.0);
        assert!(found[2].y > found[0].y);
        // grown beyond the marked core
        assert!(found[2].bounds(64.0, 48.0).x < 10.0 && found[2].h > 6.0);
    }

    #[test]
    fn pieces_of_one_line_are_one_strip() {
        let (w, h) = (200, 60);
        let bars = |bars: &[(usize, usize)]| {
            let mut map = vec![0.05f32; w * h];
            for (x0, x1) in bars {
                for y in 20..30 {
                    map[y * w + x0..y * w + x1].fill(0.9);
                }
            }
            lines(&map, w, false).0
        };
        // a word, a blank, a line: what is grown touches
        let one = bars(&[(12, 24), (34, 150)]);
        assert_eq!(one.len(), 1);
        assert!(one[0].bounds(200.0, 60.0).x < 12.0 && one[0].w > 138.0);
        // the columns of a table stand farther apart
        assert_eq!(bars(&[(10, 60), (80, 150)]).len(), 2);
    }

    /// A map with `lines` bars of `len` x `high` pixels below each other, turned by `turn`.
    fn slanted(turn: f32, (len, high): (f32, f32), lines: usize) -> Vec<f32> {
        let (side, (sin, cos)) = (400usize, turn.sin_cos());
        let mut map = vec![0.05f32; side * side];
        for (i, v) in map.iter_mut().enumerate() {
            let (x, y) = ((i % side) as f32 - 199.5, (i / side) as f32 - 199.5);
            let (along, across) = (x * cos + y * sin, y * cos - x * sin);
            let row = across / 30.0 + lines as f32 / 2.0;
            let inside = row >= 0.0 && row < lines as f32 && along.abs() < len / 2.0;
            if inside && (row.fract() - 0.5).abs() * 30.0 < high / 2.0 {
                *v = 0.9;
            }
        }
        map
    }

    #[test]
    fn slanted_and_standing_lines_give_strips_that_lie_as_they_do() {
        for degrees in [-40.0f32, -12.0, -3.0, 1.0, 2.0, 7.0, 25.0, 88.0] {
            let turn = degrees.to_radians();
            let (found, page) = lines(&slanted(turn, (220.0, 10.0), 4), 400, false);
            assert_eq!(found.len(), 4, "{degrees}");
            assert!((page - turn).abs() < 0.01, "{degrees}: {page}");
            for (i, s) in found.iter().enumerate() {
                assert!((s.turn - turn).abs() < 0.01, "{degrees}: line {i}");
                assert!(
                    s.w * s.h < 1.8 * 252.0 * 26.0,
                    "{degrees}: as large as the line"
                );
                // the first one is the upper one as the page lies
                let down = (s.y - 199.5) * turn.cos() - (s.x - 199.5) * turn.sin();
                let row = (i as f32 - 1.5) * 30.0;
                assert!((down - row).abs() < 3.0, "{degrees}: row {i} at {down}");
            }
        }
    }

    /// What stands on a screen runs level: a bar with its icons below each other is no page on its
    /// side, and a slanted sign no slanted page.
    #[test]
    fn everything_on_a_screen_is_level() {
        let standing = slanted(88.0f32.to_radians(), (220.0, 10.0), 1);
        let (found, page) = lines(&standing, 400, false);
        assert!(page > 1.5 && found[0].turn > 1.5);
        let (found, page) = lines(&standing, 400, true);
        assert_eq!((page, found[0].turn), (0.0, 0.0));
        // (18 pixels wide as it leans, and what every line is grown by)
        assert!(found[0].h > 200.0 && found[0].w < 50.0, "{:?}", found[0]);
    }

    /// A picture of nothing but specks: so many are read, the largest, and no more.
    #[test]
    fn a_picture_full_of_specks_does_not_take_hours() {
        let (side, step) = (SIDE, 12);
        let mut map = vec![0.05f32; side * side];
        for y in (0..side - step).step_by(step) {
            for x in (0..side - step).step_by(step) {
                // (each stands for itself: farther apart than they grow)
                let (wide, high) = if (x / step + y / step) % 9 == 0 {
                    (6, 5)
                } else {
                    (4, 4)
                };
                for row in y..y + high {
                    map[row * side + x..row * side + x + wide].fill(0.9);
                }
            }
        }
        let begun = std::time::Instant::now();
        let (found, _) = lines(&map, side, false);
        assert!(!found.is_empty() && found.len() <= MOST, "{}", found.len());
        assert!(begun.elapsed().as_secs() < 20, "{:?}", begun.elapsed());
    }
}
