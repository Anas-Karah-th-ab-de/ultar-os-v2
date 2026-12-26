//! `sysdialog.consent`: may the helper do this one thing (board SysHelperConsent)? Who asks, what
//! is done, and that a yes is for this step alone, once. No password: "Deny" has the focus (Enter
//! alone allows nothing), "Allow" is for exactly the action shown.

use super::view::{asker_name, button, said, texts};
use crate::view::calendar::label_of;
use crate::view::{Target, View};
use ultar_bus::messages::sysdialog::AskConsent;
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::Text as BusText;
use ultar_dialog_core::shown::{shown, Drives};
use ultar_i18n::Translator;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{ButtonVariant, Label, Text};

pub(super) fn consent(
    view: &mut View,
    root: NodeId,
    (a, told): (&AskConsent, &VolumesState),
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let app = asker_name(&a.app_name, tr);
    let say = |text: &BusText| said(text, tr);
    let action = say(&shown(&a.subject, Drives { told, tr }, &say));
    let title = Label::key("dialog.consent.title");
    texts(view, title, Label::data(&app))?;
    let body = view.ui.add(root, Flex::column().gap(Space::S12))?;
    let long = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
    let action = Text::new(Label::data(&action)).spec(long);
    view.ui.add(body, action)?;
    let why = a.why.as_ref().map(|why| label_of(why, tr));
    let once = Label::key("dialog.consent.once");
    let small = TextSpec::new(TypeSize::S13).overflow(Overflow::Wrap);
    for line in why.into_iter().chain([once]) {
        let line = Text::new(line).spec(small).color(ColorRole::TextMuted);
        view.ui.add(body, line)?;
    }
    let row = Flex::row().gap(Space::S8).main(MainAlign::End);
    let row = view.ui.add(root, row)?;
    let deny = button(view, row, "dialog.deny", ButtonVariant::Plain, Target::Deny)?;
    let allow = "dialog.consent.allow";
    button(view, row, allow, ButtonVariant::Primary, Target::AllowOnce)?;
    Ok(deny)
}
