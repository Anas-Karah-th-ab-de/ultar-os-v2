//! The Users page above its settingsd rows: every local user of the account service with
//! what may be changed. A user that can sign in has, each with its word beside it, the
//! "Administrator" switch (off-limits
//! for the only administrator), "Change name", "Picture", "Change password" and "Remove"
//! (not for the signed-in user); a user the credential store forgot is marked "cannot sign
//! in" and offers only "Remove". The reason a change of a user was refused stands under its
//! row. "Sign in automatically" (one user at most; the sign-in screen follows the account
//! service's marking) is off-limits, with the reason, on a device without an encrypted data
//! partition unlocked at start.

use super::dialog::{plain, Spec};
use super::more::{list_card, unread};
use super::{k, Cx};
use crate::action::Act;
use crate::i18n::label;
use crate::state::{DialogPurpose, State};
use ultar_bus::messages::account_local::{LocalUser, UserKind};
use ultar_ui::layout::{CrossAlign, Flex};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, InfoBar, Label, Row, Switch, Text, Tone};

/// An administrator that can sign in (the only kind that keeps the device managed).
fn manages(u: &LocalUser) -> bool {
    u.kind == UserKind::Administrator && u.can_sign_in
}

/// Builds the users card.
pub(super) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let more = cx.state.more.clone();
    if let Some(error) = &more.users_error {
        return unread(cx, content, error);
    }
    let (card, header) = list_card(
        cx,
        content,
        "app.settings.users.title",
        "app.settings.users.sub",
        (more.users.len(), "app.settings.users.none"),
    )?;
    let add = Button::new(k("app.settings.users.add")).variant(ButtonVariant::Primary);
    cx.act(header, add, Act::UserAdd)?;
    let admins = more.users.iter().filter(|u| manages(u)).count();
    let count = more.users.len();
    for (n, user) in more.users.iter().enumerate() {
        let sub = match (user.can_sign_in, user.kind) {
            (false, _) => "app.settings.users.cannot_sign_in",
            (true, UserKind::Administrator) => "app.settings.users.kind.admin",
            (true, UserKind::Standard) => "app.settings.users.kind.standard",
        };
        let mut row = Row::new(Label::data(&user.display_name)).sublabel(k(sub));
        if n + 1 == count {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let end = cx.ui.add(
            row,
            Flex::row().gap(Space::S8).cross(CrossAlign::Center).wrap(),
        )?;
        if user.can_sign_in {
            changes(cx, end, n, user, admins)?;
        }
        remove(cx, end, n, user)?;
        if let Some((_, error)) = more.user_error.as_ref().filter(|(u, _)| *u == user.name) {
            cx.ui
                .add(card, InfoBar::new(Tone::Danger, label(error, cx.tr)))?;
        }
    }
    Ok(())
}

/// A switch with its word before it (finding on the G1: two switches side by side said nothing
/// about what they switch).
fn named(
    cx: &mut Cx<'_>,
    end: NodeId,
    key: &'static str,
    on: bool,
    act: Act,
) -> Result<NodeId, UiError> {
    let pair = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let pair = cx.ui.add(end, pair)?;
    cx.ui.add(pair, Text::new(k(key)))?;
    cx.act(pair, Switch::new(k(key), on), act)
}

/// Switch, name, picture and password of a user that can sign in.
fn changes(
    cx: &mut Cx<'_>,
    end: NodeId,
    n: usize,
    user: &LocalUser,
    admins: usize,
) -> Result<(), UiError> {
    let who = [("name", user.display_name.as_str())];
    let on = user.kind == UserKind::Administrator;
    let switch = named(cx, end, "app.settings.users.admin", on, Act::UserAdmin(n))?;
    let name = Label::key_with("app.settings.users.admin.name", &who);
    cx.ui.set_accessible_name(switch, Some(name))?;
    if manages(user) && admins <= 1 {
        cx.ui.set_disabled(switch, true)?;
        cx.ui
            .set_tooltip(switch, Some(k("app.settings.users.admin.last")))?;
    }
    let on = user.auto_login;
    let auto = named(
        cx,
        end,
        "app.settings.users.auto",
        on,
        Act::UserAutoLogin(n),
    )?;
    let name = Label::key_with("app.settings.users.auto.name", &who);
    cx.ui.set_accessible_name(auto, Some(name))?;
    if !cx.state.more.auto_login_possible {
        cx.ui.set_disabled(auto, true)?;
        let why = k("app.settings.users.auto.needs_encryption");
        cx.ui.set_tooltip(auto, Some(why))?;
    }
    for (text, named, act) in [
        (
            "app.settings.users.rename",
            "app.settings.users.rename.name",
            Act::UserRename(n),
        ),
        (
            "app.settings.users.picture",
            "app.settings.users.picture.name",
            Act::UserPicture(n),
        ),
        (
            "app.settings.users.password",
            "app.settings.users.password.name",
            Act::UserPassword(n),
        ),
    ] {
        let button = cx.act(end, Button::new(k(text)), act)?;
        cx.ui
            .set_accessible_name(button, Some(Label::key_with(named, &who)))?;
    }
    Ok(())
}

/// "Remove" (never the signed-in user).
fn remove(cx: &mut Cx<'_>, end: NodeId, n: usize, user: &LocalUser) -> Result<(), UiError> {
    let who = [("name", user.display_name.as_str())];
    let remove = Button::new(k("app.settings.users.remove")).variant(ButtonVariant::Danger);
    let remove = cx.act(end, remove, Act::UserRemove(n))?;
    let name = Label::key_with("app.settings.users.remove.name", &who);
    cx.ui.set_accessible_name(remove, Some(name))?;
    if user.current {
        cx.ui.set_disabled(remove, true)?;
        cx.ui
            .set_tooltip(remove, Some(k("app.settings.users.remove.current")))?;
    }
    Ok(())
}

/// The dialogs of a user's row: its shown name; removing it (its files kept, or – the second
/// choice – deleted after one more question).
pub(super) fn dialog(state: &State, purpose: DialogPurpose, n: usize) -> Spec {
    let user = state.more.users.get(n);
    let shown = user.map_or("", |u| u.display_name.as_str());
    let who = [("name", shown)];
    match purpose {
        DialogPurpose::UserRename(_) => {
            let mut spec = plain(
                "app.settings.users.rename.title",
                k("app.settings.users.rename.text"),
                "app.settings.users.rename.ok",
                &[("app.settings.users.rename.field", false)],
                false,
            );
            spec.prefill = Some(shown.to_owned());
            spec
        }
        DialogPurpose::UserDelete(_) => plain(
            "app.settings.users.delete.title",
            Label::key_with("app.settings.users.delete.text", &who),
            "app.settings.users.delete.ok",
            &[],
            true,
        ),
        _ => {
            let mut spec = plain(
                "app.settings.users.remove.title",
                Label::key_with("app.settings.users.remove.text", &who),
                "app.settings.users.remove.keep",
                &[],
                true,
            );
            spec.alt = Some("app.settings.users.remove.delete");
            spec
        }
    }
}
