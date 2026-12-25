//! The pill while another device sees this phone's screen (remote view, board
//! *CompactViewWatched*): who watches, and "Stop". A small surface of its own just below the
//! status bar, in the middle: an app's back button and menu beside it stay in reach.

use super::Builder;
use crate::click::Click;
use crate::model::Mobile;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, Card, Icon, Label, Text};

/// Longest device name shown (characters): with it the pill fits the narrowest phone.
const MAX_NAME: usize = 14;

/// The name, cut with "…" when it is longer.
fn short(name: &str) -> String {
    if name.chars().count() <= MAX_NAME {
        return name.to_owned();
    }
    let start: String = name.chars().take(MAX_NAME - 1).collect();
    format!("{}…", start.trim_end())
}

/// Builds the pill; nothing while nobody watches.
pub fn pill(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    let Some(who) = &m.status.signs.view.watched_by else {
        return Ok(());
    };
    let row = Flex::row()
        .gap(Space::S8)
        .cross(CrossAlign::Center)
        .padding(Padding::symmetric(Space::S12, Space::S4));
    // as wide as what it says
    b.ui.set_root_flex(Flex::column().cross(CrossAlign::Start));
    let card = b.add(root, Card::new().raised().flex(row), Sizing::AUTO)?;
    let sign = Icon::new(IconId::ScreenShare).color(ColorRole::Info);
    b.add(card, sign, Sizing::AUTO)?;
    let who = short(who);
    let line = Label::key_with("mobile.watched.title", &[("who", who.as_str())]);
    let spec = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
    let line = Text::new(line).spec(spec);
    b.add(card, line, Sizing::AUTO)?;
    let stop = Button::new(Label::key("mobile.watched.stop"));
    b.click(card, stop, Sizing::AUTO, Click::ViewStop)?;
    Ok(())
}
