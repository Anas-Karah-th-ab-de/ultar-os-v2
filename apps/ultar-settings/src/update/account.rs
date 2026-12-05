//! Clicks of the Ultar account page (`account.*`, DESKTOP-SPEC §12.1).

use super::{ask, close, dialog_error, fields, Ctl, Outcome};
use crate::action::Act;
use crate::areas::{index_of_page, PageKind};
use crate::service::{AccountRequest, PortError, Ports};
use crate::state::{DialogPurpose, State, SubPage};
use ultar_bus::messages::account_service::{AccountState, MAX_PASSWORD, MAX_SERVER, MAX_USER};
use ultar_bus::Text;
use ultar_ui::event::ActionKind;
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::{Label, Tone};

/// How often the page asks while a sign-in with the KM account waits.
const POLL_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// Shortest password accepted for a new account or a new password.
pub const MIN_PASSWORD: usize = 8;

/// Reads the account service.
pub fn load(state: &mut State, ports: &mut Ports) {
    match ports.account.state() {
        Ok(s) => {
            if state.account.server.is_empty() {
                state.account.server.clone_from(&s.server);
            }
            state.account.state = Some(s);
            state.account.error = None;
        }
        Err(e) => {
            state.account.state = None;
            state.account.error = Some(e.text());
        }
    }
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::AccountBack
            | Act::AccountUser
            | Act::AccountPassword
            | Act::AccountShow
            | Act::AccountPortal
            | Act::AccountPortalCancel
            | Act::AccountServer
            | Act::AccountCopy
            | Act::AccountQr
            | Act::AccountServiceSwitch(_)
            | Act::AccountChangePassword
            | Act::AccountSignOut
            | Act::AccountDelete
            | Act::AccountDeviceSignOut(_)
            | Act::AccountDeviceRemove(_)
    )
}

fn apply(state: &mut State, result: Result<AccountState, PortError>) -> Outcome {
    match result {
        Ok(s) => {
            state.account.state = Some(s);
            state.account.error = None;
            state.account.copied = false;
            Outcome::rebuild()
        }
        Err(e) => Outcome::error(&e),
    }
}

fn text(c: &Ctl<'_>, node: NodeId) -> String {
    c.ui.text(node).map(str::to_owned).unwrap_or_default()
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, node: NodeId, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Submitted, TextChanged, Toggled};
    match (act, kind) {
        (Act::AccountBack, Activated) => back(c.state),
        (Act::AccountShow, Activated) => {
            let field = c.view.page.node(Act::AccountPassword);
            if let Some(pw) = field {
                let shown = c.ui.widget(pw).is_some_and(
                    |w| matches!(w, ultar_ui::widgets::Widget::TextField(f) if f.is_revealed()),
                );
                let _ = c.ui.set_password_shown(pw, !shown);
            }
            Outcome::default()
        }
        (Act::AccountUser, TextChanged) => {
            c.state.account.user = text(c, node);
            Outcome::default()
        }
        (Act::AccountPassword, TextChanged) => Outcome::default(),
        (Act::AccountServer, TextChanged) => {
            c.state.account.server = text(c, node);
            Outcome::default()
        }
        (Act::AccountServer, Submitted) => server(c),
        (Act::AccountPortal | Act::AccountPassword, Activated | Submitted) => portal(c),
        (Act::AccountPortalCancel, Activated) => {
            let r = c.ports.account.request(AccountRequest::PortalCancel);
            apply(c.state, r)
        }
        (Act::AccountCopy, Activated) => copy(c),
        (Act::AccountQr, Activated) => ask(c.state, DialogPurpose::Qr),
        (Act::AccountServiceSwitch(s), Toggled(on)) => {
            let r = c.ports.account.request(AccountRequest::SetService(s, on));
            apply(c.state, r)
        }
        (Act::AccountChangePassword, Activated) => ask(c.state, DialogPurpose::ChangePassword),
        (Act::AccountSignOut, Activated) => {
            let r = c.ports.account.request(AccountRequest::SignOut);
            apply(c.state, r)
        }
        (Act::AccountDelete, Activated) => ask(c.state, DialogPurpose::DeleteAccount),
        (Act::AccountDeviceSignOut(n), Activated) => match device_id(c.state, n) {
            Some(id) => {
                let r = c.ports.account.request(AccountRequest::DeviceSignOut(id));
                apply(c.state, r)
            }
            None => Outcome::default(),
        },
        (Act::AccountDeviceRemove(n), Activated) => ask(c.state, DialogPurpose::RemoveDevice(n)),
        _ => Outcome::default(),
    }
}

/// Back one level: from "create account" to the account page (S15); from the account
/// page, compact – to the list of areas; wide – to the area the user came from.
fn back(state: &mut State) -> Outcome {
    if state.sub != SubPage::None {
        state.sub = SubPage::None;
        return Outcome::rebuild();
    }
    if state.compact {
        state.compact_list = true;
        return Outcome {
            rebuild_all: true,
            ..Outcome::default()
        };
    }
    let fallback = index_of_page(PageKind::Display).unwrap_or(0);
    state.area = state.prev_area.take().unwrap_or(fallback);
    Outcome::rebuild()
}

fn device_id(state: &State, n: usize) -> Option<String> {
    state
        .account
        .state
        .as_ref()?
        .devices
        .get(n)
        .map(|d| d.id.clone())
}

fn password_node(c: &Ctl<'_>) -> Option<NodeId> {
    c.view.node(Act::AccountPassword)
}

fn portal(c: &mut Ctl<'_>) -> Outcome {
    // the older account (optional): both or neither
    let user = c.state.account.user.trim().to_owned();
    let password = password_node(c).map(|n| text(c, n)).unwrap_or_default();
    if user.is_empty() != password.is_empty()
        || user.len() > MAX_USER
        || password.len() > MAX_PASSWORD
    {
        return Outcome::toast(Tone::Warning, "app.settings.account.older.fill_in");
    }
    let r = c
        .ports
        .account
        .request(AccountRequest::PortalStart { user, password });
    if let Some(n) = password_node(c) {
        let _ = c.ui.set_text(n, "");
    }
    match r {
        Ok(s) => apply(c.state, Ok(s)),
        Err(PortError::Refused(reason)) => {
            load(c.state, c.ports);
            if let Some(s) = c.state.account.state.as_mut() {
                s.error.get_or_insert(reason);
            }
            Outcome::rebuild()
        }
        Err(e) => Outcome::error(&e),
    }
}

/// While a sign-in with the KM account waits, asks the account service again (it asks the portal
/// in turn); `Some` when the page must be redrawn (confirmed, declined, expired).
pub fn poll(state: &mut State, ports: &mut Ports) -> Option<Outcome> {
    let waiting = state
        .account
        .state
        .as_ref()
        .is_some_and(|s| s.phase == ultar_bus::messages::account_service::Phase::Pairing);
    let now = std::time::Instant::now();
    if !waiting
        || state
            .account
            .asked
            .is_some_and(|t| now.duration_since(t) < POLL_EVERY)
    {
        return None;
    }
    state.account.asked = Some(now);
    let before = state.account.state.clone();
    load(state, ports);
    (state.account.state != before).then(Outcome::rebuild)
}

fn server(c: &mut Ctl<'_>) -> Outcome {
    let server = c.state.account.server.trim().to_owned();
    let valid = !server.is_empty()
        && server.len() <= MAX_SERVER
        && server
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | ':'));
    if !valid {
        return Outcome::toast(Tone::Warning, "app.settings.account.server.invalid");
    }
    let r = c.ports.account.request(AccountRequest::SetServer(server));
    let out = apply(c.state, r);
    if out.toast.is_none() {
        return Outcome {
            toast: Some((Tone::Success, Text::key("app.settings.account.server.ok"))),
            ..out
        };
    }
    out
}

fn copy(c: &mut Ctl<'_>) -> Outcome {
    let number = c
        .state
        .account
        .state
        .as_ref()
        .map(|s| s.number.clone())
        .unwrap_or_default();
    if number.is_empty() {
        return Outcome::default();
    }
    match c.ports.clipboard.copy(&number) {
        Ok(()) => {
            c.state.account.copied = true;
            if let Some(n) = c.view.node(Act::AccountCopy) {
                let _ = c.ui.set_label(n, Label::key("app.settings.account.copied"));
            }
            Outcome::toast(Tone::Success, "app.settings.account.copied")
        }
        Err(e) => Outcome::error(&e),
    }
}

/// OK of the account dialogs.
pub fn dialog_ok(c: &mut Ctl<'_>, purpose: DialogPurpose) -> Outcome {
    let f = fields(c);
    let request = match purpose {
        DialogPurpose::ChangePassword => {
            let [old, new, again] = [0, 1, 2].map(|i| f.get(i).cloned().unwrap_or_default());
            if new != again {
                return dialog_error(c.state, Text::key("app.settings.dialog.pw.differ"));
            }
            if new.chars().count() < MIN_PASSWORD {
                return dialog_error(c.state, Text::key("app.settings.dialog.pw.short"));
            }
            AccountRequest::ChangePassword { old, new }
        }
        DialogPurpose::DeleteAccount => {
            let password = f.first().cloned().unwrap_or_default();
            if password.is_empty() {
                return dialog_error(c.state, Text::key("app.settings.account.fill_in"));
            }
            AccountRequest::Delete(password)
        }
        DialogPurpose::RemoveDevice(n) => match device_id(c.state, n) {
            Some(id) => AccountRequest::DeviceRemove(id),
            None => return close(c.state),
        },
        _ => return close(c.state),
    };
    match c.ports.account.request(request) {
        Ok(s) => {
            c.state.account.state = Some(s);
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
