//! The ports over `ultar-bus`.

use super::{AuthPort, DisplayPort, LauncherPort, LockPort, PortError, SettingsPort};
use crate::shell::Opening;
use std::time::Duration;
use ultar_bus::messages::auth::{self, Method, Outcome as AuthOutcome, Secret, UserInfo};
use ultar_bus::messages::display_service::{Apply, Change, Projection};
use ultar_bus::messages::launcher::{List, Resolve, Role, Start, Stop, ERROR_NO_OPEN};
use ultar_bus::messages::lock::Lock;
use ultar_bus::messages::settings::{Confirm, Get, Revert, Set, SettingValue};
use ultar_bus::messages::shell::{ShellWindows, WindowOf};
use ultar_bus::{BusError, Client, ErrorCode};
use ultar_surface::proto::{ShellWindow, WindowState};

/// How long a call may take (settings, launcher, lock).
pub const CALL_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a password check may take (Argon2id plus the bus).
pub const VERIFY_TIMEOUT: Duration = Duration::from_secs(10);

fn port_error(e: BusError) -> PortError {
    match e {
        BusError::Remote(
            ErrorCode::PermissionDenied | ErrorCode::BadPayload | ErrorCode::Service(_),
        ) => PortError::Refused,
        // the service is there: a timeout says nothing about whether it is gone
        BusError::Timeout => PortError::Slow,
        _ => PortError::Unavailable,
    }
}

/// Why `launcher.start` did not work. Only an app that cannot open that place while it runs is
/// the shell's to explain; about every other start it refuses the launcher tells the person
/// itself (`ultar-launcher`, `unexpected.rs`).
fn start_error(e: BusError) -> PortError {
    match e {
        BusError::Remote(ErrorCode::Service(code)) if code != ERROR_NO_OPEN => {
            PortError::NotStarted
        }
        other => port_error(other),
    }
}

/// All ports over one bus connection.
#[derive(Clone)]
pub struct BusPorts {
    client: Client,
}

impl std::fmt::Debug for BusPorts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BusPorts").finish_non_exhaustive()
    }
}

impl BusPorts {
    /// Ports over `client`.
    pub fn new(client: Client) -> BusPorts {
        BusPorts { client }
    }

    /// The connection (subscriptions).
    pub fn client(&self) -> &Client {
        &self.client
    }
}

impl SettingsPort for BusPorts {
    fn get(&self, key: &str) -> Result<SettingValue, PortError> {
        let reply = self
            .client
            .call(
                &Get {
                    key: key.to_owned(),
                },
                CALL_TIMEOUT,
            )
            .map_err(port_error)?;
        reply.value.ok_or(PortError::Refused)
    }

    fn set(&self, key: &str, value: SettingValue) -> Result<(), PortError> {
        let request = Set {
            key: key.to_owned(),
            value,
        };
        self.client
            .call(&request, CALL_TIMEOUT)
            .map_err(port_error)?;
        Ok(())
    }

    fn confirm(&self, key: &str) -> Result<(), PortError> {
        let request = Confirm {
            key: Some(key.to_owned()),
        };
        self.client
            .call(&request, CALL_TIMEOUT)
            .map_err(port_error)?;
        Ok(())
    }

    fn revert(&self, key: &str) -> Result<(), PortError> {
        let request = Revert {
            key: Some(key.to_owned()),
        };
        self.client
            .call(&request, CALL_TIMEOUT)
            .map_err(port_error)?;
        Ok(())
    }
}

impl DisplayPort for BusPorts {
    fn project(&self, how: Projection) -> Result<(), PortError> {
        let change = Change::Projection(how);
        self.client
            .call(&Apply { change }, CALL_TIMEOUT)
            .map_err(port_error)?;
        Ok(())
    }
}

/// Prefix of the shell's names of base-system apps (`org.ultar.files`).
const BASE_PREFIX: &str = "org.ultar.";

/// The launcher's id of an app the shell names `app`: base-system apps are signed with the
/// system key and have one-part ids in the launcher (`files`, `settings`; a dotted id belongs
/// to a store publisher, launcher `install.rs`), the shell names them `org.ultar.<id>`.
/// Found in VMware: every click asked the launcher for `org.ultar.settings`, which it can never
/// have (three parts are no app id), so nothing opened.
pub fn launcher_id(app: &str) -> &str {
    app.strip_prefix(BASE_PREFIX)
        .filter(|rest| !rest.is_empty() && !rest.contains('.'))
        .unwrap_or(app)
}

/// The shell's name of an app the launcher lists as `id` (the inverse of [`launcher_id`]).
pub fn shell_id(id: &str) -> String {
    if id.contains('.') {
        id.to_owned()
    } else {
        format!("{BASE_PREFIX}{id}")
    }
}

/// The report `shell.windows` for the compositor's window list: the launcher's ids of the
/// apps with at least one window that is not minimised (a window on another workspace
/// counts as shown), of all with a window, and of those asked to close all of theirs. The
/// launcher holds no app that shows a window.
pub fn shown_apps(windows: &[ShellWindow]) -> ShellWindows {
    fn seen(w: &ShellWindow) -> WindowOf<'_> {
        WindowOf {
            app: launcher_id(&w.app_id),
            minimised: w.state == WindowState::Minimized,
            closing: w.closing,
        }
    }
    ShellWindows::of_windows(&windows.iter().map(seen).collect::<Vec<_>>())
}

impl LauncherPort for BusPorts {
    fn start(&self, app: &str, open: &Opening) -> Result<bool, PortError> {
        let request = Start {
            app: launcher_id(app).to_owned(),
            role: Role::Ui,
            activation_token: open.token,
            uri: open.uri.clone(),
            new_window: open.new_window,
        };
        let reply = self
            .client
            .call(&request, CALL_TIMEOUT)
            .map_err(start_error)?;
        Ok(reply.already)
    }

    fn stop(&self, app: &str) -> Result<(), PortError> {
        let request = Stop {
            app: launcher_id(app).to_owned(),
            role: Role::Ui,
        };
        self.client
            .call(&request, CALL_TIMEOUT)
            .map_err(port_error)?;
        Ok(())
    }

    fn installed(&self) -> Result<Vec<String>, PortError> {
        let reply = self
            .client
            .call(&List {}, CALL_TIMEOUT)
            .map_err(port_error)?;
        Ok(reply.apps.into_iter().map(|a| shell_id(&a.app)).collect())
    }

    fn resolve(&self, uri: &str) -> Result<Option<String>, PortError> {
        let ask = Resolve {
            uri: uri.to_owned(),
        };
        let reply = self.client.call(&ask, CALL_TIMEOUT).map_err(port_error)?;
        Ok(reply.app.map(|id| shell_id(&id)))
    }
}

impl LockPort for BusPorts {
    fn lock(&self) -> Result<(), PortError> {
        let reply = self
            .client
            .call(&Lock {}, CALL_TIMEOUT)
            .map_err(port_error)?;
        if reply.locked {
            Ok(())
        } else {
            Err(PortError::Refused)
        }
    }
}

impl AuthPort for BusPorts {
    fn users(&self) -> Result<Vec<UserInfo>, PortError> {
        let reply = self
            .client
            .call(&auth::Users {}, CALL_TIMEOUT)
            .map_err(port_error)?;
        Ok(reply.users)
    }

    fn verify(&self, user: &str, method: Method, secret: Secret) -> Result<AuthOutcome, PortError> {
        let request = auth::Verify {
            user: user.to_owned(),
            method,
            secret,
        };
        let reply = self
            .client
            .call(&request, VERIFY_TIMEOUT)
            .map_err(port_error)?;
        Ok(reply.outcome)
    }
}

#[cfg(test)]
mod starts {
    use super::*;
    use ultar_bus::messages::launcher::{ERROR_LIMIT, ERROR_UNKNOWN_APP};

    /// "Close it and try again" is said only of an app that runs and cannot open the place;
    /// before 25.12.2026 it was said of every start the launcher refused.
    #[test]
    fn only_an_app_that_runs_is_asked_to_be_closed() {
        let of = |code| start_error(BusError::Remote(ErrorCode::Service(code)));
        assert_eq!(of(ERROR_NO_OPEN), PortError::Refused);
        for told_by_the_launcher in [ERROR_LIMIT, ERROR_UNKNOWN_APP] {
            assert_eq!(of(told_by_the_launcher), PortError::NotStarted);
        }
        assert_eq!(start_error(BusError::Timeout), PortError::Slow);
        let gone = BusError::Remote(ErrorCode::UnknownService);
        assert_eq!(start_error(gone), PortError::Unavailable);
    }
}

#[cfg(test)]
mod launcher_ids {
    use super::{launcher_id, shell_id, shown_apps};
    use ultar_surface::proto::{OutputId, ShellWindow, WindowState};

    fn window(id: u32, app: &str, state: WindowState, focused: bool) -> ShellWindow {
        ShellWindow {
            id,
            app_id: app.into(),
            title: format!("window {id}"),
            state,
            focused,
            unresponsive: false,
            output: OutputId::default(),
            workspace: 0,
            waiting: false,
            on_top: false,
            closing: false,
        }
    }

    #[test]
    fn the_report_names_the_apps_with_a_window_that_is_not_minimised() {
        use WindowState::{Maximized, Minimized, Normal};
        assert!(shown_apps(&[]).apps.is_empty());
        // opened: the launcher's ids, sorted, each app once
        let mut list = vec![
            window(1, "org.ultar.files", Normal, false),
            window(2, "foreign.apk-chat", Maximized, true),
            window(3, "org.ultar.files", Normal, false),
        ];
        let both = shown_apps(&list);
        assert_eq!(both.apps, ["files", "foreign.apk-chat"]);
        // focus, title and order change with every click: the report stays the same
        list.swap(0, 1);
        list[0].focused = false;
        list[2].focused = true;
        list[2].title = "other".into();
        assert_eq!(shown_apps(&list), both);
        // one of two windows minimised: the app still shows one
        list[1].state = Minimized;
        assert_eq!(shown_apps(&list), both);
        // minimised: the app is named no more; shown again: it is back
        list[0].state = Minimized;
        assert_eq!(shown_apps(&list).apps, ["files"]);
        assert_eq!(shown_apps(&list).open, both.open, "it is still there");
        list[0].state = Normal;
        assert_eq!(shown_apps(&list), both);
        // asked to close it: said while it is there; an app with another window goes on
        (list[0].closing, list[1].closing) = (true, true);
        let closing = shown_apps(&list);
        assert_eq!((&closing.apps, &closing.open), (&both.apps, &both.open));
        assert_eq!(closing.closing, ["foreign.apk-chat"]);
        list[1].closing = false;
        // closed
        list.remove(0);
        list[0].state = Minimized;
        assert_eq!(shown_apps(&list).apps, ["files"]);
        list.clear();
        assert!(shown_apps(&list).apps.is_empty());
    }

    #[test]
    fn base_apps_map_to_the_launchers_one_part_ids_and_back() {
        for (shell, launcher) in [
            ("org.ultar.settings", "settings"),
            ("org.ultar.files", "files"),
            ("org.ultar.browser", "browser"),
            ("org.ultar.store", "store"),
            ("org.ultar.phone", "phone"),
        ] {
            assert_eq!(launcher_id(shell), launcher);
            assert_eq!(shell_id(launcher), shell);
        }
        // store apps keep their publisher id both ways
        assert_eq!(launcher_id("acme.notes"), "acme.notes");
        assert_eq!(shell_id("acme.notes"), "acme.notes");
        // nothing else is rewritten
        assert_eq!(launcher_id("org.ultar."), "org.ultar.");
        assert_eq!(launcher_id("org.ultar.a.b"), "org.ultar.a.b");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_times_out_does_not_count_as_a_missing_service() {
        // a slow app start (the launcher waits up to 10 s for the cell, the shell 3 s) must
        // not make the shell think the launcher is gone for the rest of the session
        assert_ne!(port_error(BusError::Timeout), PortError::Unavailable);
        assert_eq!(port_error(BusError::Closed), PortError::Unavailable);
        assert_eq!(port_error(BusError::NotConnected), PortError::Unavailable);
        assert_eq!(
            port_error(BusError::Remote(ErrorCode::Service(7))),
            PortError::Refused
        );
    }
}
