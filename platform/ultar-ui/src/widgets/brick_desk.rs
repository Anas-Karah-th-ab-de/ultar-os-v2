//! The bricks of the desktop background: the shortcut (`BrickKind::DeskIcon`) – the app's
//! tile above its name, the whole cell operated, hover fills it quietly, the selected one
//! keeps the fill and gets the accent edge – and the history chart of the system display
//! (`BrickKind::Meter`).

use super::style::Visual;
use super::{Label, MeasureCx, PaintCx};
use crate::geom::{Point, Rect, Size};
use crate::icon::IconId;
use crate::paint::{Painter, TextSpec};
use crate::text::{Overflow, TextAlign};
use crate::tokens::{size, ColorRole, Radius, Space, TypeSize};

/// Lines of the name below the tile.
const NAME_LINES: u8 = 2;
/// The name wraps and ends with "…" where it does not fit (its tooltip shows it whole).
const NAME: TextSpec = TextSpec::new(TypeSize::S13).overflow(Overflow::Lines(NAME_LINES));

/// How much the ground of a name covers of the picture under it (`Ui::set_background_picture`).
const NAME_GROUND: f32 = 0.8;

/// The cell around a tile of `side`: room for the name beside the tile and two lines of it
/// below.
pub(super) fn measure(cx: &mut MeasureCx<'_>, side: u16) -> Size {
    let line = cx.text_size(&Label::data("Ag"), NAME, None).h;
    let side = f32::from(side);
    let w = side + 2.0 * Space::S24.points();
    let name = f32::from(NAME_LINES) * line;
    let h = Space::S8.points() + side + Space::S8.points() + name + Space::S8.points();
    Size::new(w, h)
}

/// Paints the cell: the fill and edge of its state, the tile with the icon at half its
/// edge, the name centred below.
pub(super) fn paint(
    p: &mut Painter<'_>,
    cx: &PaintCx<'_>,
    rect: Rect,
    v: &Visual,
    (name, icon, side, selected): (&Label, IconId, u16, bool),
) {
    let fill = if v.pressed {
        Some(ColorRole::Line)
    } else if selected || v.hovered {
        Some(ColorRole::Hover)
    } else {
        None
    };
    if let Some(role) = fill {
        let bg = p.color(role);
        p.fill(rect, Some(Radius::Control), bg);
    }
    if selected {
        let edge = p.color(ColorRole::Accent);
        p.stroke(rect, Some(Radius::Control), p.hairline(), edge);
    }
    let side = f32::from(side);
    let top = rect.y + Space::S8.points();
    let tile = Rect::new(rect.x + (rect.w - side) / 2.0, top, side, side);
    super::app_symbol::paint(p, tile, icon);
    let fg = p.color(ColorRole::Text);
    let below_top = tile.bottom() + Space::S8.points();
    let width = rect.w - Space::S8.points();
    let text = name.resolve(cx.tr);
    let lines = p.layout(&text, NAME, Some(width));
    // one line stands as close to the tile as the first of two
    let height = lines.height / p.env().scale;
    let below = Rect::new(rect.x + Space::S4.points(), below_top, width, height);
    if cx.on_picture && fill.is_none() {
        // whatever the person's picture shows there: the name is readable
        let around = (lines.width / p.env().scale + Space::S8.points()).min(width);
        let x = below.x + (below.w - around) / 2.0;
        let ground = p.color(ColorRole::Surface).with_alpha(NAME_GROUND);
        p.fill(
            Rect::new(x, below.y, around, height),
            Some(Radius::Control),
            ground,
        );
    }
    p.text(&lines, below, TextAlign::Center, fg);
}

/// Paints a history chart: a base line, one bar per sample (the newest in full strength,
/// the older ones lighter) and the second series as a line over them.
pub(super) fn meter(p: &mut Painter<'_>, rect: Rect, values: &[u8], second: &[u8]) {
    let base = p.color(ColorRole::Line);
    p.fill(
        Rect::new(rect.x, rect.bottom() - size::BORDER, rect.w, size::BORDER),
        None,
        base,
    );
    let n = values.len().max(second.len());
    if n == 0 || rect.w <= 0.0 {
        return;
    }
    let step = rect.w / n as f32;
    let gap = if step > 3.0 * size::BORDER {
        size::BORDER
    } else {
        0.0
    };
    let accent = p.color(ColorRole::Accent);
    let height = |v: u8| rect.h * f32::from(v.min(100)) / 100.0;
    for (i, v) in values.iter().enumerate() {
        let h = height(*v);
        let x = rect.x + i as f32 * step;
        let strength = if i + 1 == values.len() { 1.0 } else { 0.7 };
        let bar = Rect::new(x, rect.bottom() - h, (step - gap).max(size::BORDER), h);
        p.fill(bar, None, accent.with_alpha(strength));
    }
    let line = p.color(ColorRole::Info);
    let point =
        |i: usize, v: u8| Point::new(rect.x + (i as f32 + 0.5) * step, rect.bottom() - height(v));
    for (i, pair) in second.windows(2).enumerate() {
        p.line(point(i, pair[0]), point(i + 1, pair[1]), size::STROKE, line);
    }
}
