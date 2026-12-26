//! `sysdialog.consent`: may the helper do this one thing? The same words as the administrator's
//! question, without a password: "Deny" has the focus (Enter alone allows nothing), "Allow" is
//! for exactly the action shown.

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
    let text = Label::key_with("dialog.auth.text", &[("app", &app), ("action", &action)]);
    texts(view, Label::key("dialog.consent.title"), text)?;
    if let Some(why) = &a.why {
        let small = TextSpec::new(TypeSize::S13).overflow(Overflow::Wrap);
        let why = Text::new(label_of(why, tr)).spec(small);
        view.ui.add(root, why.color(ColorRole::TextMuted))?;
    }
    let row = Flex::row().gap(Space::S8).main(MainAlign::End);
    let row = view.ui.add(root, row)?;
    let deny = button(view, row, "dialog.deny", ButtonVariant::Plain, Target::Deny)?;
    let allow = ButtonVariant::Primary;
    button(view, row, "dialog.allow", allow, Target::AllowOnce)?;
    Ok(deny)
}
