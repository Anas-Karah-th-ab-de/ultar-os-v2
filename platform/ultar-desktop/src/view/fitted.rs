//! A list in a floating card that is as high as its rows: a few stand there whole, many scroll.

use super::geometry::{SHEET_BOTTOM, SHEET_END};
use super::View;
use ultar_ui::geom::Size;
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::{size, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Label, List, Scroll, Widget};

/// Adds the list `name` to `card`, at most `most` points high; `fill` adds its rows.
pub fn list(
    view: &mut View,
    card: NodeId,
    (name, most): (Label, f32),
    fill: impl FnOnce(&mut View, NodeId) -> Result<(), UiError>,
) -> Result<(), UiError> {
    let high = |points| Sizing::AUTO.with_height(points);
    let scroll = view.ui.add_sized(card, Scroll::new(), high(most))?;
    let list = view.ui.add(scroll, List::new().name(name))?;
    fill(view, list)?;
    view.ui.layout();
    let rows = view.ui.rect(list).map_or(most, |r| r.h);
    view.ui.set_sizing(scroll, high(rows.min(most)))
}

/// The part of a column in a sheet of the bar that gives way: it scrolls where the sheet would
/// leave the screen otherwise ([`fit`]).
pub struct Part {
    column: NodeId,
    scroll: NodeId,
    /// What scrolls: the caller adds to it.
    pub content: NodeId,
}

/// Adds `content` to `column` as the part that gives way.
pub fn part(
    view: &mut View,
    column: NodeId,
    content: impl Into<Widget>,
) -> Result<Part, UiError> {
    let scroll = view.ui.add(column, Scroll::new())?;
    let content = view.ui.add(scroll, content)?;
    Ok(Part {
        column,
        scroll,
        content,
    })
}

/// How high a card above the bar of `screen` may be ([`super::card_sheet`]).
pub fn room(screen: Size) -> f32 {
    screen.h - SHEET_BOTTOM - SHEET_END.points()
}

/// Makes each part lower by what its column is too high for `screen`, once everything is in `card`
/// (what stands beside a column decides how its lines break).
pub fn fit<const N: usize>(
    view: &mut View,
    (card, screen): (NodeId, Size),
    parts: [Option<Part>; N],
) -> Result<(), UiError> {
    // (the card stands at the top until it has its place: `card_sheet`)
    view.ui.layout();
    for part in parts.into_iter().flatten() {
        let bottom = view.ui.rect(part.column).map_or(0.0, |r| r.bottom());
        let inside = part.column != card;
        let edge = if inside { Space::S16.points() } else { 0.0 };
        // a rectangle tells whole points, the column may end up to one lower
        let over = bottom + 1.0 + edge - room(screen);
        let whole = view.ui.rect(part.content).map_or(0.0, |r| r.h);
        if over > 0.0 {
            let height = (whole - over).max(size::ROW_MIN);
            let height = Sizing::AUTO.with_height(height);
            view.ui.set_sizing(part.scroll, height)?;
        }
    }
    Ok(())
}
