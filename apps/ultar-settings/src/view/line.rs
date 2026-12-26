//! A line of a card whose words go on where they do not fit. A [`ultar_ui::widgets::Row`] shows one
//! line of its label and cuts the rest; here the label is the message itself: how things stand, what
//! was found.

use super::{muted, shell, spec, Cx};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{BarEdge, Card, Icon, Label, Text};

/// Adds the line with its words and the sign before them; what stands at its end is the caller's.
pub(crate) fn line(
    cx: &mut Cx<'_>,
    card: NodeId,
    icon: Option<IconId>,
    (label, sub): (Label, Option<Label>),
    last: bool,
) -> Result<NodeId, UiError> {
    // as high as a row: with one line of words it is the control that counts, with two the words
    let block = match sub.is_some() || shell::compact(cx.ui) {
        true => Space::S8,
        false => Space::S12,
    };
    let flex = Flex::row()
        .gap(Space::S16)
        .padding(Padding::symmetric(Space::S16, block))
        .cross(CrossAlign::Center);
    let row = match last {
        true => cx.ui.add(card, flex)?,
        false => cx.ui.add(card, Card::rule(BarEdge::Bottom).flex(flex))?,
    };
    if let Some(icon) = icon {
        cx.ui
            .add(row, Icon::new(icon).color(ColorRole::TextMuted))?;
    }
    let texts = cx.ui.add_sized(row, Flex::column(), Sizing::grow(1))?;
    cx.ui.add(texts, Text::new(label).spec(spec::label()))?;
    if let Some(sub) = sub {
        muted(cx.ui, texts, sub)?;
    }
    Ok(row)
}
