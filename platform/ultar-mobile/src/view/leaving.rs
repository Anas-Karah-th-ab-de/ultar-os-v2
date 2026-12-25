//! The strip while signing out, a restart or switching off waits for the apps (draft of wave 4,
//! the owner's approval is open; board *CompactLeaving*): which app is still open, "Stay" and
//! "anyway". A small surface of its own just below the status bar: the question an app asks about
//! unsaved work stands in the middle of the screen and stays in reach.

use super::Builder;
use crate::click::Click;
use crate::model::session::Ending;
use crate::model::Mobile;
use ultar_ui::layout::{Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Card, Label, Text};

/// Builds the strip; nothing while no app keeps anything waiting.
pub fn strip(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    let Some((ending, window)) = crate::app_leave::shown(m) else {
        return Ok(());
    };
    let beside = Padding {
        start: Some(Space::S8),
        end: Some(Space::S8),
        ..Padding::default()
    };
    b.ui.set_root_flex(Flex::column().padding(beside));
    let column = Flex::column()
        .gap(Space::S8)
        .padding(Padding::symmetric(Space::S12, Space::S8));
    let card = b.add(root, Card::new().raised().flex(column), Sizing::AUTO)?;
    let name = m.app(&window.app).map_or_else(
        || window.app.clone(),
        |app| super::app_name(app, b.ui),
    );
    let line = Label::key_with("mobile.leaving.open", &[("name", name.as_str())]);
    let spec = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
    let line = Text::new(line).spec(spec.overflow(Overflow::Wrap));
    b.add(card, line, Sizing::AUTO)?;
    // (on a narrow phone, or with large text, one under the other)
    let row = b.add(card, Flex::row().wrap().gap(Space::S8), Sizing::AUTO)?;
    let stay = Button::new(Label::key("mobile.leaving.stay")).variant(ButtonVariant::Quiet);
    b.click(row, stay, Sizing::AUTO, Click::Stay)?;
    let anyway = Button::new(Label::key(match ending {
        Ending::SignOut => "mobile.leaving.sign_out",
        Ending::Restart => "mobile.leaving.restart",
        Ending::PowerOff => "mobile.leaving.off",
    }));
    b.click(row, anyway, Sizing::grow(1), Click::Anyway)?;
    Ok(())
}
