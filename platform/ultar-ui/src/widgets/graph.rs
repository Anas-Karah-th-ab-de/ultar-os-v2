//! A history graph: what a value was over the last readings, the newest at the end of the
//! line (in Arabic at the left). One row of readings rises from the ground line; with a second
//! row the ground line lies in the middle and the second row goes down from it – the side tells
//! them apart, not only the colour.

use super::{Label, MeasureCx, PaintCx};
use crate::geom::{Point, Rect, Size};
use crate::paint::{PaintEnv, Painter, TextSpec};
use crate::text::TextAlign;
use crate::tokens::{size, state, ColorRole, Radius, Space, TypeSize};
use ultar_i18n::Direction;

/// The readings of one row, the oldest first: 0..=1 of the scale, `None` where nothing was
/// measured (the line has a gap there).
pub type Readings = Vec<Option<f32>>;

/// A history graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Graph {
    /// Accessible name (what is shown).
    pub name: Label,
    /// What it says now, as a sentence for a screen reader.
    pub value: Label,
    /// The row above the ground line.
    pub upper: Readings,
    /// The row below it.
    pub lower: Option<Readings>,
    /// How many readings fill the width (at least two); fewer leave its start empty.
    pub room: usize,
    /// The largest value of the scale, written over the lines; `None`: it needs no saying.
    pub top: Option<Label>,
}

const HEIGHT: f32 = Space::S48.points() + Space::S24.points();
const NATURAL_W: f32 = 4.0 * Space::S48.points();
/// How much of the row's colour the area between its line and the ground line has.
const AREA: f32 = state::PRESSED_OVERLAY;
/// Hairlines divide the height into this many parts.
const PARTS: u8 = 4;

/// A reading clamped to 0..=1; anything that is not a number counts as not measured.
fn reading(value: Option<f32>) -> Option<f32> {
    value.filter(|v| !v.is_nan()).map(|v| v.clamp(0.0, 1.0))
}

/// Where a row stands in the plot.
struct Plane {
    rect: Rect,
    /// The ground line, and how far a full reading goes from it (negative: up).
    ground: f32,
    reach: f32,
    direction: Direction,
    room: usize,
}

impl Plane {
    /// The point of reading `value` in place `slot` (0: the start of the width).
    fn point(&self, slot: usize, value: f32) -> Point {
        let along = self.rect.w * slot as f32 / (self.room - 1) as f32;
        let x = match self.direction {
            Direction::Ltr => self.rect.x + along,
            Direction::Rtl => self.rect.right() - along,
        };
        Point::new(x, self.ground + self.reach * value)
    }

    /// The row's points, one list for each stretch without a gap.
    fn stretches(&self, row: &[Option<f32>]) -> Vec<Vec<Point>> {
        let shown = &row[row.len().saturating_sub(self.room)..];
        let first = self.room - shown.len();
        let mut out: Vec<Vec<Point>> = vec![Vec::new()];
        for (i, value) in shown.iter().enumerate() {
            match (reading(*value), out.last_mut()) {
                (Some(v), Some(stretch)) => stretch.push(self.point(first + i, v)),
                (None, Some(stretch)) if !stretch.is_empty() => out.push(Vec::new()),
                _ => {}
            }
        }
        out.retain(|stretch| !stretch.is_empty());
        out
    }
}

/// The height of the line through `points` at `x`; they run one way along the width.
fn height_at(points: &[Point], x: f32) -> Option<f32> {
    points.windows(2).find_map(|pair| {
        let (a, b) = (pair[0], pair[1]);
        let (low, high) = (a.x.min(b.x), a.x.max(b.x));
        let along = if b.x == a.x {
            0.0
        } else {
            (x - a.x) / (b.x - a.x)
        };
        (low..=high)
            .contains(&x)
            .then_some(a.y + (b.y - a.y) * along)
    })
}

impl Graph {
    /// An empty graph with room for `room` readings.
    pub fn new(name: Label, room: usize) -> Graph {
        Graph {
            name,
            value: Label::data(""),
            upper: Vec::new(),
            lower: None,
            room: room.max(2),
            top: None,
        }
    }

    /// The same graph showing `upper` and saying `value`.
    pub fn readings(mut self, upper: Readings, value: Label) -> Graph {
        self.upper = upper;
        self.value = value;
        self
    }

    /// The same graph with a second row below the ground line.
    pub fn lower(mut self, lower: Readings) -> Graph {
        self.lower = Some(lower);
        self
    }

    /// The same graph with the largest value of its scale written over the lines.
    pub fn top(mut self, top: Label) -> Graph {
        self.top = Some(top);
        self
    }

    /// Height of the line that says the end of the scale.
    fn head(&self, env: &PaintEnv) -> f32 {
        let line = super::list::line_box(env, TypeSize::S13);
        self.top.as_ref().map_or(0.0, |_| line)
    }

    pub(crate) fn measure(&self, cx: &mut MeasureCx<'_>, avail: f32) -> Size {
        Size::new(NATURAL_W.min(avail), HEIGHT + self.head(cx.env))
    }

    fn paint_row(p: &mut Painter<'_>, plane: &Plane, row: &[Option<f32>], role: ColorRole) {
        let color = p.color(role);
        let step = 1.0 / p.env().scale;
        for points in plane.stretches(row) {
            let ends = (points[0], points[points.len() - 1]);
            let (from, to) = (ends.0.x.min(ends.1.x), ends.0.x.max(ends.1.x));
            let mut x = from;
            while x < to {
                if let Some(y) = height_at(&points, x + step / 2.0) {
                    let (above, below) = (y.min(plane.ground), y.max(plane.ground));
                    let column = Rect::new(x, above, step, below - above);
                    p.fill(column, None, color.with_alpha(AREA));
                }
                x += step;
            }
            // (one reading alone is a dot)
            let lone = [points[0], points[0]];
            let pairs = if points.len() > 1 {
                &points[..]
            } else {
                &lone[..]
            };
            for pair in pairs.windows(2) {
                p.line(pair[0], pair[1], size::STROKE, color);
            }
        }
    }

    /// The ground with the end of the scale and the hairlines; returns the plot, with room for
    /// a line at its edge.
    fn paint_ground(&self, p: &mut Painter<'_>, rect: Rect, cx: &PaintCx<'_>) -> Rect {
        let (ground, line) = (p.color(ColorRole::Ground), p.color(ColorRole::Line));
        let hairline = p.hairline();
        p.fill(rect, Some(Radius::Control), ground);
        p.stroke(rect, Some(Radius::Control), hairline, line);
        let (inset, head) = (Space::S4.points(), self.head(p.env()));
        let (w, h) = (rect.w - 2.0 * inset, rect.h - 2.0 * inset - head);
        let plot = Rect::new(rect.x + inset, rect.y + inset + head, w, h);
        if let Some(top) = &self.top {
            let text = top.resolve(cx.tr);
            let layout = p.layout(&text, TextSpec::new(TypeSize::S13), Some(w));
            let muted = p.color(ColorRole::TextMuted);
            let said = Rect::new(plot.x, rect.y + inset, w, head);
            p.text(&layout, said, TextAlign::Start, muted);
        }
        for part in 1..PARTS {
            let y = plot.y + plot.h * f32::from(part) / f32::from(PARTS);
            p.fill(Rect::new(plot.x, y, plot.w, hairline), None, line);
        }
        plot
    }

    pub(crate) fn paint(&self, p: &mut Painter<'_>, rect: Rect, cx: &PaintCx<'_>) {
        let rect = self.paint_ground(p, rect, cx);
        let saved = p.clip(rect);
        let height = if self.lower.is_some() {
            rect.h / 2.0
        } else {
            rect.h
        };
        let mut plane = Plane {
            rect,
            ground: rect.y + height,
            reach: -height,
            direction: p.env().direction,
            room: self.room.max(2),
        };
        Self::paint_row(p, &plane, &self.upper, ColorRole::AccentText);
        if let Some(lower) = &self.lower {
            plane.reach = height;
            Self::paint_row(p, &plane, lower, ColorRole::Info);
        }
        p.restore_clip(saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(direction: Direction) -> Plane {
        Plane {
            rect: Rect::new(10.0, 0.0, 100.0, 50.0),
            ground: 50.0,
            reach: -50.0,
            direction,
            room: 5,
        }
    }

    #[test]
    fn the_newest_reading_stands_at_the_end_and_a_gap_breaks_the_line() {
        let row = [Some(0.0), None, Some(1.0)];
        let points = plane(Direction::Ltr).stretches(&row);
        let (first, last) = (Point::new(60.0, 50.0), Point::new(110.0, 0.0));
        assert_eq!(points, [vec![first], vec![last]]);
        // in Arabic the end is at the left
        let points = plane(Direction::Rtl).stretches(&row);
        assert_eq!(points, [vec![first], vec![Point::new(10.0, 0.0)]]);
        // more readings than room: the oldest are left out
        let points = plane(Direction::Ltr).stretches(&[Some(1.0); 9]);
        assert_eq!(points[0].len(), 5);
        assert_eq!(points[0][0], Point::new(10.0, 0.0));
    }

    #[test]
    fn readings_are_clamped_and_the_area_follows_the_line_both_ways() {
        assert_eq!(reading(Some(7.0)), Some(1.0));
        assert_eq!(reading(Some(-1.0)), Some(0.0));
        assert_eq!(reading(Some(f32::NAN)), None);
        for direction in [Direction::Ltr, Direction::Rtl] {
            let points = &plane(direction).stretches(&[Some(0.0), Some(1.0)])[0];
            let middle = (points[0].x + points[1].x) / 2.0;
            assert_eq!(height_at(points, middle), Some(25.0));
            assert_eq!(height_at(points, points[1].x), Some(0.0));
            assert_eq!(height_at(points, 260.0), None);
        }
    }
}
