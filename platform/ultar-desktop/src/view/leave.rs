//! The question before signing out or switching users (board LeaveSession, draft of wave 4 –
//! the owner's approval is open): a centred dialog with the apps that end, then Cancel and the
//! action. Shown only while apps are open.

use super::geometry::{self, Placement};
use super::{Look, Target, View};
use crate::model::state::Leaving;
use ultar_i18n::Translator;
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Icon, Label, Text};

/// Width of the dialog.
const WIDTH: f32 = 440.0;
/// Most apps named; the rest is counted.
const MAX_NAMED: usize = 6;

/// Builds the question; the safe answer (Cancel) keeps the focus.
pub fn build(
    how: Leaving,
    apps: &[(IconId, Label)],
    (look, screen): (Look, Size),
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    let width = WIDTH.min(screen.w - 2.0 * Space::S32.points()).max(1.0);
    let (title, action) = match how {
        Leaving::SignOut => ("desk.leave.sign_out.title", "desk.power.sign_out"),
        Leaving::SwitchUser => ("desk.leave.switch_user.title", "desk.power.switch_user"),
    };
    super::card_sheet(look, screen, width, tr, geometry::centred, |view, card| {
        let strong = TextSpec::new(TypeSize::S17).weight(Weight::Semibold);
        view.ui
            .add(card, Text::new(Label::key(title)).spec(strong))?;
        let text = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        let text = Text::new(Label::key("desk.leave.text")).spec(text);
        view.ui.add(card, text.color(ColorRole::TextMuted))?;
        named(view, card, apps)?;
        let row = Flex::row().gap(Space::S8).main(MainAlign::End);
        let row = view.ui.add(card, row)?;
        let cancel = Button::new(Label::key("desk.leave.cancel"));
        let cancel = view.ui.add(row, cancel)?;
        view.mark(cancel, Target::LeaveCancel);
        let go = Button::new(Label::key(action)).variant(ButtonVariant::Primary);
        let go = view.ui.add(row, go)?;
        view.mark(go, Target::LeaveConfirm);
        view.ui.focus(cancel)
    })
}

/// The apps, one line each.
fn named(view: &mut View, card: NodeId, apps: &[(IconId, Label)]) -> Result<(), UiError> {
    let list = view.ui.add(card, Flex::column().gap(Space::S8))?;
    for (icon, name) in apps.iter().take(MAX_NAMED) {
        let row = Flex::row().gap(Space::S12).cross(CrossAlign::Center);
        let row = view.ui.add(list, row)?;
        view.ui
            .add(row, Icon::new(*icon).color(ColorRole::TextMuted))?;
        let name = Text::new(name.clone()).spec(TextSpec::new(TypeSize::S15));
        view.ui.add(row, name)?;
    }
    if apps.len() > MAX_NAMED {
        let more = i64::try_from(apps.len() - MAX_NAMED).unwrap_or(i64::MAX);
        let more = Text::new(Label::key_count("desk.leave.more", "count", more));
        let more = more.spec(TextSpec::new(TypeSize::S13));
        view.ui.add(list, more.color(ColorRole::TextMuted))?;
    }
    Ok(())
}
