//! Finding the lines: the model paints, for every pixel, how likely it belongs to text; the
//! connected likely areas are the lines. Each is given back as an upright rectangle, a little
//! larger than the area (the model marks the core of a line, not its full height).

use crate::picture::{Picture, Rect};
use std::path::Path;
use tract_onnx::prelude::*;

/// Side of the model's input (a multiple of 32); the picture is fitted into it.
pub const SIDE: usize = 960;
/// A pixel counts as text above this likelihood.
const TEXT: f32 = 0.3;
/// An area counts as a line when its mean likelihood is at least this.
const LINE: f32 = 0.6;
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

/// Bounds of an area (x0, y0, x1, y1) and its pixels.
type Area = ((usize, usize, usize, usize), Vec<usize>);

/// The connected areas of `mask` (`w` wide).
fn areas(mask: &[bool], w: usize) -> Vec<Area> {
    let h = mask.len() / w.max(1);
    let mut seen = vec![false; mask.len()];
    let mut out = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        let mut area = vec![start];
        seen[start] = true;
        let mut bounds = (usize::MAX, usize::MAX, 0, 0);
        let mut next = 0;
        while next < area.len() {
            let p = area[next];
            next += 1;
            let (x, y) = (p % w, p / w);
            bounds = (
                bounds.0.min(x),
                bounds.1.min(y),
                bounds.2.max(x),
                bounds.3.max(y),
            );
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
        out.push((bounds, area));
    }
    out
}

/// The lines of a likelihood map `map` (`w` wide), in the map's pixels, from the top down.
pub fn lines(map: &[f32], w: usize) -> Vec<Rect> {
    let mask: Vec<bool> = map.iter().map(|v| *v > TEXT).collect();
    let mut out = Vec::new();
    for ((x0, y0, x1, y1), pixels) in areas(&mask, w) {
        let (bw, bh) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
        let mean = pixels.iter().map(|p| map[*p]).sum::<f32>() / pixels.len() as f32;
        if bw < 4.0 || bh < 4.0 || mean < LINE {
            continue;
        }
        let grow = bw * bh * GROW / (2.0 * (bw + bh));
        out.push(Rect {
            x: x0 as f32 - grow,
            y: y0 as f32 - grow,
            w: bw + 2.0 * grow,
            h: bh + 2.0 * grow,
        });
    }
    // from the top down; lines at about the same height from the start of the row
    out.sort_by(|a, b| {
        let same_row = (a.y - b.y).abs() < a.h.min(b.h) / 2.0;
        if same_row {
            a.x.total_cmp(&b.x)
        } else {
            a.y.total_cmp(&b.y)
        }
    });
    out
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

    /// Where the lines of text are in `picture`, from the top down.
    pub fn find(&mut self, picture: &Picture) -> TractResult<Vec<Rect>> {
        let scale = (SIDE as f32 / picture.w as f32).min(SIDE as f32 / picture.h as f32);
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
        let map: Vec<f32> = match self.npu.as_mut() {
            Some(net) => crate::npu::run(net, t.as_slice().unwrap_or(&[]))?,
            None => {
                let out = self.model.run(tvec!(t.into_tensor().into()))?;
                out[0]
                    .to_plain_array_view::<f32>()?
                    .iter()
                    .copied()
                    .collect()
            }
        };
        let (pw, ph) = (picture.w as f32, picture.h as f32);
        let found = lines(&map, SIDE).into_iter().map(|r| {
            let (x, y) = ((r.x / scale).max(0.0), (r.y / scale).max(0.0));
            Rect {
                x,
                y,
                w: (r.w / scale).min(pw - x),
                h: (r.h / scale).min(ph - y),
            }
        });
        Ok(found.filter(|r| r.w >= 4.0 && r.h >= 4.0).collect())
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
        paint(34, 8, 60, 14, 0.9); // upper line, end
        paint(4, 9, 28, 15, 0.9); // upper line, start
        paint(2, 44, 4, 46, 0.9); // a speck
        paint(40, 40, 60, 46, 0.4); // unsure
        let found = lines(&map, w);
        assert_eq!(found.len(), 3);
        assert!(found[0].x < found[1].x && (found[0].y - found[1].y).abs() < 3.0);
        assert!(found[2].y > found[0].y);
        // grown beyond the marked core
        assert!(found[2].x < 10.0 && found[2].h > 6.0);
    }
}
