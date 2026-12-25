//! A list in a floating card that is as high as its rows: a few stand there whole, many scroll.

use super::View;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Label, List, Scroll};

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
