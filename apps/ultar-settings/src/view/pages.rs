//! What the pages below an area share ([`crate::update`] `pages`): the head with the back
//! button, and the row on the area's page that leads to one.

use super::{k, muted, section, shell, spec, Cx};
use crate::action::Act;
use crate::state::SubPage;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::{size, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{IconButton, Label, Row, Text};

/// The head of such a page: back, its title and one line about it.
pub(crate) fn head(
    cx: &mut Cx<'_>,
    content: NodeId,
    title: Label,
    sub: Label,
) -> Result<(), UiError> {
    let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let row = cx.ui.add(content, row)?;
    let back = IconButton::new(IconId::Back, k("app.settings.page.back"));
    let sizing = if shell::compact(cx.ui) {
        let touch = size::TARGET_TOUCH_MIN;
        Sizing::width(touch).with_height(touch)
    } else {
        Sizing::AUTO
    };
    cx.act_sized(row, back, sizing, Act::PageBack)?;
    let texts = cx.ui.add_sized(row, Flex::column(), Sizing::grow(1))?;
    cx.ui
        .add(texts, Text::new(title).spec(spec::page_title()))?;
    muted(cx.ui, texts, sub)?;
    Ok(())
}

/// The row on the area's page that leads to `page`: its title and the state it has.
pub(crate) fn entry(
    cx: &mut Cx<'_>,
    content: NodeId,
    (title, sub): (&str, &str),
    (open, state): (&str, Label),
    page: SubPage,
) -> Result<(), UiError> {
    let (card, _) = section(cx.ui, content, Sizing::AUTO, k(title), Some(k(sub)))?;
    let row = cx.ui.add(card, Row::new(k(open)).sublabel(state).last())?;
    let button = IconButton::new(IconId::Forward, k(open));
    cx.act(row, button, Act::OpenPage(page))?;
    Ok(())
}
