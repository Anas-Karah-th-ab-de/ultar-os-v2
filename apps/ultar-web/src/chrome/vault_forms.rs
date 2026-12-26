//! The two forms of the vault panel: a login for the page (user name and password, typed or
//! made here), and a new vault (its master password twice). Passwords stand in password fields:
//! dots, and a button that shows them.

use super::panels::{quiet, small};
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, InfoBar, Label, TextField, Tone};

/// Longest user name and password, in characters.
const MAX_FIELD: usize = 256;

/// What the form for a login shows.
#[derive(Debug)]
pub struct LoginView<'a> {
    /// The site.
    pub host: &'a str,
    /// The user name so far.
    pub user: &'a str,
    /// The password so far.
    pub password: &'a str,
    /// Only the password changes: the user name is shown, not asked.
    pub change: bool,
    /// The password was made here.
    pub made: bool,
    /// Why it was not kept (a catalog key).
    pub error: Option<&'static str>,
}

/// The nodes of the form for a login.
#[derive(Debug, Clone)]
pub struct LoginForm {
    /// The field typing begins in.
    pub first: NodeId,
    /// The user name (`None`: only the password changes).
    pub user: Option<NodeId>,
    /// The password.
    pub password: NodeId,
    /// Make a password.
    pub make: NodeId,
    /// Keep it.
    pub save: NodeId,
    /// Leave it.
    pub cancel: NodeId,
}

/// The nodes of the form for a new vault.
#[derive(Debug, Clone)]
pub struct NewForm {
    /// The master password.
    pub master: NodeId,
    /// The master password again.
    pub again: NodeId,
    /// Make the vault.
    pub create: NodeId,
    /// Leave it.
    pub cancel: NodeId,
}

fn error_bar(ui: &mut Ui, dialog: NodeId, error: Option<&'static str>) -> Result<(), UiError> {
    if let Some(key) = error {
        ui.add(dialog, InfoBar::new(Tone::Danger, Label::key(key)))?;
    }
    Ok(())
}

/// Cancel and the button `key`; Escape and Enter do the same.
fn buttons(ui: &mut Ui, dialog: NodeId, key: &str) -> Result<(NodeId, NodeId), UiError> {
    let end = Flex::row().gap(Space::S8).main(MainAlign::End).wrap();
    let row = ui.add(dialog, end)?;
    let cancel = ui.add(row, quiet("web.vault.cancel"))?;
    let ok = Button::new(Label::key(key)).variant(ButtonVariant::Primary);
    let ok = ui.add(row, ok)?;
    ui.set_cancel_action(dialog, Some(cancel))?;
    ui.set_default_action(dialog, Some(ok))?;
    Ok((cancel, ok))
}

/// The form for a login in `dialog`.
pub(super) fn login(ui: &mut Ui, dialog: NodeId, v: &LoginView) -> Result<LoginForm, UiError> {
    ui.add(dialog, small(Label::data(v.host)))?;
    let user = if v.change {
        ui.add(dialog, ultar_ui::widgets::Text::new(Label::data(v.user)))?;
        None
    } else {
        let field = TextField::new(Label::key("web.vault.user")).labelled();
        Some(ui.add(dialog, field.max_len(MAX_FIELD).text(v.user))?)
    };
    let field = TextField::password(Label::key("web.vault.password")).labelled();
    let password = ui.add(dialog, field.max_len(MAX_FIELD).text(v.password))?;
    let make = ui.add(dialog, Button::new(Label::key("web.vault.make")))?;
    if v.made {
        ui.add(dialog, small(Label::key("web.vault.made")))?;
    }
    error_bar(ui, dialog, v.error)?;
    let (cancel, save) = buttons(ui, dialog, "web.vault.save")?;
    Ok(LoginForm {
        first: user.filter(|_| v.user.is_empty()).unwrap_or(password),
        user,
        password,
        make,
        save,
        cancel,
    })
}

/// The form for a new vault in `dialog`.
pub(super) fn new(
    ui: &mut Ui,
    dialog: NodeId,
    error: Option<&'static str>,
) -> Result<NewForm, UiError> {
    ui.add(dialog, small(Label::key("web.vault.new.text")))?;
    let field = |key: &str| {
        TextField::password(Label::key(key))
            .labelled()
            .max_len(MAX_FIELD)
    };
    let master = ui.add(dialog, field("web.vault.master"))?;
    let again = ui.add(dialog, field("web.vault.again"))?;
    // what is wrong with a field is said below it (board BrowserVaultNew)
    match error {
        Some(key @ "web.vault.err.short") => ui.set_error(master, Some(Label::key(key)))?,
        Some(key @ "web.vault.err.differ") => ui.set_error(again, Some(Label::key(key)))?,
        other => error_bar(ui, dialog, other)?,
    }
    let (cancel, create) = buttons(ui, dialog, "web.vault.create")?;
    Ok(NewForm {
        master,
        again,
        create,
        cancel,
    })
}
