//! The question before the Store changes what is installed (OFFEN-PLAN 2.11).
//!
//! The Store holds `launcher.store`, not `launcher.admin`: it may call `install`,
//! `uninstall`, `free_items` and `free`, but the launcher installs a new app or language
//! pack, an update that wants more than the installed version ([`widens`]), and removes
//! anything only after an administrator confirmed it in the system dialog
//! (`sysdialog.authenticate`, shown in the compositor's trusted frame; the password goes
//! from the dialog to `auth.verify`, never to the Store or the launcher). Cancelled, not
//! answered in time or no dialog reachable: nothing changes ([`LaunchError::Declined`]).
//!
//! An update without new rights goes through without a question: the launcher already
//! takes it only from the same signer and never in a lower version
//! ([`crate::install::may_replace`]), and the app gets nothing it did not have – the
//! granted permissions stay as far as they are still declared. A question for every
//! update of every app would come so often that people confirm without reading; it
//! stays for what changes what an app may do.
//!
//! The question waits up to `sysdialog::CALL_TIMEOUT_MS` (58 s) – on a thread of its own,
//! so the launcher keeps answering `start`, `stop` and `list` meanwhile. At most
//! [`MAX_WAITING`] such changes wait at once; more are answered `Busy`.
//!
//! Version 2 of `sysdialog.authenticate` (bound to the action: a subject and a grant) only
//! changes [`ask`]: the subject is made from the [`Change`], the grant is checked there.

use crate::error::LaunchError;
use crate::launcher::{lock, Launcher};
use crate::manifest::Manifest;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::sysdialog::{AuthResult, Authenticate, CALL_TIMEOUT_MS};
use ultar_bus::{ErrorCode, IncomingRequest, Text, TextArg};

/// Changes of the Store that may wait for the person at once.
pub const MAX_WAITING: usize = 2;

/// Changes of the Store waiting now (for every launcher of the process: there is one).
static WAITING: AtomicUsize = AtomicUsize::new(0);

/// What the Store asks for, as the person is asked about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A new app or language pack (or one removed earlier, its data possibly kept).
    Install {
        /// App id or language tag.
        app: String,
        /// Version of the package.
        version: String,
    },
    /// An update of an installed app that wants more than the installed version.
    Widen {
        /// App id.
        app: String,
        /// Version of the package.
        version: String,
    },
    /// Removing an app or language pack.
    Remove {
        /// App id or language tag.
        app: String,
        /// Whether its data stays.
        keep_data: bool,
    },
}

impl Change {
    /// The text of the question (keys `launcher.confirm.*`, `ultar_bus::messages::launcher::PART`).
    pub fn text(&self) -> Text {
        let verbatim = |s: &str| TextArg::Verbatim(s.chars().take(128).collect());
        match self {
            Self::Install { app, version } => Text::key("launcher.confirm.install")
                .with(verbatim(app))
                .with(verbatim(version)),
            Self::Widen { app, version } => Text::key("launcher.confirm.update")
                .with(verbatim(app))
                .with(verbatim(version)),
            Self::Remove { app, keep_data } => {
                let key = if *keep_data {
                    "launcher.confirm.uninstall.keep"
                } else {
                    "launcher.confirm.uninstall"
                };
                Text::key(key).with(verbatim(app))
            }
        }
    }
}

/// Whether `new` wants more than `old`: a permission, a bus call, a file area or a kernel
/// right more, the network or the local network where it had none, or a background service
/// where it had none. Version, limits, window and opening details are no rights.
pub fn widens(old: &Manifest, new: &Manifest) -> bool {
    let more = |new: &[String], old: &[String]| new.iter().any(|n| !old.contains(n));
    !new.declared.within(old.declared)
        || (new.network_allowed && !old.network_allowed)
        || (new.lan && !old.lan)
        || more(&new.bus, &old.bus)
        || more(&new.files, &old.files)
        || new.kernel_rights & !old.kernel_rights != 0
        || (new.service.is_some() && old.service.is_none())
}

/// Asks an administrator about `change` for `caller` through the system dialog; `true` only
/// when one confirmed it. No bus connection or no dialog: `false`.
pub fn ask(launcher: &Launcher, caller: &str, change: &Change) -> bool {
    let Some(client) = lock(&launcher.bus).clone() else {
        return false;
    };
    let question = Authenticate {
        app_id: caller.to_owned(),
        app_name: caller.to_owned(),
        action: change.text(),
    };
    let asked = client.call(&question, Duration::from_millis(CALL_TIMEOUT_MS));
    let confirmed = matches!(asked.map(|r| r.result), Ok(AuthResult::Authorized));
    launcher.asked(caller, change, confirmed);
    confirmed
}

/// Gives the place back when the change is answered (or its thread never ran).
struct Place;

impl Drop for Place {
    fn drop(&mut self) {
        WAITING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Answers the Store's `install` or `uninstall` on a thread of its own, asking first where
/// [`Change`] says so.
pub(crate) fn answer(request: IncomingRequest, launcher: &Arc<Launcher>) {
    if WAITING.fetch_add(1, Ordering::SeqCst) >= MAX_WAITING {
        WAITING.fetch_sub(1, Ordering::SeqCst);
        let _ = request.fail(crate::service::code(LaunchError::Busy));
        return;
    }
    let place = Place;
    let launcher = Arc::clone(launcher);
    let work = move || {
        let _place = place;
        let caller = request.caller().to_owned();
        let asking = |change: &Change| ask(&launcher, &caller, change);
        let _ = match request.method() {
            "install" => crate::record::install(request, &launcher, Some(&asking)),
            "uninstall" => crate::record::uninstall(request, &launcher, Some(&asking)),
            _ => request.fail(ErrorCode::UnknownMethod),
        };
    };
    // no thread: the request and the place are dropped with the work (answer: no reply)
    let _ = std::thread::Builder::new()
        .name("ultar-launcher-confirm".into())
        .spawn(work);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(extra: &str) -> Manifest {
        let text = format!(
            "id = \"acme.game\"\nversion = \"1.0\"\nkind = \"native\"\nname = \"app.game.name\"\n\
             exec = \"/app/game\"\n{extra}"
        );
        Manifest::parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn only_more_rights_widen_an_app() {
        let old = manifest("[permissions]\nnetwork = \"ask\"\n");
        assert!(!widens(&old, &old));
        assert!(!widens(&old, &manifest("")), "fewer rights are no question");
        assert!(widens(
            &old,
            &manifest("[permissions]\nnetwork = \"ask\"\nbus = [\"settings.get\"]\n")
        ));
        assert!(widens(&manifest(""), &old));
    }

    #[test]
    fn the_question_names_the_app_and_what_happens() {
        let install = Change::Install {
            app: "acme.game".into(),
            version: "2.0".into(),
        };
        let remove = Change::Remove {
            app: "acme.game".into(),
            keep_data: true,
        };
        assert_eq!(install.text().key, "launcher.confirm.install");
        assert_eq!(remove.text().key, "launcher.confirm.uninstall.keep");
        let gone = Change::Remove {
            app: "acme.game".into(),
            keep_data: false,
        };
        assert_eq!(gone.text().key, "launcher.confirm.uninstall");
        let keys = ultar_bus::messages::launcher::PART.ar;
        for change in [install, remove, gone] {
            assert!(keys.contains(&format!("{} = ", change.text().key)));
        }
    }
}
