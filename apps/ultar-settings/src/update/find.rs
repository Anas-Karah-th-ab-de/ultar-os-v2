//! The search (UI plan L6, §3.4): typing shows the results in the content pane, grouped
//! (areas, settings), and filters the sidebar; Enter opens the first area; a setting found
//! opens its page, which scrolls to the row and highlights it for a moment; an empty result
//! offers suggestions. Ctrl+F, or typing anywhere outside a field, goes to the search field
//! ([`starts_search`]).

use super::{open_area, Ctl, Outcome};
use crate::action::Act;
use crate::state::{Highlight, State, HIGHLIGHT_TICKS};
use ultar_ui::event::{ActionKind, Event, Key, Modifiers};
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::Tone;

/// Suggestions of an empty result (`app.settings.search.suggest.<n>`).
pub const SUGGESTIONS: usize = 3;

/// `true` for the actions of this part.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::SearchRow(_) | Act::SearchSuggest(_))
}

/// The search field.
pub fn field(c: &mut Ctl<'_>, node: NodeId, kind: ActionKind) -> Outcome {
    match kind {
        ActionKind::TextChanged => {
            let text = c.ui.text(node).map(str::to_owned).unwrap_or_default();
            typed(c.state, text)
        }
        ActionKind::Submitted => match c.view.nav_areas.first() {
            Some(&area) => Outcome {
                nav: true,
                ..open_area(c.state, c.ports, area)
            },
            None => Outcome::toast(Tone::Info, "app.settings.search.none"),
        },
        _ => Outcome::default(),
    }
}

/// The search text changed: the sidebar filters, the content pane shows the results (or
/// the open page again when the text is empty).
fn typed(state: &mut State, text: String) -> Outcome {
    let was = state.results;
    state.results = !text.trim().is_empty();
    state.query = text;
    Outcome {
        nav: true,
        rebuild: state.results || was,
        ..Outcome::default()
    }
}

/// Handles a click on a result or a suggestion.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if kind != ActionKind::Activated {
        return Outcome::default();
    }
    match act {
        Act::SearchRow(n) => {
            let hits = crate::view::results::hits(c.ui, c.state);
            let Some(hit) = hits.rows.get(n).cloned() else {
                return Outcome::default();
            };
            let out = open_area(c.state, c.ports, hit.area);
            c.state.highlight = Some(Highlight {
                key: hit.key,
                ticks: HIGHLIGHT_TICKS,
                reveal: true,
            });
            Outcome { nav: true, ..out }
        }
        Act::SearchSuggest(n) => {
            let key = format!("app.settings.search.suggest.{}", n + 1);
            let text = c.ui.translator().t(&key).into_owned();
            if let Some(field) = c.view.search {
                let _ = c.ui.set_text(field, &text);
            }
            typed(c.state, text)
        }
        _ => Outcome::default(),
    }
}

/// A page was opened: the results give way to it.
pub fn opened(state: &mut State) {
    state.results = false;
    state.highlight = None;
}

/// One look of the app: the highlight of a found row fades after a while; `true` when the
/// page must be drawn without it.
pub fn tick(state: &mut State) -> bool {
    let Some(h) = state.highlight.as_mut() else {
        return false;
    };
    h.ticks = h.ticks.saturating_sub(1);
    if h.ticks > 0 {
        return false;
    }
    state.highlight = None;
    true
}

/// Ctrl+F, or a letter typed while no field has the focus: the key goes to the search field
/// (a letter is typed into it).
pub fn starts_search(event: &Event) -> Option<bool> {
    let Event::Key { key, modifiers } = event else {
        return None;
    };
    let plain = Modifiers::default();
    match key {
        Key::Char('f' | 'F') if modifiers.ctrl && !modifiers.alt && !modifiers.meta => Some(false),
        Key::Char(c) if *modifiers == plain || (modifiers.shift && !modifiers.ctrl) => {
            (!c.is_control() && !c.is_whitespace()).then_some(true)
        }
        _ => None,
    }
}
