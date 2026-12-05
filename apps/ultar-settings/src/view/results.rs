//! The results of the search in the content pane (UI plan L6, §3.4): grouped – the areas
//! found, then the settings found with the area that holds them –; nothing found says so
//! and offers a few searches.

use super::{k, section, Cx};
use crate::action::Act;
use crate::areas::AREAS;
use crate::search::{self, Hits};
use crate::state::State;
use crate::update::SEARCH_SUGGESTIONS as SUGGESTIONS;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{Flex, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, Card, EmptyState, Label, List, ListItem, Text};

/// The areas the sidebar offers on this size, in its order.
pub(crate) fn order(ui: &Ui, state: &State) -> Vec<usize> {
    let order = if super::shell::compact(ui) {
        crate::areas::compact()
    } else {
        crate::areas::wide()
    };
    order
        .into_iter()
        .filter(|&i| super::shell::offered(state, i))
        .collect()
}

/// What the search text finds.
pub fn hits(ui: &Ui, state: &State) -> Hits {
    search::find(ui.translator(), state, &order(ui, state), &state.query)
}

/// Builds the results.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let title = Label::key_with(
        "app.settings.search.title",
        &[("query", cx.state.query.trim())],
    );
    cx.ui
        .add(content, Text::new(title).spec(super::spec::page_title()))?;
    let hits = hits(cx.ui, cx.state);
    if hits.is_empty() {
        return empty(cx, content);
    }
    if !hits.areas.is_empty() {
        let (card, _) = section(
            cx.ui,
            content,
            Sizing::AUTO,
            k("app.settings.search.areas"),
            None,
        )?;
        let list = cx
            .ui
            .add(card, List::new().name(k("app.settings.search.areas")))?;
        for &area in &hits.areas {
            let a = AREAS[area];
            let mut item = ListItem::new(k(&a.label_key())).icon(a.icon).chevron();
            if let Some(group) = crate::areas::group_of(area) {
                item = item.sublabel(k(&crate::areas::GROUPS[group].label_key()));
            }
            cx.act(list, item, Act::Area(area))?;
        }
    }
    if !hits.rows.is_empty() {
        let (card, _) = section(
            cx.ui,
            content,
            Sizing::AUTO,
            k("app.settings.search.rows"),
            None,
        )?;
        let list = cx
            .ui
            .add(card, List::new().name(k("app.settings.search.rows")))?;
        for (n, row) in hits.rows.iter().enumerate() {
            let area = AREAS[row.area];
            let item = ListItem::new(k(&row.label))
                .icon(area.icon)
                .sublabel(k(&area.label_key()))
                .chevron();
            cx.act(list, item, Act::SearchRow(n))?;
        }
    }
    Ok(())
}

/// Nothing found: says so and offers searches that find something.
fn empty(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let card = cx.ui.add(content, Card::padded())?;
    let state = EmptyState::new(IconId::Search, k("app.settings.search.none"))
        .message(k("app.settings.search.none.sub"));
    cx.ui.add(card, state)?;
    let row = cx.ui.add(card, Flex::row().wrap().gap(Space::S8))?;
    for n in 0..SUGGESTIONS {
        let key = format!("app.settings.search.suggest.{}", n + 1);
        cx.act(row, Button::new(k(&key)), Act::SearchSuggest(n))?;
    }
    Ok(())
}
