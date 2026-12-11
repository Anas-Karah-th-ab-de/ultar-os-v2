//! The D-pad of a TV remote on a page (`--dpad`): Up and Down go from link to link while the
//! next one is near, else the page scrolls; a link off the screen is never the focused one.

/// The visible part of a page: where it is scrolled to, the height shown, the largest scroll
/// and one step of the D-pad (pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct View {
    pub(super) scroll: f32,
    pub(super) height: f32,
    pub(super) max: f32,
    pub(super) step: f32,
}

/// Whether the link box `rect` (left, top, width, height) is wholly on the screen.
pub(super) fn visible(rect: (f32, f32, f32, f32), scroll: f32, height: f32) -> bool {
    rect.1 >= scroll && rect.1 + rect.3 <= scroll + height
}

/// Where the D-pad goes on a page whose links have the `(top, height)` of `spans` (in reading
/// order): the next link (`down`) or the previous one when it is on the screen or within one
/// step of it, scrolled into view; otherwise the page scrolls one step, and the focus stays
/// only while its link is still wholly on the screen. Returns the new focus and scroll.
pub(super) fn dpad(
    spans: &[(f32, f32)],
    focus: Option<usize>,
    v: View,
    down: bool,
) -> (Option<usize>, f32) {
    let shown = |i: usize, scroll: f32| {
        spans
            .get(i)
            .is_some_and(|&(top, h)| visible((0.0, top, 0.0, h), scroll, v.height))
    };
    let next = if down {
        match focus {
            Some(i) => Some(i + 1).filter(|n| *n < spans.len()),
            None => spans.iter().position(|&(top, _)| top >= v.scroll),
        }
    } else {
        match focus {
            Some(i) => i.checked_sub(1),
            None => spans
                .iter()
                .rposition(|&(top, h)| top + h <= v.scroll + v.height),
        }
    };
    let near = next.filter(|&n| {
        let (top, h) = spans[n];
        if down {
            top < v.scroll + v.height + v.step
        } else {
            top + h > v.scroll - v.step
        }
    });
    if let Some(n) = near {
        let (top, h) = spans[n];
        let margin = v.step / 2.0;
        let scroll = if top + h > v.scroll + v.height {
            top + h + margin - v.height
        } else if top < v.scroll {
            top - margin
        } else {
            v.scroll
        };
        return (Some(n), scroll.clamp(0.0, v.max));
    }
    let by = if down { v.step } else { -v.step };
    let scroll = (v.scroll + by).clamp(0.0, v.max);
    (focus.filter(|i| shown(*i, scroll)), scroll)
}
