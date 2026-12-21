//! A menu item as a row of command buttons ([`MenuItem::row`]; boards: the zoom row of the
//! browser menu). Geometry, hit testing and drawing of its buttons; the buttons sit at the
//! end edge of the row, in reading order.

use super::menu::{MenuPanel, ROW_PAD, SLOT_GAP};
use super::style;
use super::{MeasureCx, Menu, MenuItem, PaintCx, MAX_ROW_PARTS};
use crate::geom::{Point, Rect};
use crate::paint::Painter;
use crate::text::TextAlign;
use crate::tokens::{state, ColorRole, Radius, Space};
use ultar_i18n::Direction;

/// Space between two buttons of a row.
const PART_GAP: Space = Space::S8;
/// Space inside a text button at start and end.
const PART_PAD: Space = Space::S8;

/// A row holds at most [`MAX_ROW_PARTS`] buttons, and a button is a plain command (no
/// submenu, no row of its own); an item with a row opens no submenu.
pub(super) fn row_within_limits(item: &MenuItem) -> bool {
    item.row.len() <= MAX_ROW_PARTS
        && (item.row.is_empty() || item.submenu.is_none())
        && item
            .row
            .iter()
            .all(|part| part.submenu.is_none() && part.row.is_empty())
}

/// The width of each button of each item: a sign that fits a square is a square of the
/// row's height, a longer text its width plus padding.
pub(super) fn measure_parts(menu: &Menu, cx: &mut MeasureCx<'_>) -> Vec<Vec<f32>> {
    let square = cx.mode.min_target();
    menu.items
        .iter()
        .map(|item| {
            let widths = item.row.iter().map(|part| {
                let text = cx.text_size(shown(part), style::CONTROL_TEXT, None).w;
                (text + 2.0 * PART_PAD.points()).max(square)
            });
            widths.collect()
        })
        .collect()
}

/// What a button of a row shows: its sign, else its label.
fn shown(part: &MenuItem) -> &super::Label {
    part.sign.as_ref().unwrap_or(&part.label)
}

/// Width of all buttons of a row, with the gaps between them.
fn total(parts: &[f32]) -> f32 {
    let gaps = parts.len().saturating_sub(1) as f32 * PART_GAP.points();
    parts.iter().sum::<f32>() + gaps
}

/// How much wider than its widest label (`labels`) the menu must be for its rows of
/// buttons: the row's own label, a gap and the buttons.
pub(super) fn widest_row(
    items: &[MenuItem],
    parts: &[Vec<f32>],
    cx: &mut MeasureCx<'_>,
    labels: f32,
) -> f32 {
    let mut extra = 0.0f32;
    for (item, widths) in items.iter().zip(parts) {
        if widths.is_empty() {
            continue;
        }
        let label = cx.text_size(&item.label, style::CONTROL_TEXT, None).w;
        let need = label + SLOT_GAP.points() + total(widths);
        extra = extra.max(need - labels);
    }
    extra
}

/// The rectangles of the buttons of the row `row` (reading order), at its end edge.
fn part_rects(row: Rect, parts: &[f32], direction: Direction) -> Vec<Rect> {
    let inner = style::inset_inline(row, ROW_PAD);
    let mut x = 0.0f32;
    let start = inner.w - total(parts);
    parts
        .iter()
        .map(|w| {
            let at = start + x;
            x += w + PART_GAP.points();
            let left = if direction.is_rtl() {
                inner.right() - at - w
            } else {
                inner.x + at
            };
            Rect::new(left, row.y, *w, row.h)
        })
        .collect()
}

impl MenuPanel {
    /// The button of item `index`'s row under `pos` (`None` beside them, or for an item
    /// without a row).
    pub(crate) fn part_at(&self, index: usize, pos: Point, direction: Direction) -> Option<usize> {
        let row = self.row(index)?;
        let parts = self.parts.get(index)?;
        part_rects(row, parts, direction)
            .iter()
            .position(|r| r.contains(pos))
    }

    /// The rectangle of button `part` of item `index`'s row.
    pub(crate) fn part_rect(
        &self,
        index: usize,
        part: usize,
        direction: Direction,
    ) -> Option<Rect> {
        let row = self.row(index)?;
        let parts = self.parts.get(index)?;
        part_rects(row, parts, direction).get(part).copied()
    }
}

impl Menu {
    /// The next enabled button of item `index`'s row from `from` in reading order
    /// (`forward`) or against it; `None` past the ends.
    pub(crate) fn step_part(
        &self,
        index: usize,
        from: Option<usize>,
        forward: bool,
    ) -> Option<usize> {
        let row = &self.items.get(index)?.row;
        let mut at = from;
        loop {
            let next = match (at, forward) {
                (None, true) => 0,
                (None, false) => row.len().checked_sub(1)?,
                (Some(i), true) => i + 1,
                (Some(i), false) => i.checked_sub(1)?,
            };
            let part = row.get(next)?;
            if !part.disabled {
                return Some(next);
            }
            at = Some(next);
        }
    }
}

/// Draws the buttons of `item`'s row; `part` is the one under the pointer or the keys.
/// Returns the width they take at the end of the row.
pub(super) fn paint_parts(
    p: &mut Painter<'_>,
    cx: &PaintCx<'_>,
    item: &MenuItem,
    (row, parts, part): (Rect, &[f32], Option<usize>),
) -> f32 {
    let direction = p.env().direction;
    let square = row.h;
    for (index, (button, rect)) in item
        .row
        .iter()
        .zip(part_rects(row, parts, direction))
        .enumerate()
    {
        let dim = button.disabled || item.disabled;
        let previous = p.set_opacity([1.0, state::DISABLED_OPACITY][usize::from(dim)]);
        if part == Some(index) && !button.disabled {
            let hover = p.color(ColorRole::Hover);
            p.fill(rect, Some(Radius::Control), hover);
        }
        if rect.w <= square {
            let (width, line) = (p.hairline(), p.color(ColorRole::ControlBorder));
            p.stroke(rect, Some(Radius::Control), width, line);
        }
        let color = p.color(ColorRole::Text);
        let spec = style::CONTROL_TEXT;
        style::draw_label(p, cx, shown(button), spec, rect, TextAlign::Center, color);
        p.set_opacity(previous);
    }
    total(parts) + SLOT_GAP.points()
}
