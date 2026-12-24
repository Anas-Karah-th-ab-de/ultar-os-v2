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
//! The question is version 2 of `sysdialog.authenticate`: bound to the action. The
//! [`Change`] gives the subject ([`Change::subject`]: the kind of change as the tool – one
//! text key each, `launcher.confirm.*` – and app and version as arguments), the dialog shows
//! the text made from exactly that subject and answers with a grant for its digest. [`ask`]
//! counts a confirmation only with a grant for this very change, issued after the question,
//! at most a minute old and not used before ([`ultar_bus::messages::sysdialog::grant`], the
//! check the helper `ultar-agentd` uses as well); an answer "authorised" without such a grant
//! changes nothing.

use crate::error::LaunchError;
use crate::launcher::{lock, Launcher};
use crate::manifest::Manifest;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::sysdialog::grant::{self, Ledger};
use ultar_bus::messages::sysdialog::{
    ActionSubject, AuthResult, Authenticate, AuthenticateReply, CALL_TIMEOUT_MS,
};
use ultar_bus::{ErrorCode, IncomingRequest, Text};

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
    /// Going back to the version before the last update (`launcher.rollback`): always asked.
    Rollback {
        /// App id.
        app: String,
        /// The version it goes back to.
        version: String,
    },
    /// Removing an app or language pack.
    Remove {
        /// App id or language tag.
        app: String,
        /// Whether its data stays.
        keep_data: bool,
    },
    /// "Show all data" of the separated areas in Files (OFFEN-PLAN 9.5, B34).
    ShowAll,
    /// Sharing a folder of the person with an app from another system (OFFEN-PLAN 9.5).
    ShareFolder {
        /// The app.
        app: String,
        /// The folder's name (data).
        folder: String,
    },
}

impl Change {
    /// The change as the subject of the question: the kind of change is the tool (its text
    /// key, `launcher.confirm.*` in `ultar_bus::messages::launcher::PART`), app and version are
    /// the arguments, in the order the text shows them. A grant for one change fits no other:
    /// another app, another version or another kind (install, update, remove, remove keeping
    /// the data) gives another digest.
    pub fn subject(&self) -> ActionSubject {
        match self {
            Self::Install { app, version } => ActionSubject::new(
                "launcher.confirm.install",
                &[("app", app), ("version", version)],
            ),
            Self::Widen { app, version } => ActionSubject::new(
                "launcher.confirm.update",
                &[("app", app), ("version", version)],
            ),
            Self::Rollback { app, version } => ActionSubject::new(
                "launcher.confirm.rollback",
                &[("app", app), ("version", version)],
            ),
            Self::Remove { app, keep_data } => {
                let kind = if *keep_data {
                    "launcher.confirm.uninstall.keep"
                } else {
                    "launcher.confirm.uninstall"
                };
                ActionSubject::new(kind, &[("app", app)])
            }
            Self::ShowAll => ActionSubject::new("launcher.confirm.places_all", &[]),
            Self::ShareFolder { app, folder } => ActionSubject::new(
                "launcher.confirm.share_folder",
                &[("folder", folder), ("app", app)],
            ),
        }
    }

    /// The text of the question, made from [`Self::subject`] (what the dialog shows).
    pub fn text(&self) -> Text {
        self.subject().text()
    }
}

/// Whether `new` wants more than `old`: a permission, a bus call, a file area, a kernel
/// right or the camera more, the network or the local network where it had none, or a background service
/// where it had none. Version, limits, window and opening details are no rights.
pub fn widens(old: &Manifest, new: &Manifest) -> bool {
    let more = |new: &[String], old: &[String]| new.iter().any(|n| !old.contains(n));
    !new.declared.within(old.declared)
        || (new.network_allowed && !old.network_allowed)
        || (new.lan && !old.lan)
        || crate::busnames::more(&new.bus, &old.bus)
        || more(&new.files, &old.files)
        || new.kernel_rights & !old.kernel_rights != 0
        || (new.camera && !old.camera)
        || (new.service.is_some() && old.service.is_none())
}

/// The question about `change` for `caller` (version 2: with the change as its subject).
pub fn question(caller: &str, change: &Change) -> Authenticate {
    let subject = change.subject();
    Authenticate {
        app_id: caller.to_owned(),
        app_name: caller.to_owned(),
        action: subject.text(),
        subject: Some(subject),
    }
}

/// The launcher's spent grants (one per process: a grant counts once, whichever change asks).
fn ledger() -> &'static Ledger {
    static LEDGER: Ledger = Ledger::new();
    &LEDGER
}

/// Whether `reply` confirms `change`: authorised, with a grant for exactly this change that was
/// issued after the question (`asked_ms`), is at most a minute old at `now_ms` and is spent now
/// in `ledger` (a second use is refused).
pub fn confirms(
    ledger: &Ledger,
    reply: &AuthenticateReply,
    change: &Change,
    asked_ms: u64,
    now_ms: u64,
) -> bool {
    reply.result == AuthResult::Authorized
        && ledger
            .spend(reply.grant.as_ref(), &change.subject(), asked_ms, now_ms)
            .is_ok()
}

/// Asks an administrator about `change` for `caller` through the system dialog; `true` only
/// when one confirmed exactly this change ([`confirms`]). No bus connection or no dialog: `false`.
pub fn ask(launcher: &Launcher, caller: &str, change: &Change) -> bool {
    let Some(client) = lock(&launcher.bus).clone() else {
        return false;
    };
    let asked_ms = grant::now_ms();
    let asked = client.call(
        &question(caller, change),
        Duration::from_millis(CALL_TIMEOUT_MS),
    );
    let confirmed =
        asked.is_ok_and(|reply| confirms(ledger(), &reply, change, asked_ms, grant::now_ms()));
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
            "rollback" => crate::record::rollback(request, &launcher, Some(&asking)),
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

    const T0: u64 = 1_800_000_000_000;

    fn authorised(subject: &ActionSubject, nonce: u8, issued_ms: u64) -> AuthenticateReply {
        let ask = Authenticate {
            app_id: "app.store".into(),
            app_name: "app.store".into(),
            action: subject.text(),
            subject: Some(subject.clone()),
        };
        AuthenticateReply::to(&ask, AuthResult::Authorized, [nonce; 16], issued_ms)
    }

    #[test]
    fn the_question_carries_the_change_as_its_subject() {
        let change = Change::Widen {
            app: "acme.game".into(),
            version: "2.0".into(),
        };
        let ask = question("app.store", &change);
        let subject = ask.subject.clone().expect("version 2: a subject");
        assert_eq!(subject.tool, "launcher.confirm.update");
        assert_eq!(
            subject.args,
            vec![
                ("app".to_owned(), "acme.game".to_owned()),
                ("version".to_owned(), "2.0".to_owned())
            ]
        );
        // the dialog shows the text made from the subject: the launcher's own question
        assert_eq!(ask.shown(), change.text());
        assert_eq!(ask.shown().key, "launcher.confirm.update");
    }

    #[test]
    fn only_a_grant_for_this_very_change_confirms_it_once() {
        let ledger = Ledger::new();
        let install = Change::Install {
            app: "acme.game".into(),
            version: "2.0".into(),
        };
        let reply = authorised(&install.subject(), 1, T0 + 10);
        // another version, another app, another kind of change: another digest
        for other in [
            Change::Install {
                app: "acme.game".into(),
                version: "2.1".into(),
            },
            Change::Install {
                app: "acme.other".into(),
                version: "2.0".into(),
            },
            Change::Widen {
                app: "acme.game".into(),
                version: "2.0".into(),
            },
        ] {
            assert!(!confirms(&ledger, &reply, &other, T0, T0 + 20));
        }
        assert!(confirms(&ledger, &reply, &install, T0, T0 + 20));
        assert!(
            !confirms(&ledger, &reply, &install, T0, T0 + 30),
            "a grant counts once"
        );
    }

    #[test]
    fn authorised_without_a_fitting_grant_changes_nothing() {
        let ledger = Ledger::new();
        let remove = Change::Remove {
            app: "acme.game".into(),
            keep_data: false,
        };
        // an answer of version 1 (no grant)
        let plain = AuthenticateReply::plain(AuthResult::Authorized);
        assert!(!confirms(&ledger, &plain, &remove, T0, T0 + 20));
        // a grant for removing while keeping the data does not remove the data
        let keep = Change::Remove {
            app: "acme.game".into(),
            keep_data: true,
        };
        let reply = authorised(&keep.subject(), 2, T0 + 10);
        assert!(!confirms(&ledger, &reply, &remove, T0, T0 + 20));
        // an old grant (from before the question) and an expired one do not count
        let old = authorised(&remove.subject(), 3, T0 - 10_000);
        assert!(!confirms(&ledger, &old, &remove, T0, T0 + 20));
        let late = authorised(&remove.subject(), 4, T0 + 10);
        assert!(!confirms(&ledger, &late, &remove, T0, T0 + 10 + 60_001));
        // cancelled, even with a grant attached, is no
        let mut cancelled = authorised(&remove.subject(), 5, T0 + 10);
        cancelled.result = AuthResult::Cancelled;
        assert!(!confirms(&ledger, &cancelled, &remove, T0, T0 + 20));
    }
}
