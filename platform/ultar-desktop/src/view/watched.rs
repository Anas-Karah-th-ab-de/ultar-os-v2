//! The pill at the top of the screen while another device sees this one (remote view,
//! docs/archiv/integration/remote-view.md, board *ViewWatched*): who watches, whether it sees the
//! whole screen or one window, and "Stop". The compositor's blue frame says the same
//! without the shell; the pill hangs just below its upper edge, above every window.

use super::geometry::{self, Placement};
use super::{new_ui, Look, Target, View};
use crate::model::Desktop;
use ultar_i18n::Translator;
use ultar_ui::geom::{Rect, Size};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, Card, Icon, Label, Text};

/// Distance from the upper edge of the screen: the frame, then as much again.
const TOP: Space = Space::S8;
/// Longest device name shown (characters).
const MAX_NAME: usize = 32;

/// Builds the pill; `None` while nobody watches.
pub fn build(
    d: &Desktop,
    look: Look,
    screen: Size,
    tr: &Translator,
) -> Result<Option<(View, Placement)>, UiError> {
    let Some(who) = d.svc.signs.view.watched_by.as_deref() else {
        return Ok(None);
    };
    let mut ui = new_ui(look, screen, tr)?;
    ui.set_transparent_background();
    ui.set_root_flex(Flex::column().cross(CrossAlign::Start));
    let root = ui.root();
    let inner = Flex::row()
        .gap(Space::S12)
        .cross(CrossAlign::Center)
        .padding(Padding::symmetric(Space::S12, Space::S4));
    let card = ui.add(root, Card::new().raised().flex(inner))?;
    let mut view = View::new(ui);
    fill(&mut view, card, who, d.svc.signs.view.one_window)?;
    let size = view.ui.content_size();
    let width = size.w.min(screen.w);
    let rtl = look.lang.direction().is_rtl();
    let x = ((screen.w - width) / 2.0).max(0.0);
    let place = geometry::place(screen, Rect::new(x, TOP.points(), width, size.h), rtl);
    view.ui
        .set_root_flex(Flex::column().cross(CrossAlign::Start).padding(Padding {
            start: Some(place.start),
            end: None,
            top: Some(place.top),
            bottom: None,
        }));
    view.ui.set_size(place.surface)?;
    Ok(Some((view, place)))
}

fn fill(view: &mut View, card: NodeId, who: &str, one_window: bool) -> Result<(), UiError> {
    let sign = Icon::new(IconId::ScreenShare).color(ColorRole::Info);
    view.ui.add(card, sign)?;
    let who: String = who.chars().take(MAX_NAME).collect();
    let title = Label::key_seen("desk.watched.title", &[("who", who.as_str())]);
    let strong = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
    let strong = strong.overflow(Overflow::Ellipsis);
    view.ui.add(card, Text::new(title).spec(strong))?;
    let what = if one_window {
        "desk.watched.window"
    } else {
        "desk.watched.screen"
    };
    let small = TextSpec::new(TypeSize::S13).overflow(Overflow::Ellipsis);
    let what = Text::new(Label::key(what)).spec(small);
    view.ui.add(card, what.color(ColorRole::TextMuted))?;
    let stop = view
        .ui
        .add(card, Button::new(Label::key("desk.watched.stop")))?;
    view.mark(stop, Target::WatchedStop);
    Ok(())
}
