//! login.power: the power menu of the sign-in. The icon only opens it; switching off or
//! restarting is a second, named choice (found on server3: one tap switched the device off).

use super::LockState;
use crate::view::{Target, View};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, Card, Label};

/// Width of the menu (`g(56)`).
const WIDTH: f32 = 56.0 * Space::S4.points();

/// The open menu, above the end edge's tools: restart, power off, cancel.
pub(super) fn menu(view: &mut View, root: NodeId, s: &LockState) -> Result<(), UiError> {
    if !s.svc.power_menu {
        return Ok(());
    }
    let row = view.ui.add(root, Flex::row().main(MainAlign::End))?;
    let flex = Flex::column()
        .gap(Space::S8)
        .padding(Padding::symmetric(Space::S16, Space::S12));
    let card = Card::padded().flex(flex);
    let card = view.ui.add_sized(row, card, Sizing::width(WIDTH))?;
    let restart = Button::new(Label::key("desk.power.restart")).icon(IconId::Power);
    let restart = view.ui.add(card, restart)?;
    view.mark(restart, Target::PowerRestart);
    if !s.svc.restart {
        view.ui.set_disabled(restart, true)?;
        view.ui
            .set_tooltip(restart, Some(Label::key("lock.reason.no_power")))?;
    }
    let off = Button::new(Label::key("desk.power.off")).icon(IconId::Power);
    let off = view.ui.add(card, off)?;
    view.mark(off, Target::EmergencyOff);
    super::view::power_gate(view, off, s)?;
    let cancel = view
        .ui
        .add(card, Button::new(Label::key("dialog.cancel")))?;
    view.mark(cancel, Target::PowerCancel);
    Ok(())
}
