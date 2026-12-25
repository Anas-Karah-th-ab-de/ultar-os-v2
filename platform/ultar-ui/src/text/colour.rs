//! Glyphs that bring their own colours: the emoji of the font pack `Zsye` (table `COLR`, versions 0
//! and 1, OFFEN-PLAN 1.5).
//!
//! The font describes such a glyph as a small painting: a shape (an outline or a box) becomes the
//! clip, a flat colour or a gradient fills it, layers are laid over each other. It is painted here
//! once per size and kept with the other glyphs; colours are premultiplied sRGB, gradients run
//! between premultiplied colours (as in Skia).

use super::raster::{GlyphMask, Picture};
use ab_glyph_rasterizer::{point, Point as RPoint, Rasterizer};
use rustybuzz::ttf_parser::colr::{ClipBox, ColorStop, CompositeMode, GradientExtend};
use rustybuzz::ttf_parser::colr::{Paint, Painter};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder, RgbaColor, Transform};
use rustybuzz::Face;

/// A colour, premultiplied: red, green, blue, alpha from 0 to 1.
pub(super) type Px = [f32; 4];

/// Longest edge that is painted; a bigger glyph is painted this large and drawn enlarged.
const MAX_EDGE: f32 = 512.0;
/// Some pictures reach over the glyph's cell (its advance, the font's ascent and descent) by up to
/// this much of an em on each side.
const ROOM: f32 = 0.15;

/// The picture of glyph `id` at `scale` pixels per font unit, relative to the pen position on the
/// baseline; `None`: the glyph has no colours of its own.
pub(super) fn paint(face: &Face<'static>, id: GlyphId, scale: f32) -> Option<GlyphMask> {
    if !face.is_color_glyph(id) {
        return None;
    }
    let room = face.units_per_em() as f32 * ROOM;
    let advance = f32::from(face.glyph_hor_advance(id)?);
    let left = (-room * scale).floor();
    let right = ((advance + room) * scale).ceil();
    let top = (-(f32::from(face.ascender()) + room) * scale).floor();
    let bottom = (-(f32::from(face.descender()) - room) * scale).ceil();
    let (w, h) = (right - left, bottom - top);
    if !(w >= 1.0 && h >= 1.0 && w <= 65_536.0 && h <= 65_536.0) {
        return Some(GlyphMask::default());
    }
    let k = (MAX_EDGE / w.max(h)).min(1.0);
    let (pw, ph) = ((w * k).ceil() as usize, (h * k).ceil() as usize);
    // from the units of the font (y up) to the pixels of the picture (y down)
    let to = Transform::new(scale * k, 0.0, 0.0, -scale * k, -left * k, -top * k);
    let mut painting = Painting::new(face, (pw, ph), to);
    // a colour the text decides (palette index 0xFFFF) does not occur in an emoji font
    let ink = RgbaColor::new(0, 0, 0, u8::MAX);
    face.paint_color_glyph(id, 0, ink, &mut painting)?;
    let picture = painting.finish();
    Some(GlyphMask {
        width: w as usize,
        height: h as usize,
        left: left as i32,
        top: top as i32,
        data: Vec::new(),
        picture: Some(picture),
    })
}

/// The painting in progress.
struct Painting<'f> {
    face: &'f Face<'static>,
    size: (usize, usize),
    /// The last one maps what is drawn now to pixels.
    maps: Vec<Transform>,
    /// Coverage of the shape named last, until it becomes a clip or is painted.
    shape: Option<Vec<f32>>,
    /// The last one is what may be painted (each already cut by the ones before it).
    clips: Vec<Vec<f32>>,
    layers: Vec<(CompositeMode, Vec<Px>)>,
}

impl<'f> Painting<'f> {
    fn new(face: &'f Face<'static>, size: (usize, usize), to: Transform) -> Painting<'f> {
        Painting {
            face,
            size,
            maps: vec![to],
            shape: None,
            clips: Vec::new(),
            layers: vec![(CompositeMode::SourceOver, empty(size))],
        }
    }

    fn map(&self) -> Transform {
        // (the first one is never taken off)
        let last = self.maps.last().copied();
        last.unwrap_or(Transform::new_scale(1.0, 1.0))
    }

    fn finish(mut self) -> Picture {
        while self.layers.len() > 1 {
            self.pop_layer();
        }
        let pixels = self.layers.pop().map(|(_, p)| p).unwrap_or_default();
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let straight = |p: Px| match p[3] {
            a if a > 0.0 => [byte(p[0] / a), byte(p[1] / a), byte(p[2] / a), byte(a)],
            _ => [0; 4],
        };
        Picture {
            width: self.size.0 as u32,
            height: self.size.1 as u32,
            rgba: pixels.into_iter().flat_map(straight).collect(),
        }
    }

    /// Cuts what may be painted by `shape` too.
    fn cut(&mut self, mut shape: Vec<f32>) {
        if let Some(before) = self.clips.last() {
            shape.iter_mut().zip(before).for_each(|(s, b)| *s *= b);
        }
        self.clips.push(shape);
    }
}

impl<'a> Painter<'a> for Painting<'_> {
    fn outline_glyph(&mut self, glyph_id: GlyphId) {
        let mut path = Path::new(self.size, self.map());
        self.face.outline_glyph(glyph_id, &mut path);
        self.shape = Some(path.coverage());
    }

    fn paint(&mut self, paint: Paint<'a>) {
        let fill = Fill::new(&paint, self.map());
        let shape = self.shape.take();
        let (width, clip) = (self.size.0, self.clips.last());
        let Some((_, layer)) = self.layers.last_mut() else {
            return;
        };
        for (i, px) in layer.iter_mut().enumerate() {
            let within = |c: Option<&Vec<f32>>| c.map_or(1.0, |c| c.get(i).copied().unwrap_or(0.0));
            let cover = within(clip) * within(shape.as_ref());
            if cover > 0.0 {
                let centre = ((i % width) as f32 + 0.5, (i / width) as f32 + 0.5);
                let source = fill.at(centre).map(|v| v * cover);
                *px = super::compose::compose(CompositeMode::SourceOver, source, *px);
            }
        }
    }

    fn push_clip(&mut self) {
        if let Some(shape) = self.shape.take() {
            self.cut(shape);
        }
    }

    fn push_clip_box(&mut self, b: ClipBox) {
        let mut path = Path::new(self.size, self.map());
        path.move_to(b.x_min, b.y_min);
        path.line_to(b.x_max, b.y_min);
        path.line_to(b.x_max, b.y_max);
        path.line_to(b.x_min, b.y_max);
        path.close();
        self.cut(path.coverage());
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn push_layer(&mut self, mode: CompositeMode) {
        self.layers.push((mode, empty(self.size)));
    }

    fn pop_layer(&mut self) {
        if self.layers.len() < 2 {
            return;
        }
        let Some((mode, above)) = self.layers.pop() else {
            return;
        };
        if let Some((_, below)) = self.layers.last_mut() {
            for (b, a) in below.iter_mut().zip(above) {
                *b = super::compose::compose(mode, a, *b);
            }
        }
    }

    fn push_transform(&mut self, transform: Transform) {
        self.maps.push(Transform::combine(self.map(), transform));
    }

    fn pop_transform(&mut self) {
        if self.maps.len() > 1 {
            self.maps.pop();
        }
    }
}

fn empty(size: (usize, usize)) -> Vec<Px> {
    vec![[0.0; 4]; size.0 * size.1]
}

fn mapped(t: &Transform, (x, y): (f32, f32)) -> (f32, f32) {
    (t.a * x + t.c * y + t.e, t.b * x + t.d * y + t.f)
}

/// The way back; `None`: the map leaves nothing (a shape scaled to a line).
fn inverse(t: &Transform) -> Option<Transform> {
    let det = t.a * t.d - t.b * t.c;
    if det.is_nan() || det.abs() <= f32::EPSILON {
        return None;
    }
    let (a, b, c, d) = (t.d / det, -t.b / det, -t.c / det, t.a / det);
    let (e, f) = (-(a * t.e + c * t.f), -(b * t.e + d * t.f));
    Some(Transform::new(a, b, c, d, e, f))
}

/// Straight pieces of a curve per 8 pixels of its length.
const PIECES: f32 = 1.0 / 8.0;

/// A shape in pixels, filled by coverage. Parts beside the picture count as they must: what lies
/// left of it covers the row from its start, what lies right of it covers nothing.
struct Path {
    raster: Rasterizer,
    size: (usize, usize),
    map: Transform,
    start: (f32, f32),
    last: (f32, f32),
}

impl Path {
    /// Columns behind the picture that take the right edge of what reaches over it (the rasteriser
    /// adds along the rows: every row has to end with nothing left over).
    const SPARE: usize = 2;

    fn new(size: (usize, usize), map: Transform) -> Path {
        Path {
            raster: Rasterizer::new(size.0 + Self::SPARE, size.1),
            size,
            map,
            start: (0.0, 0.0),
            last: (0.0, 0.0),
        }
    }

    fn coverage(self) -> Vec<f32> {
        let (row, width) = (self.size.0 + Self::SPARE, self.size.0);
        let mut out = vec![0.0; width * self.size.1];
        self.raster.for_each_pixel(|index, alpha| {
            let (x, y) = (index % row, index / row);
            if x < width {
                if let Some(cell) = out.get_mut(y * width + x) {
                    *cell = alpha.clamp(0.0, 1.0);
                }
            }
        });
        out
    }

    /// A line in pixels, bent to the edges where it leaves the picture sideways.
    fn line(&mut self, to: (f32, f32)) {
        let from = std::mem::replace(&mut self.last, to);
        let (least, most) = (0.0, self.size.0 as f32 + 0.5);
        let mut cuts = vec![0.0, 1.0];
        for edge in [least, most] {
            let t = (edge - from.0) / (to.0 - from.0);
            if t > 0.0 && t < 1.0 {
                cuts.push(t);
            }
        }
        cuts.sort_by(f32::total_cmp);
        let at = |t: f32| -> RPoint {
            let (x, y) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            point(x.clamp(least, most), y)
        };
        for pair in cuts.windows(2) {
            self.raster.draw_line(at(pair[0]), at(pair[1]));
        }
    }

    /// The curve through `points` (its control points included) as straight pieces.
    fn curve(&mut self, points: &[(f32, f32)]) {
        let mut all = vec![self.last];
        all.extend(points.iter().map(|p| mapped(&self.map, *p)));
        let long: f32 = all
            .windows(2)
            .map(|p| (p[1].0 - p[0].0).abs() + (p[1].1 - p[0].1).abs())
            .sum();
        let pieces = (long * PIECES).ceil().clamp(2.0, 64.0) as usize;
        for i in 1..=pieces {
            let t = i as f32 / pieces as f32;
            // de Casteljau: between neighbours until one point is left
            let mut left = all.clone();
            while left.len() > 1 {
                let between = |p: &[(f32, f32)]| {
                    let (a, b) = (p[0], p[1]);
                    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
                };
                left = left.windows(2).map(between).collect();
            }
            self.line(left[0]);
        }
    }
}

impl OutlineBuilder for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = mapped(&self.map, (x, y));
        self.last = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.line(mapped(&self.map, (x, y)));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.curve(&[(x1, y1), (x, y)]);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.curve(&[(x1, y1), (x2, y2), (x, y)]);
    }

    fn close(&mut self) {
        self.line(self.start);
    }
}

fn premultiplied(c: RgbaColor) -> Px {
    let a = f32::from(c.alpha) / 255.0;
    let of = |v: u8| f32::from(v) / 255.0 * a;
    [of(c.red), of(c.green), of(c.blue), a]
}

/// What a shape is filled with.
enum Fill {
    Flat(Px),
    Gradient(Gradient),
}

/// The form of a gradient, in the units of the font.
enum Form {
    /// From a point along a direction, whose length is one.
    Line((f32, f32), (f32, f32)),
    /// From a circle to another: centre and radius each.
    Circles((f32, f32, f32), (f32, f32, f32)),
    /// Around a point, from an angle to another in half turns.
    Sweep((f32, f32), (f32, f32)),
}

struct Gradient {
    /// From pixels to the units of the font.
    back: Transform,
    form: Form,
    extend: GradientExtend,
    /// Offsets and colours, sorted.
    stops: Vec<(f32, Px)>,
}

impl Fill {
    fn new(paint: &Paint<'_>, map: Transform) -> Fill {
        const NOTHING: Px = [0.0; 4];
        let stop = |s: ColorStop| (s.stop_offset, premultiplied(s.color));
        let (form, extend, mut stops): (Option<Form>, _, Vec<(f32, Px)>) = match paint {
            Paint::Solid(color) => return Fill::Flat(premultiplied(*color)),
            Paint::LinearGradient(g) => {
                let line = line_of((g.x0, g.y0), (g.x1, g.y1), (g.x2, g.y2));
                (line, g.extend, g.stops(0, &[]).map(stop).collect())
            }
            Paint::RadialGradient(g) => {
                let form = Form::Circles((g.x0, g.y0, g.r0), (g.x1, g.y1, g.r1));
                (Some(form), g.extend, g.stops(0, &[]).map(stop).collect())
            }
            Paint::SweepGradient(g) => {
                let form = Form::Sweep((g.center_x, g.center_y), (g.start_angle, g.end_angle));
                (Some(form), g.extend, g.stops(0, &[]).map(stop).collect())
            }
        };
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        match (inverse(&map), form, stops.is_empty()) {
            (Some(back), Some(form), false) => Fill::Gradient(Gradient {
                back,
                form,
                extend,
                stops,
            }),
            _ => Fill::Flat(NOTHING),
        }
    }

    /// The colour at a point of the picture.
    fn at(&self, pixel: (f32, f32)) -> Px {
        match self {
            Fill::Flat(px) => *px,
            Fill::Gradient(g) => {
                let place = g.form.place(mapped(&g.back, pixel));
                place.map_or([0.0; 4], |t| g.colour(t))
            }
        }
    }
}

/// The line of a gradient from `p0` to `p1` whose colours run at right angles to `p0`–`p2`.
fn line_of(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)) -> Option<Form> {
    let across = (p2.1 - p0.1, p0.0 - p2.0);
    let long = across.0 * across.0 + across.1 * across.1;
    if long.is_nan() || long <= 0.0 {
        return None;
    }
    let k = ((p1.0 - p0.0) * across.0 + (p1.1 - p0.1) * across.1) / long;
    let to = (across.0 * k, across.1 * k);
    (to.0 != 0.0 || to.1 != 0.0).then_some(Form::Line(p0, to))
}

impl Form {
    /// Where on the gradient a point lies (0 its start, 1 its end); `None`: beside it.
    fn place(&self, (x, y): (f32, f32)) -> Option<f32> {
        match *self {
            Form::Line(p0, to) => {
                let long = to.0 * to.0 + to.1 * to.1;
                Some(((x - p0.0) * to.0 + (y - p0.1) * to.1) / long)
            }
            Form::Circles((x0, y0, r0), (x1, y1, r1)) => {
                let (cd, pd) = ((x1 - x0, y1 - y0), (x - x0, y - y0));
                let dr = r1 - r0;
                let a = cd.0 * cd.0 + cd.1 * cd.1 - dr * dr;
                let b = pd.0 * cd.0 + pd.1 * cd.1 + r0 * dr;
                let c = pd.0 * pd.0 + pd.1 * pd.1 - r0 * r0;
                // the outermost circle through the point, if it has a radius
                let real = |t: &f32| r0 + t * dr >= 0.0;
                if a.abs() < 1e-3 {
                    return Some(c / (2.0 * b)).filter(|t| t.is_finite() && real(t));
                }
                let root = (b * b - a * c).sqrt();
                let (one, two) = ((b + root) / a, (b - root) / a);
                let both = [one.max(two), one.min(two)];
                both.into_iter().find(|t| t.is_finite() && real(t))
            }
            Form::Sweep(centre, (from, to)) => {
                let turn = libm::atan2f(y - centre.1, x - centre.0) / std::f32::consts::PI;
                let turn = if turn < 0.0 { turn + 2.0 } else { turn };
                Some((turn - from) / (to - from)).filter(|t| t.is_finite())
            }
        }
    }
}

impl Gradient {
    fn colour(&self, t: f32) -> Px {
        let (Some(first), Some(last)) = (self.stops.first(), self.stops.last()) else {
            return [0.0; 4];
        };
        let span = last.0 - first.0;
        let t = match self.extend {
            GradientExtend::Pad => t,
            _ if span.is_nan() || span <= 0.0 => t,
            GradientExtend::Repeat => first.0 + (t - first.0).rem_euclid(span),
            GradientExtend::Reflect => {
                let u = (t - first.0).rem_euclid(2.0 * span);
                first.0 + if u > span { 2.0 * span - u } else { u }
            }
        };
        if t <= first.0 {
            return first.1;
        }
        let between = self.stops.windows(2).find(|p| t < p[1].0);
        between.map_or(last.1, |p| {
            let k = (t - p[0].0) / (p[1].0 - p[0].0);
            std::array::from_fn(|i| p[0].1[i] + (p[1].1[i] - p[0].1[i]) * k)
        })
    }
}

#[cfg(test)]
#[path = "colour_tests.rs"]
mod tests;
