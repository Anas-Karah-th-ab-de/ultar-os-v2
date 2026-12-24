//! Clicks of the Users page. Every change goes to the account service, which asks for an
//! administrator in the system dialog itself (administrator or standard, another user's
//! name, picture or password, adding, removing); the app asks only once more before a
//! user's files are deleted. A refusal shows where the person acted: in the open dialog, or
//! at the user's row for the switch and the picture – the row then shows the users as the
//! service has them (a refused switch flips back).

use super::{ask, close, dialog_error, fields, Ctl, Outcome};
use crate::action::Act;
use crate::areas::PageKind;
use crate::portrait;
use crate::service::{PortError, PortResult, Ports};
use crate::state::{DialogPurpose, State};
use ultar_bus::messages::account_local::{LocalUser, RemoveData, UserKind};
use ultar_bus::messages::filepick::{Picked, Purpose};
use ultar_bus::Text;
use ultar_ui::event::ActionKind;

/// The settings panel (and area) of the page.
const PANEL: &str = "users";
/// Shortest password of a local user.
pub const MIN_PASSWORD: usize = 6;

/// `true` for the actions of the Users page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::UserAdd
            | Act::UserRemove(_)
            | Act::UserPassword(_)
            | Act::UserAdmin(_)
            | Act::UserRename(_)
            | Act::UserPicture(_)
            | Act::UserAutoLogin(_)
    )
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    match (act, kind) {
        (Act::UserAdd, ActionKind::Activated) => ask(c.state, DialogPurpose::UserAdd),
        (Act::UserRemove(n), ActionKind::Activated) => ask(c.state, DialogPurpose::UserRemove(n)),
        (Act::UserPassword(n), ActionKind::Activated) => {
            ask(c.state, DialogPurpose::UserPassword(n))
        }
        (Act::UserRename(n), ActionKind::Activated) => ask(c.state, DialogPurpose::UserRename(n)),
        (Act::UserAdmin(n), ActionKind::Toggled(on)) => admin(c, n, on),
        (Act::UserPicture(n), ActionKind::Activated) => choose_picture(c, n),
        (Act::UserAutoLogin(n), ActionKind::Toggled(on)) => auto_login(c, n, on),
        _ => Outcome::default(),
    }
}

/// The users as the account service told them while the page is open (a change that finished
/// late, a user added at another place); an open dialog keeps the list it was opened from.
pub fn poll(c: &mut Ctl<'_>) -> Option<Outcome> {
    if c.state.page() != PageKind::Panel(PANEL) || c.state.dialog.is_some() {
        return None;
    }
    let users = c.ports.system.users_told()?;
    let more = &mut c.state.more;
    if more.users == users {
        return None;
    }
    (more.users, more.users_error) = (users, None);
    more.auto_login_possible = c.ports.system.auto_login_possible();
    Some(Outcome::rebuild())
}

fn user_name(state: &State, n: usize) -> Option<String> {
    state.more.users.get(n).map(|u| u.name.clone())
}

/// The users after a change of `name`, or the reason at its row.
fn at_row(state: &mut State, name: &str, result: PortResult<Vec<LocalUser>>) -> Outcome {
    match result {
        Ok(users) => {
            state.more.users = users;
            state.more.user_error = None;
        }
        Err(e) => state.more.user_error = Some((name.to_owned(), e.text())),
    }
    Outcome::rebuild()
}

/// The "Administrator" switch: the account service asks for an administrator and keeps the
/// last one (the switch of the only administrator is off-limits on the page as well).
fn admin(c: &mut Ctl<'_>, n: usize, on: bool) -> Outcome {
    let Some(name) = user_name(c.state, n) else {
        return Outcome::default();
    };
    let kind = if on {
        UserKind::Administrator
    } else {
        UserKind::Standard
    };
    let result = c.ports.system.user_kind(&name, kind);
    at_row(c.state, &name, result)
}

/// "Sign in automatically": one user at most; the account service asks for an administrator
/// and refuses it on a device without an encrypted, unlocked data partition.
fn auto_login(c: &mut Ctl<'_>, n: usize, on: bool) -> Outcome {
    let Some(name) = user_name(c.state, n) else {
        return Outcome::default();
    };
    let result = c.ports.system.user_auto_login(on.then_some(name.as_str()));
    at_row(c.state, &name, result)
}

/// Opens Files to choose the picture of user `n`; the answer arrives in [`picked`].
fn choose_picture(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let Some(name) = user_name(c.state, n) else {
        return Outcome::default();
    };
    let ticket = super::panel::new_ticket();
    match c.ports.picker.open(Purpose::File, &ticket) {
        Ok(()) => {
            c.state.more.picture_pick = Some((ticket, name));
            c.state.more.user_error = None;
            Outcome::default()
        }
        Err(_) => {
            let unavailable = PortError::Refused(Text::key("app.settings.place.unavailable"));
            at_row(c.state, &name, Err(unavailable))
        }
    }
}

/// The answer of Files for the picture being chosen: read, checked, made small and sent.
/// Other requesters' answers and "cancelled" change nothing.
pub(super) fn picked(state: &mut State, ports: &mut Ports, answers: &[Picked]) -> Option<Outcome> {
    let ticket = state.more.picture_pick.as_ref().map(|(t, _)| t.clone())?;
    let answer = answers.iter().find(|a| a.ticket == ticket)?;
    let (_, name) = state.more.picture_pick.take()?;
    let choice = answer.choice.as_ref()?;
    let result = ports
        .picker
        .read(&choice.uri, portrait::MAX_FILE)
        .and_then(|bytes| {
            portrait::prepare(&bytes).map_err(|e| PortError::Refused(Text::key(e.key())))
        })
        .and_then(|png| ports.system.user_picture(&name, png));
    Some(at_row(state, &name, result))
}

/// The lowest accepted zxcvbn score (0–4), as in the installer: 2 = more than about 10^6
/// guesses (OFFEN-PLAN 11.23 (c)).
pub const MIN_SCORE: u8 = 2;
/// How many characters are judged (the estimate costs time with every character).
const CHECKED_CHARS: usize = 64;

/// Whether `password` is guessed quickly; `own` (the user's name) makes a password that
/// contains it weaker.
pub fn weak(password: &str, own: &[&str]) -> bool {
    let end = password
        .char_indices()
        .nth(CHECKED_CHARS)
        .map_or(password.len(), |(at, _)| at);
    let own: Vec<&str> = own.iter().copied().filter(|w| !w.is_empty()).collect();
    u8::from(zxcvbn::zxcvbn(&password[..end], &own).score()) < MIN_SCORE
}

/// The two password fields `first` and `first + 1` when they are equal, long enough and not
/// easy to guess (`own`: the user's name).
fn new_password(f: &[String], first: usize, own: &str) -> Result<String, Text> {
    let [new, again] = [first, first + 1].map(|i| f.get(i).cloned().unwrap_or_default());
    if new != again {
        return Err(Text::key("app.settings.dialog.pw.differ"));
    }
    if new.chars().count() < MIN_PASSWORD {
        return Err(Text::key("app.settings.users.password.short"));
    }
    if weak(&new, &[own]) {
        return Err(Text::key("app.settings.users.password.weak"));
    }
    Ok(new)
}

/// The second choice of a dialog: "Delete the files too…" asks once more.
pub(super) fn alt(state: &mut State, purpose: DialogPurpose) -> Outcome {
    match purpose {
        DialogPurpose::UserRemove(n) => ask(state, DialogPurpose::UserDelete(n)),
        _ => Outcome::default(),
    }
}

/// A dialog of the Users page was confirmed.
pub fn dialog_ok(c: &mut Ctl<'_>, purpose: DialogPurpose) -> Outcome {
    let f = fields(c);
    let first = f.first().map(|n| n.trim().to_owned()).unwrap_or_default();
    if let DialogPurpose::UserAdd = purpose {
        if first.is_empty() {
            return dialog_error(c.state, Text::key("app.settings.account.fill_in"));
        }
        return match new_password(&f, 1, &first) {
            // users.new_kind: the kind the page proposes (standard/administrator).
            Ok(password) => {
                let kind = c.state.new_user_kind();
                let result = c.ports.system.user_create(&first, &password, kind);
                done(c, result)
            }
            Err(text) => dialog_error(c.state, text),
        };
    }
    let Some(name) = purpose_user(purpose).and_then(|n| user_name(c.state, n)) else {
        return close(c.state);
    };
    let result = match purpose {
        DialogPurpose::UserPassword(_) => match new_password(&f, 0, &name) {
            Ok(password) => c.ports.system.user_password(&name, &password),
            Err(text) => return dialog_error(c.state, text),
        },
        DialogPurpose::UserRename(_) if first.is_empty() => {
            return dialog_error(c.state, Text::key("app.settings.users.rename.empty"))
        }
        DialogPurpose::UserRename(_) => c.ports.system.user_rename(&name, &first),
        DialogPurpose::UserDelete(_) => c.ports.system.user_remove(&name, RemoveData::Delete),
        _ => c.ports.system.user_remove(&name, RemoveData::Keep),
    };
    done(c, result)
}

/// The user a dialog is about.
fn purpose_user(purpose: DialogPurpose) -> Option<usize> {
    match purpose {
        DialogPurpose::UserPassword(n)
        | DialogPurpose::UserRename(n)
        | DialogPurpose::UserRemove(n)
        | DialogPurpose::UserDelete(n) => Some(n),
        _ => None,
    }
}

/// Closes the dialog with the users the service answered, or keeps it open with the reason.
fn done(c: &mut Ctl<'_>, result: PortResult<Vec<LocalUser>>) -> Outcome {
    match result {
        Ok(users) => {
            c.state.more.users = users;
            c.state.more.users_error = None;
            c.state.more.user_error = None;
            c.state.dialog = None;
            Outcome {
                dialog: true,
                rebuild: true,
                ..Outcome::default()
            }
        }
        Err(e) => dialog_error(c.state, e.text()),
    }
}

#[cfg(test)]
mod strength_tests {
    use super::*;

    /// Common passwords and ones built on the user's name are weak; a long mixed one is not
    /// (OFFEN-PLAN 11.23 (c), the same estimator as the installer).
    #[test]
    fn quickly_guessed_passwords_are_refused() {
        for easy in ["password1", "12345678", "qwertyui", "Passwort1"] {
            assert!(weak(easy, &[]), "{easy}");
        }
        assert!(weak("leila2024", &["leila"]));
        assert!(!weak("Zeder-Mond-48!", &[]));
        assert!(!weak("نخلة-قمر-48!", &[]));
        let two = |a: &str| vec![a.to_owned(), a.to_owned()];
        assert_eq!(
            new_password(&two("password1"), 0, "anas"),
            Err(Text::key("app.settings.users.password.weak"))
        );
        assert_eq!(
            new_password(&two("abc"), 0, "anas"),
            Err(Text::key("app.settings.users.password.short"))
        );
        assert_eq!(
            new_password(&two("Zeder-Mond-48!"), 0, "anas"),
            Ok("Zeder-Mond-48!".to_owned())
        );
    }
}
