//! The text layout audit (scenario S29 of the UI plan, §3.6 "Layout-Schutz"): while a frame is
//! painted, every text the [`crate::paint::Painter`] draws is noted with the box it was given,
//! the lines it really takes and the clip it was drawn under; opaque fills are noted too. The
//! audit then reports
//!
//! * **cut text** – a line wider than its box or than the visible part of its surface (the clip),
//!   or more lines than the box is high, unless the text was shortened on purpose with "…"
//!   ([`crate::text::Overflow::Ellipsis`]);
//! * **overlapping text** – two texts whose lines share area, unless an opaque fill painted
//!   between them covers the shared part (a menu over a page).
//!
//! It works on what is drawn, not on pixels, so it is exact and fast, and it covers widgets as
//! well as surfaces that paint by hand. Recording is per thread and off unless
//! [`record`] runs; the painter's cost when off is one thread-local flag test per text.

use crate::geom::Rect;
use std::cell::{Cell, RefCell};

/// Distance in points a line may reach past its box or clip (anti-aliasing, rounding).
const TOLERANCE: f32 = 1.0;
/// Share of a line box's height at its top and bottom that is leading, not ink: neighbouring
/// lines may touch there.
const LEADING: f32 = 0.18;
/// Smallest shared area (square points) that counts as an overlap.
const MIN_OVERLAP: f32 = 4.0;

/// One text as it was drawn (logical points of its surface).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnText {
    /// The text (after shaping; ends with "…" when it was shortened on purpose).
    pub text: String,
    /// The box the widget gave it.
    pub area: Rect,
    /// Every line: where it stands and how wide and high it is.
    pub lines: Vec<Rect>,
    /// Shortened with an ellipsis on purpose.
    pub truncated: bool,
    /// The visible part of the surface while it was drawn.
    pub clip: Rect,
    /// Drawing order among texts and fills.
    pub order: usize,
}

/// An opaque fill (a panel, a menu, a dialog) that hides what was drawn before it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cover {
    /// The filled rectangle, cut to the clip.
    pub rect: Rect,
    /// Drawing order among texts and fills.
    pub order: usize,
}

/// Everything noted while [`record`] ran.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recording {
    /// The texts, in drawing order.
    pub texts: Vec<DrawnText>,
    /// The opaque fills, in drawing order.
    pub covers: Vec<Cover>,
}

/// A layout defect found by [`problems`].
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// A text does not fit and is cut without an ellipsis.
    Cut {
        /// The text.
        text: String,
        /// What it needs (width or height, points).
        needs: f32,
        /// What it has (width or height, points).
        has: f32,
    },
    /// Two texts are drawn over each other.
    Overlap {
        /// The text drawn first.
        first: String,
        /// The text drawn over it.
        second: String,
    },
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::Cut { text, needs, has } => {
                write!(f, "text {text:?} cut off: needs {needs:.0}, has {has:.0}")
            }
            Problem::Overlap { first, second } => {
                write!(f, "text {second:?} overlaps {first:?}")
            }
        }
    }
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static NOTES: RefCell<Recording> = RefCell::new(Recording::default());
}

/// Runs `paint` and returns what it drew (texts and opaque fills of every painter of this
/// thread). Nested calls are not supported: the inner one takes the notes.
pub fn record<R>(paint: impl FnOnce() -> R) -> (R, Recording) {
    NOTES.with(|n| n.borrow_mut().texts.clear());
    NOTES.with(|n| n.borrow_mut().covers.clear());
    ON.with(|on| on.set(true));
    let result = paint();
    ON.with(|on| on.set(false));
    let notes = NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()));
    (result, notes)
}

/// `true` while [`record`] runs on this thread.
pub(crate) fn active() -> bool {
    ON.with(Cell::get)
}

fn next_order(notes: &Recording) -> usize {
    notes.texts.len() + notes.covers.len()
}

/// Notes a drawn text (called by the painter).
pub(crate) fn note_text(mut text: DrawnText) {
    NOTES.with(|n| {
        let mut notes = n.borrow_mut();
        text.order = next_order(&notes);
        notes.texts.push(text);
    });
}

/// Notes an opaque fill (called by the painter).
pub(crate) fn note_cover(rect: Rect) {
    if rect.is_empty() {
        return;
    }
    NOTES.with(|n| {
        let mut notes = n.borrow_mut();
        let order = next_order(&notes);
        notes.covers.push(Cover { rect, order });
    });
}

/// The visible part of a line: cut to the clip.
fn visible(line: &Rect, clip: &Rect) -> Rect {
    line.intersect(clip)
}

/// The ink part of a line box: without the leading at top and bottom.
fn ink(line: &Rect) -> Rect {
    let pad = line.h * LEADING;
    Rect::new(line.x, line.y + pad, line.w, (line.h - 2.0 * pad).max(0.0))
}

fn cut(text: &DrawnText) -> Option<Problem> {
    if text.truncated {
        return None;
    }
    let shown = |line: &Rect| !visible(line, &text.clip).is_empty();
    // wider than its box, or than the visible part of the surface
    for line in text.lines.iter().filter(|l| shown(l) && l.w > 0.5) {
        let room_x = text.area.x.max(text.clip.x);
        let room_right = text.area.right().min(text.clip.right());
        if line.x < room_x - TOLERANCE || line.right() > room_right + TOLERANCE {
            return Some(Problem::Cut {
                text: text.text.clone(),
                needs: line.w,
                has: (room_right - room_x).max(0.0),
            });
        }
    }
    // wrapped into more lines than its box is high
    let height: f32 = text.lines.iter().map(|l| l.h).sum();
    let wrapped = text.lines.len() > 1;
    if wrapped && height > text.area.h + TOLERANCE * 2.0 {
        return Some(Problem::Cut {
            text: text.text.clone(),
            needs: height,
            has: text.area.h,
        });
    }
    None
}

fn hidden_between(covers: &[Cover], first: usize, second: usize, shared: &Rect) -> bool {
    covers.iter().any(|c| {
        c.order > first
            && c.order < second
            && c.rect.x <= shared.x + 0.5
            && c.rect.y <= shared.y + 0.5
            && c.rect.right() >= shared.right() - 0.5
            && c.rect.bottom() >= shared.bottom() - 0.5
    })
}

fn overlap(a: &DrawnText, b: &DrawnText, covers: &[Cover]) -> Option<Problem> {
    let same_place = a.text == b.text && a.area == b.area;
    if same_place {
        // the same text drawn again at its place (a repaint), not a second text
        return None;
    }
    for la in a.lines.iter().map(|l| visible(&ink(l), &a.clip)) {
        for lb in b.lines.iter().map(|l| visible(&ink(l), &b.clip)) {
            let shared = la.intersect(&lb);
            if shared.w * shared.h >= MIN_OVERLAP
                && !hidden_between(covers, a.order, b.order, &shared)
            {
                return Some(Problem::Overlap {
                    first: a.text.clone(),
                    second: b.text.clone(),
                });
            }
        }
    }
    None
}

/// The layout defects of a recording: cut texts first, then overlapping pairs.
pub fn problems(recording: &Recording) -> Vec<Problem> {
    let texts: Vec<&DrawnText> = recording
        .texts
        .iter()
        .filter(|t| !t.text.trim().is_empty())
        .collect();
    let mut out: Vec<Problem> = texts.iter().filter_map(|t| cut(t)).collect();
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i + 1..] {
            if let Some(problem) = overlap(a, b, &recording.covers) {
                out.push(problem);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str, area: Rect, lines: &[Rect], order: usize) -> DrawnText {
        DrawnText {
            text: s.into(),
            area,
            lines: lines.to_vec(),
            truncated: false,
            clip: Rect::new(0.0, 0.0, 400.0, 300.0),
            order,
        }
    }

    #[test]
    fn a_line_wider_than_its_box_is_cut_unless_it_ends_with_an_ellipsis() {
        let area = Rect::new(10.0, 10.0, 50.0, 20.0);
        let fits = text("ok", area, &[Rect::new(10.0, 10.0, 49.0, 20.0)], 0);
        let wide = text("long", area, &[Rect::new(10.0, 10.0, 80.0, 20.0)], 1);
        let rec = Recording {
            texts: vec![fits, wide.clone()],
            covers: vec![],
        };
        let found = problems(&rec);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(matches!(&found[0], Problem::Cut { text, .. } if text == "long"));
        assert!(matches!(&found[1], Problem::Overlap { .. }));
        let shortened = DrawnText {
            truncated: true,
            ..wide
        };
        assert_eq!(cut(&shortened), None);
    }

    #[test]
    fn the_clip_cuts_at_the_sides_but_scrolling_out_of_view_is_not_a_cut() {
        let mut t = text(
            "x",
            Rect::new(0.0, 0.0, 300.0, 20.0),
            &[Rect::new(0.0, 0.0, 300.0, 20.0)],
            0,
        );
        t.clip = Rect::new(0.0, 0.0, 200.0, 300.0);
        assert!(cut(&t).is_some(), "cut by the side of the surface");
        t.clip = Rect::new(0.0, 100.0, 400.0, 100.0);
        assert_eq!(cut(&t), None, "out of view vertically: scrolled");
    }

    #[test]
    fn too_many_lines_for_the_box_are_cut() {
        let area = Rect::new(0.0, 0.0, 100.0, 20.0);
        let two = [
            Rect::new(0.0, -10.0, 90.0, 20.0),
            Rect::new(0.0, 10.0, 90.0, 20.0),
        ];
        assert!(cut(&text("a b", area, &two, 0)).is_some());
        let tall = Rect::new(0.0, 0.0, 100.0, 40.0);
        assert_eq!(cut(&text("a b", tall, &two, 0)), None);
    }

    #[test]
    fn overlaps_count_unless_a_fill_hides_the_first_text() {
        let a = text(
            "a",
            Rect::new(0.0, 0.0, 100.0, 20.0),
            &[Rect::new(0.0, 0.0, 100.0, 20.0)],
            0,
        );
        let b = text(
            "b",
            Rect::new(50.0, 5.0, 100.0, 20.0),
            &[Rect::new(50.0, 5.0, 100.0, 20.0)],
            2,
        );
        let below = text(
            "c",
            Rect::new(0.0, 18.0, 100.0, 20.0),
            &[Rect::new(0.0, 18.0, 100.0, 20.0)],
            3,
        );
        let rec = Recording {
            texts: vec![a.clone(), b.clone()],
            covers: vec![],
        };
        assert_eq!(problems(&rec).len(), 1);
        let menu = Cover {
            rect: Rect::new(40.0, 0.0, 200.0, 100.0),
            order: 1,
        };
        let hidden = Recording {
            texts: vec![a.clone(), b],
            covers: vec![menu],
        };
        assert!(
            problems(&hidden).is_empty(),
            "the menu covers the page text"
        );
        // lines that only touch in their leading do not overlap
        let stacked = Recording {
            texts: vec![a.clone(), below],
            covers: vec![],
        };
        assert!(problems(&stacked).is_empty());
        // the same text repainted at its place is no overlap
        let again = Recording {
            texts: vec![a.clone(), DrawnText { order: 5, ..a }],
            covers: vec![],
        };
        assert!(problems(&again).is_empty());
    }

    #[test]
    fn recording_is_off_outside_record() {
        assert!(!active());
        let ((), rec) = record(|| {
            assert!(active());
            note_cover(Rect::new(0.0, 0.0, 10.0, 10.0));
            note_text(text("t", Rect::new(0.0, 0.0, 9.0, 9.0), &[], 0));
        });
        assert!(!active());
        assert_eq!((rec.covers.len(), rec.texts.len()), (1, 1));
        assert_eq!(rec.texts[0].order, 1);
        assert_eq!(
            Problem::Cut {
                text: "x".into(),
                needs: 9.0,
                has: 4.0
            }
            .to_string(),
            "text \"x\" cut off: needs 9, has 4"
        );
    }
}
