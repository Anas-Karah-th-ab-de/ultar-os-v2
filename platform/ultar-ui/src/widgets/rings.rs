//! Things in rings around the helper, the nearest innermost (board HelperMemoryRings): one dot
//! each. How much lies where is seen at a glance; what each ring holds and its exact number
//! stand beside the picture in words.

use super::Label;
use crate::geom::{Point, Rect, Size};
use crate::icon::{IconId, QuarterTurns};
use crate::paint::Painter;
use crate::tokens::{size, ColorRole, Radius, Space};
use crate::widgets::Tone;
use std::f32::consts::TAU;
use ultar_i18n::Direction;

/// One ring: how many things stand on it, and the tone of their dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ring {
    /// How many.
    pub dots: usize,
    /// The tone.
    pub tone: Tone,
}

/// A picture of rings.
#[derive(Debug, Clone, PartialEq)]
pub struct Rings {
    /// Accessible name (what is shown).
    pub name: Label,
    /// What it says now, as a sentence for a screen reader.
    pub value: Label,
    /// From the innermost to the outermost.
    pub rings: Vec<Ring>,
    /// The ring that is looked at: the dots of the others step back.
    pub chosen: Option<usize>,
}

const EDGE: f32 = 5.0 * Space::S48.points();
const DOT: f32 = Space::S8.points();
/// The least way from the middle of one dot to the next.
const APART: f32 = Space::S12.points();
/// Each ring begins a little further round than the one inside it, so the first dots never
/// stand in one line.
const TURN: f32 = 0.38;

/// Where `count` things stand on a ring: evenly apart, the first at the `turn`th part of the way
/// round from the top, on in reading direction. More than fit are not drawn.
fn places(count: usize, radius: f32, turn: f32, direction: Direction) -> Vec<Point> {
    let room = (TAU * radius / APART).floor().max(1.0) as usize;
    let shown = count.min(room);
    let place = |i: usize| {
        let angle = TAU * (turn + i as f32 / shown as f32);
        let along = match direction {
            Direction::Ltr => angle.sin(),
            Direction::Rtl => -angle.sin(),
        };
        Point::new(radius * along, -radius * angle.cos())
    };
    (0..shown).map(place).collect()
}

/// The square around `center` that reaches `half` to each side.
fn around(center: Point, half: f32) -> Rect {
    Rect::new(center.x - half, center.y - half, 2.0 * half, 2.0 * half)
}

impl Rings {
    /// The picture of `rings`, the innermost first; `value` says it in words.
    pub fn new(name: Label, rings: Vec<Ring>, value: Label) -> Rings {
        Rings {
            name,
            value,
            rings,
            chosen: None,
        }
    }

    /// The same picture with one ring looked at.
    pub fn chosen(mut self, ring: Option<usize>) -> Rings {
        self.chosen = ring;
        self
    }

    pub(crate) fn measure(&self, avail: f32) -> Size {
        let edge = EDGE.min(avail);
        Size::new(edge, edge)
    }

    pub(crate) fn paint(&self, p: &mut Painter<'_>, rect: Rect) {
        let half = rect.w.min(rect.h) / 2.0;
        let center = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let direction = p.env().direction;
        let sign = p.color(ColorRole::AccentText);
        let place = around(center, size::ICON / 2.0);
        p.icon(IconId::Spark, place, size::ICON, QuarterTurns::None, sign);
        for (i, ring) in self.rings.iter().enumerate() {
            let radius = (half - DOT / 2.0) * (i + 1) as f32 / self.rings.len() as f32;
            let (tone, quiet) = (p.color(ring.tone.role()), p.color(ColorRole::ControlBorder));
            let (width, line, color) = match self.chosen {
                None => (p.hairline(), quiet, tone),
                Some(chosen) if chosen == i => (size::STROKE, tone, tone),
                Some(_) => (p.hairline(), quiet, quiet),
            };
            p.stroke(around(center, radius), Some(Radius::Round), width, line);
            for at in places(ring.dots, radius, TURN * i as f32, direction) {
                let at = Point::new(center.x + at.x, center.y + at.y);
                p.fill(around(at, DOT / 2.0), Some(Radius::Round), color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_things_stand_evenly_on_their_ring_and_never_on_each_other() {
        for count in [1, 2, 7, 400] {
            let at = places(count, 60.0, 0.1, Direction::Ltr);
            assert!(!at.is_empty() && at.len() <= count);
            for (i, a) in at.iter().enumerate() {
                assert!((a.x.hypot(a.y) - 60.0).abs() < 0.01, "on the ring");
                let next = at[(i + 1) % at.len()];
                let way = (a.x - next.x).hypot(a.y - next.y);
                assert!(at.len() == 1 || way > DOT, "{count}: {way}");
            }
        }
        assert!(places(0, 60.0, 0.0, Direction::Ltr).is_empty());
        // the first stands at the top, the next on in reading direction
        for (direction, side) in [(Direction::Ltr, 1.0), (Direction::Rtl, -1.0)] {
            let at = places(4, 10.0, 0.0, direction);
            assert!(at[0].x.abs() < 0.01 && (at[0].y + 10.0).abs() < 0.01);
            assert!((at[1].x - side * 10.0).abs() < 0.01);
        }
    }
}
