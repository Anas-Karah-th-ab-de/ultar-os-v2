//! The start surface (UI plan §3.4 "Start"; Super, the bar's start button): the search field
//! on top (typing goes there at once), then either the pinned apps (6 × 3) and "Recent", or
//! every app in groups; while typing, the search's results grouped by kind (the overview's
//! search, not a second one). At the bottom the person and the power menu. Every state has
//! its own words: no launcher, nothing pinned, nothing opened yet, history off, no results.

use super::geometry::{self, Placement};
use super::{new_ui, Look, Target, View};
use crate::model::search::Hit;
use crate::model::start::StartView;
use crate::model::Desktop;
use ultar_i18n::Translator;
use ultar_ui::geom::{Rect, Size};
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Card, InfoBar, Label, List, Scroll, SearchField, Text, Tone};

/// Card width (the app grid's width: six cells and their gaps).
pub const WIDTH: f32 = geometry::APPS_WIDTH;
/// Tallest card (on a tall screen the card keeps this height).
pub const MAX_HEIGHT: f32 = 180.0 * Space::S4.points();
/// The least height, so that search results keep room under a sparse start page.
const MIN_HEIGHT: f32 = 120.0 * Space::S4.points();

/// Where the card is: centred above the bar, as tall as the screen allows up to
/// [`MAX_HEIGHT`].
pub fn card_rect(screen: Size) -> Rect {
    let margin = Space::S16.points();
    let w = WIDTH.min(screen.w - 2.0 * margin).max(0.0);
    let room = screen.h - geometry::SHEET_BOTTOM - Space::S32.points();
    let h = room.clamp(0.0, MAX_HEIGHT);
    let y = screen.h - geometry::SHEET_BOTTOM - h;
    Rect::new(((screen.w - w) / 2.0).max(0.0), y, w, h)
}

/// Builds the start surface; `user` is the name shown at the bottom. The card is as tall as
/// its page's content, up to the room on the screen. The height follows the page only, never
/// the typed query: a surface that changes its size is opened anew, which would lose keys.
pub fn build(
    d: &Desktop,
    page: StartView,
    user: &str,
    (look, screen): (Look, Size),
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    let mut rect = card_rect(screen);
    // The page of every app may use all the room, so that no row is cut off needlessly.
    let room = (screen.h - geometry::SHEET_BOTTOM - Space::S32.points()).max(0.0);
    let most = if page == StartView::All { room } else { rect.h };
    let mut probe = assemble(d, page, user, (look, screen), tr, (rect, false))?.0;
    // The root pads the card down to its place; only the card itself counts.
    let natural = probe.ui.content_size().h - geometry::place(screen, rect, false).top.points();
    rect.h = natural.max(MIN_HEIGHT).min(most);
    rect.y = screen.h - geometry::SHEET_BOTTOM - rect.h;
    assemble(d, page, user, (look, screen), tr, (rect, true))
}

/// The surface's tree. `fixed`: the card has `rect`'s height and its body scrolls;
/// otherwise it takes its natural height (to measure it).
fn assemble(
    d: &Desktop,
    page: StartView,
    user: &str,
    (look, screen): (Look, Size),
    tr: &Translator,
    (rect, fixed): (Rect, bool),
) -> Result<(View, Placement), UiError> {
    let mut ui = new_ui(look, screen, tr)?;
    ui.set_transparent_background();
    let place = geometry::place(screen, rect, look.lang.direction().is_rtl());
    ui.set_root_flex(Flex::column().cross(CrossAlign::Start).padding(Padding {
        start: Some(place.start),
        end: None,
        top: Some(place.top),
        bottom: None,
    }));
    let flex = Flex::column()
        .padding(Padding::all(Space::S24))
        .gap(Space::S16);
    let root = ui.root();
    let sizing = if fixed {
        Sizing::width(rect.w).with_height(rect.h)
    } else {
        Sizing::width(rect.w)
    };
    let card = ui.add_sized(root, Card::new().floating().flex(flex), sizing)?;
    // A pinned app dragged out of its cell may land on another cell or beside it.
    ui.set_drop_target(card, true)?;
    ui.set_size(place.surface)?;
    let mut view = View::new(ui);
    let field = SearchField::new(Label::key("desk.start.search"))
        .placeholder(Label::key("desk.start.search"))
        .text(&d.overview.query);
    let field = view.ui.add(card, field)?;
    view.mark(field, Target::SearchField);
    if !d.presence.launcher {
        let bar = InfoBar::new(Tone::Warning, Label::key("desk.start.no_launcher"));
        view.ui.add(card, bar)?;
    }
    let body = if fixed {
        let scroll = Scroll::new()
            .flex(Flex::column().gap(Space::S16))
            .name(Label::key("desk.start.title"));
        view.ui.add_sized(card, scroll, Sizing::grow(1))?
    } else {
        view.ui.add(card, Flex::column().gap(Space::S16))?
    };
    // The measuring pass looks at the page itself, not at what is typed.
    if fixed && !d.overview.query.trim().is_empty() {
        results(&mut view, body, d, tr)?;
    } else if page == StartView::All {
        super::start_parts::all_apps(&mut view, body, d, tr)?;
    } else {
        super::start_parts::pinned(&mut view, body, d)?;
        super::start_parts::recent(&mut view, body, d, tr)?;
    }
    super::start_parts::footer(&mut view, card, d, user)?;
    Ok((view, place))
}

/// A section's title.
pub(super) fn title(view: &mut View, parent: NodeId, key: &str) -> Result<NodeId, UiError> {
    let spec = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
    view.ui.add(parent, Text::new(Label::key(key)).spec(spec))
}

/// A quiet line saying why a section is empty.
pub(super) fn quiet(view: &mut View, parent: NodeId, key: &str) -> Result<NodeId, UiError> {
    view.ui.add(
        parent,
        Text::new(Label::key(key)).color(ColorRole::TextMuted),
    )
}

/// The group a result is listed under (the catalog key of its heading).
pub fn group_of(hit: &Hit) -> &'static str {
    use crate::model::history::Record;
    match hit {
        Hit::App(_) => "desk.ov.group.apps",
        Hit::Store(_) => "desk.ov.group.store",
        Hit::Setting(_) => "desk.ov.group.settings",
        Hit::File(_) => "desk.ov.group.files",
        Hit::Calc(_) => "desk.ov.group.calc",
        Hit::Command(_) => "desk.ov.group.commands",
        Hit::Character(_) => "desk.ov.group.characters",
        Hit::History(Record::File(..)) => "desk.ov.group.files",
        Hit::History(_) => "desk.ov.group.history",
        Hit::Helper(_) => "desk.ov.group.helper",
    }
}

/// The search's results, one titled list per group in the search's order.
fn results(view: &mut View, body: NodeId, d: &Desktop, tr: &Translator) -> Result<(), UiError> {
    let hits = d.overview.hits(&d.catalog, tr);
    if hits.is_empty() {
        quiet(view, body, "desk.ov.no_results")?;
        return Ok(());
    }
    let mut current: Option<(&'static str, NodeId)> = None;
    for hit in hits {
        let group = group_of(&hit);
        let list = match current {
            Some((g, list)) if g == group => list,
            _ => {
                title(view, body, group)?;
                let list = view.ui.add(body, List::new().name(Label::key(group)))?;
                current = Some((group, list));
                list
            }
        };
        let id = view.ui.add(list, super::overview::hit_item(&hit, d, tr))?;
        view.mark(id, Target::Result(hit));
    }
    Ok(())
}
