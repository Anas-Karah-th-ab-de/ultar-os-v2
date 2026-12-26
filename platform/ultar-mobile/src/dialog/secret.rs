//! The phone's sheets that ask for a secret: an administrator's password for an action
//! (`sysdialog.authenticate`), and "is it you?" with the PIN of the person in front
//! (`sysdialog.owner`; their password when they have no PIN) – as the desktop's.

use super::handoff::asker;
use super::questions::said;
use super::sheet::Sheet;
use super::{DialogClick, Dialogs};
use ultar_bus::messages::auth::{Method, MAX_SECRET};
use ultar_bus::messages::sysdialog::{AskOwner, Authenticate, Doubt};
use ultar_bus::Text as BusText;
use ultar_dialog_core::shown::{asked, Drives};
use ultar_ui::layout::Sizing;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{ButtonVariant, Label, TextField};

/// An administrator's password for an action of an app.
pub fn auth(b: &mut Sheet<'_>, d: &Dialogs, a: &Authenticate, now: u64) -> Result<(), UiError> {
    let tr = b.ui.translator().clone();
    let say = |text: &BusText| said(text, &tr);
    let drives = Drives {
        told: &d.drives,
        tr: &tr,
    };
    let action = say(&asked(a, drives, &say));
    let app = asker(&a.app_name, &tr);
    let args = [("app", app.as_str()), ("action", action.as_str())];
    let text = Label::key_with("mobile.dialog.auth.text", &args);
    b.texts(Label::key("mobile.dialog.auth.title"), text)?;
    typed(b, d, now, "mobile.dialog.auth.no_admin")
}

/// Is it the person in front?
pub fn owner(b: &mut Sheet<'_>, d: &Dialogs, a: &AskOwner, now: u64) -> Result<(), UiError> {
    let text = match a.doubt {
        Doubt::Voice => "mobile.dialog.owner.voice",
    };
    b.texts(Label::key("mobile.dialog.owner.title"), Label::key(text))?;
    typed(b, d, now, "mobile.dialog.owner.nobody")
}

/// The error under the field: the last secret was wrong, and how long to wait.
fn error(d: &Dialogs, now_ms: u64) -> Option<Label> {
    let waiting = d.wrong_until.map_or(0, |t| t.saturating_sub(now_ms));
    let (wrong, wait) = match d.account()?.1 {
        Method::Pin => ("mobile.dialog.owner.wrong", "mobile.dialog.owner.wait"),
        Method::Password => ("mobile.dialog.auth.wrong", "mobile.dialog.auth.wait"),
    };
    d.wrong_until.map(|_| match waiting {
        0 => Label::key(wrong),
        ms => Label::key_with(wait, &[("seconds", &ms.div_ceil(1000).to_string())]),
    })
}

/// The field for the secret of the account in question, "Confirm" and "Cancel".
fn typed(b: &mut Sheet<'_>, d: &Dialogs, now_ms: u64, nobody: &str) -> Result<(), UiError> {
    let account = d.account();
    // (nobody can answer: it is nobody's)
    let label = match account {
        Some((_, Method::Pin)) => "mobile.dialog.owner.pin",
        Some((_, Method::Password)) => "mobile.dialog.auth.password",
        None => "mobile.signin.password_hint",
    };
    let name = account.map_or("", |(user, _)| user.display_name.as_str());
    let label = Label::key_with(label, &[("user", name)]);
    let field = TextField::password(label).labelled().max_len(MAX_SECRET);
    let field = b.add(b.body, field, Sizing::AUTO)?;
    b.built.password = Some(field);
    let error = match account {
        Some(_) => error(d, now_ms),
        None => Some(Label::key(nobody)),
    };
    b.ui.set_error(field, error)?;
    let waiting = d.wrong_until.is_some_and(|t| t > now_ms);
    let blocked = d.checking || waiting || account.is_none();
    b.ui.set_disabled(field, blocked)?;
    let confirm = "mobile.dialog.auth.confirm";
    let primary = ButtonVariant::Primary;
    let ok = b.button(confirm, primary, None, DialogClick::Authenticate)?;
    b.ui.set_disabled(ok, blocked)?;
    b.ui.set_loading(ok, d.checking)?;
    let cancel = b.yes_no(None, "mobile.dialog.cancel")?;
    b.built.focus = Some(if blocked { cancel } else { field });
    Ok(())
}
