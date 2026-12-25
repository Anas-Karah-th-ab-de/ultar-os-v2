//! `launcher.ask_right`: the person decides in the system dialog whether an app gets a right its
//! signed manifest declares (OFFEN-PLAN 3.18, `docs/referenz/APP-REGELN.md`).
//!
//! An app from the store starts with no right. It asks for itself when it needs one, only from a
//! window, and once the person said no it is answered "no" without a dialog until somebody else is
//! in front or the system starts again: an app cannot wear the person down. Who may take rights back
//! (`launcher.revoke`: Settings › Apps) may have the person asked for any app, however often – that
//! is the person's own hand on the switch. Neither gives a right itself: the question is the
//! launcher's, in the compositor's trusted frame, and only "Allow" there gives it.
//!
//! What a cell may reach and what the compositor grants a connection is fixed when the app
//! starts, so a right given to a running app holds from its next start on
//! ([`AskRightReply::next_start`]); a background service starts at once.

use crate::appid::AppId;
use crate::error::LaunchError;
use crate::launcher::{app_id, lock, Launcher};
use crate::perm::Permission;
use crate::service::code;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::launcher::{AskRight, AskRightReply, Role};
use ultar_bus::messages::settings_history::Recorded;
use ultar_bus::messages::sysdialog::{
    AskPermission, Decision, Permission as Asked, CALL_TIMEOUT_MS, REASON_SETTINGS,
};
use ultar_bus::{ErrorCode, IncomingRequest, Text};

/// The bus call an app's manifest must declare to ask.
const CALL: &str = "launcher.ask_right";
/// Questions about rights that may wait for the person at once.
const MAX_ASKING: usize = 2;
/// Questions waiting now.
static ASKING: AtomicUsize = AtomicUsize::new(0);

/// What the person in front refused the apps that asked for themselves.
#[derive(Debug, Default)]
pub(crate) struct Refused(BTreeSet<(AppId, Permission)>);

impl Refused {
    /// Somebody else is in front.
    pub(crate) fn forget(&mut self) {
        self.0.clear();
    }
}

/// A right somebody asked for, that the app may be given.
struct Wanted {
    app: AppId,
    permission: Permission,
    asked: Asked,
    /// Settings asks, not the app itself.
    by_person: bool,
}

/// How the system dialog names the right; `None`: nobody is asked about it (the system's own
/// user interface, never an app's).
const fn asked_as(permission: Permission) -> Option<Asked> {
    Some(match permission {
        Permission::Network => Asked::Network,
        Permission::LocalNetwork => Asked::LocalNetwork,
        Permission::Background => Asked::Background,
        Permission::UiCapture => Asked::Capture,
        Permission::UiOverlay => Asked::Overlay,
        Permission::UiClientHeader => Asked::WindowHeader,
        Permission::UiShell
        | Permission::UiInputMethod
        | Permission::UiLockScreen
        | Permission::UiSystemDialog => return None,
    })
}

const fn reply(granted: bool, next_start: bool) -> AskRightReply {
    AskRightReply {
        granted,
        next_start,
    }
}

impl Launcher {
    /// Whose right `caller` asks for: its own – from a window, by a declared call – or, `for_any`,
    /// that of the app it names.
    fn right_for(&self, caller: &str, ask: &AskRight, for_any: bool) -> Result<Wanted, ErrorCode> {
        let named = ask.app.as_deref().map(app_id).transpose().map_err(code)?;
        let (app, by_person) = match named {
            Some(app) if for_any => (app, true),
            named => {
                let own = self.asks_from_window(caller, CALL);
                let own = own.filter(|own| named.is_none_or(|n| n == *own));
                (own.ok_or(ErrorCode::PermissionDenied)?, false)
            }
        };
        let unknown = code(LaunchError::NotDeclared);
        let permission = Permission::from_name(&ask.permission).ok_or(unknown)?;
        let asked = asked_as(permission).ok_or(code(LaunchError::NotGrantable))?;
        Ok(Wanted {
            app,
            permission,
            asked,
            by_person,
        })
    }

    /// Whether the app has the right already; an error when it can never have it.
    fn has_right(&self, wanted: &Wanted) -> Result<bool, LaunchError> {
        let core = lock(&self.core);
        let entry = core.installed(&wanted.app)?;
        if !core.manifest(&wanted.app)?.declared.has(wanted.permission) {
            return Err(LaunchError::NotDeclared);
        }
        if !entry.profile.profile().grantable.has(wanted.permission) {
            return Err(LaunchError::NotGrantable);
        }
        Ok(entry.granted.has(wanted.permission))
    }

    /// Asks the person; `true` only for "Allow". No bus, no dialog, no answer in time: `false`.
    fn person_allows(&self, wanted: &Wanted) -> bool {
        let Some(client) = lock(&self.bus).clone() else {
            return false;
        };
        let ask = AskPermission {
            app_id: wanted.app.to_string(),
            app_name: self.named(wanted.app.as_str()).name,
            permission: wanted.asked,
            reason: wanted.by_person.then(|| Text::key(REASON_SETTINGS)),
        };
        let said = client.call(&ask, Duration::from_millis(CALL_TIMEOUT_MS));
        said.is_ok_and(|reply| reply.decision == Decision::AllowAlways)
    }

    /// `launcher.ask_right`. `true` beside the answer: the right is new.
    fn ask_right(self: &Arc<Self>, wanted: &Wanted) -> Result<(AskRightReply, bool), LaunchError> {
        if self.has_right(wanted)? {
            return Ok((reply(true, false), false));
        }
        let key = (wanted.app.clone(), wanted.permission);
        if !wanted.by_person && lock(&self.core).people.refused.0.contains(&key) {
            return Ok((reply(false, false), false));
        }
        let era = self.era();
        let allowed = self.person_allows(wanted);
        // the answer counts only for the person who gave it
        if era != self.era() {
            return Ok((reply(false, false), false));
        }
        if !allowed {
            self.note("launcher.right_refused", &wanted.app);
            if !wanted.by_person {
                lock(&self.core).people.refused.0.insert(key);
            }
            return Ok((reply(false, false), false));
        }
        let app = wanted.app.as_str();
        self.set_permission(app, wanted.permission.name(), true)?;
        lock(&self.core).people.refused.0.remove(&key);
        if wanted.permission != Permission::Background {
            return Ok((reply(true, self.runs(&wanted.app)), true));
        }
        if self.service_due(app) {
            let _ = self.start(app, Role::Service, None);
        }
        Ok((reply(true, false), true))
    }

    /// Whether anything of the app runs.
    fn runs(&self, app: &AppId) -> bool {
        let core = lock(&self.core);
        let mut of = core.instances.iter().filter(|((id, _), _)| id == app);
        of.any(|(_, i)| i.state.is_active())
    }
}

/// Answers `launcher.ask_right` on a thread of its own: the launcher goes on answering while the
/// person reads. `for_any`: the caller may ask for every app.
pub(crate) fn answer(request: IncomingRequest, launcher: &Arc<Launcher>, for_any: bool) {
    let launcher = Arc::clone(launcher);
    crate::confirm::beside(request, (&ASKING, MAX_ASKING), move |request, place| {
        let by = request.caller().to_owned();
        let mut given = None;
        let _ = request.respond::<AskRight>(|ask| {
            // (goes with the answer, before it is sent: a third right asked for right after
            // the second was "busy" on a loaded machine)
            let _place = place;
            let wanted = launcher.right_for(&by, &ask, for_any)?;
            let (reply, new) = launcher.ask_right(&wanted).map_err(code)?;
            given = new.then(|| Recorded::Permission {
                app: wanted.app.to_string(),
                permission: wanted.permission.name().to_owned(),
                granted: true,
            });
            Ok(reply)
        });
        if let Some(what) = given {
            crate::record::note(&launcher, by, what);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_person_is_asked_about_every_right_an_app_can_have_and_no_other() {
        for p in Permission::ALL {
            assert_eq!(asked_as(p).is_some(), !p.is_system_ui(), "{p}");
        }
        // and by a name of its own each
        let named: BTreeSet<&str> = (Permission::ALL.into_iter())
            .filter_map(asked_as)
            .map(Asked::word)
            .collect();
        assert_eq!(named.len(), 6);
    }
}
