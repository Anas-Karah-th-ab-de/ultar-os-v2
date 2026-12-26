//! The questions that ask for a secret: an administrator's password for an action
//! (`sysdialog.authenticate`), and "is it you?" with the PIN of the person in front
//! (`sysdialog.owner`; their password when they have no PIN). What is typed goes to
//! `auth.verify` and nowhere else.

use super::view::{asker_name, button, said, texts};
use super::Dialogs;
use crate::view::{Target, View};
use ultar_bus::messages::auth::{Method, MAX_SECRET};
use ultar_bus::messages::sysdialog::{AskOwner, Authenticate, Doubt};
use ultar_dialog_core::shown::{asked, Drives};
use ultar_i18n::Translator;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{ButtonVariant, Label, TextField};

pub(super) fn auth(
    view: &mut View,
    d: &Dialogs,
    a: &Authenticate,
    now_ms: u64,
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let say = |text: &ultar_bus::Text| said(text, tr);
    let told = &d.drives;
    let action = say(&asked(a, Drives { told, tr }, &say));
    let app = asker_name(&a.app_name, tr);
    let text = Label::key_with("dialog.auth.text", &[("app", &app), ("action", &action)]);
    texts(view, Label::key("dialog.auth.title"), text)?;
    typed(view, d, now_ms, "dialog.auth.no_admin")
}

pub(super) fn owner(
    view: &mut View,
    d: &Dialogs,
    a: &AskOwner,
    now_ms: u64,
) -> Result<NodeId, UiError> {
    let text = match a.doubt {
        Doubt::Voice => "dialog.owner.voice",
    };
    texts(view, Label::key("dialog.owner.title"), Label::key(text))?;
    typed(view, d, now_ms, "dialog.owner.nobody")
}

/// The field for the secret of the account in question, "Cancel" and "Confirm"; `nobody` is
/// said when there is no such account.
fn typed(view: &mut View, d: &Dialogs, now_ms: u64, nobody: &str) -> Result<NodeId, UiError> {
    let root = view.ui.root();
    let account = d.account();
    let (label, wrong, wait) = match account {
        Some((_, Method::Pin)) => (
            "dialog.owner.pin",
            "dialog.owner.wrong",
            "dialog.owner.wait",
        ),
        _ => (
            "dialog.auth.password",
            "lock.error.wrong",
            "lock.error.wait",
        ),
    };
    let name = account.map_or("", |(user, _)| user.display_name.as_str());
    let field = TextField::password(Label::key_with(label, &[("user", name)]))
        .max_len(MAX_SECRET)
        .labelled();
    let field = view.ui.add(root, field)?;
    view.mark(field, Target::Password);
    let waiting = d.wrong_until.map_or(0, |t| t.saturating_sub(now_ms));
    let error = match (account.is_none(), d.wrong_until) {
        (true, _) => Some(Label::key(nobody)),
        (false, Some(_)) if waiting > 0 => Some(Label::key_with(
            wait,
            &[("seconds", &waiting.div_ceil(1000).to_string())],
        )),
        (false, Some(_)) => Some(Label::key(wrong)),
        _ => None,
    };
    view.ui.set_error(field, error)?;
    let blocked = d.checking || waiting > 0 || account.is_none();
    view.ui.set_disabled(field, blocked)?;
    let row = Flex::row().gap(Space::S8).main(MainAlign::End);
    let row = view.ui.add(root, row)?;
    let plain = ButtonVariant::Plain;
    let cancel = button(view, row, "dialog.cancel", plain, Target::Deny)?;
    let primary = ButtonVariant::Primary;
    let ok = button(view, row, "dialog.auth.confirm", primary, Target::Confirm)?;
    view.ui.set_disabled(ok, blocked)?;
    view.ui.set_loading(ok, d.checking)?;
    Ok(if blocked { cancel } else { field })
}
