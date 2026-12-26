//! What the launcher reports to the change history (`history.record` of settingsd, UI plan
//! §3.3 "What changed?"): a right granted or taken back, an app installed or removed, with
//! the identity of who asked. Reported after the answer is on its way, on a thread of its
//! own: a slow or missing settingsd never holds up the launcher.

use crate::confirm::Asking;
use crate::error::{LaunchError, PackageError};
use crate::install::OwnKey;
use crate::launcher::{lock, Launcher};
use crate::service::code;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::launcher::{
    Grant, Install, InstallForeign, InstallMade, InstallReply, PermissionReply, Revoke, Rollback,
    Uninstall, UninstallReply, ERROR_NAME_TAKEN,
};
use ultar_bus::messages::settings_history::{Record, Recorded};
use ultar_bus::{BusError, ErrorCode, IncomingRequest};

/// The answer to a grant or a revoke.
type Answer = Result<PermissionReply, ErrorCode>;

/// How long settingsd may take to take the report.
const WAIT: Duration = Duration::from_secs(2);

/// Reports `what`, asked for by `by`, without waiting for it.
pub(crate) fn note(launcher: &Launcher, by: String, what: Recorded) {
    let Some(client) = lock(&launcher.bus).clone() else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("launcher-history".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let _ = client.call(&Record { what, by }, WAIT);
        });
}

/// `launcher.grant` / `launcher.revoke`, reported when done.
pub(crate) fn permission(
    request: IncomingRequest,
    launcher: &Launcher,
    grant: bool,
) -> Result<(), BusError> {
    let by = request.caller().to_owned();
    let mut done = None;
    let mut set = |app: String, permission: String| -> Answer {
        let reply = launcher
            .set_permission(&app, &permission, grant)
            .map_err(code)?;
        done = Some(Recorded::Permission {
            app,
            permission,
            granted: reply.granted,
        });
        Ok(reply)
    };
    let sent = if grant {
        request.respond::<Grant>(|g| set(g.app, g.permission))
    } else {
        request.respond::<Revoke>(|r| set(r.app, r.permission))
    };
    if let Some(what) = done {
        note(launcher, by, what);
    }
    sent
}

fn installed(app: &str, installed: bool) -> Recorded {
    Recorded::App {
        app: app.to_owned(),
        installed,
    }
}

/// `launcher.install`, `launcher.install_made` (a background service that came with the package
/// starts without a new sign-in) and `launcher.install_foreign`, reported when done.
/// `asking`: the call of the Store or the App-Builder – a change the person is asked about first
/// ([`crate::confirm`]). Its place goes with the answer, before that is sent: the next change of
/// the same caller was "busy" on a loaded machine.
pub(crate) fn install(
    request: IncomingRequest,
    launcher: &Arc<Launcher>,
    asking: Option<Asking<'_>>,
) -> Result<(), BusError> {
    let by = request.caller().to_owned();
    let (ask, place) = asking.map(|a| (a.ask, a.place)).unzip();
    let mut done = None;
    let mut native = |package: &str, own: Option<&OwnKey>| -> Result<InstallReply, ErrorCode> {
        let refused = |e| match (own, e) {
            (Some(_), LaunchError::Package(PackageError::Signer)) => {
                ErrorCode::Service(ERROR_NAME_TAKEN)
            }
            _ => code(e),
        };
        let reply = launcher
            .install_for(&by, package, own, ask)
            .map_err(refused)?;
        // a service that runs the version before is renewed – not the caller's own (the
        // Store's service waits for this answer; it ends by itself after its update)
        let caller = crate::rightsfile::bus_identity(&reply.app) == by;
        let renewed = !caller
            && crate::appid::AppId::new(&reply.app).is_ok_and(|id| launcher.renew_service(&id));
        if !renewed && launcher.service_due(&reply.app) {
            let role = ultar_bus::messages::launcher::Role::Service;
            let _ = launcher.start(&reply.app, role, None);
        }
        done = Some(installed(&reply.app, true));
        Ok(reply)
    };
    let sent = match request.method() {
        "install_foreign" => request.respond::<InstallForeign>(|i| {
            let reply = launcher.install_foreign(&i.manifest).map_err(code)?;
            done = Some(installed(&reply.app, true));
            Ok(reply)
        }),
        "install_made" => request.respond::<InstallMade>(|i| {
            let _place = place;
            let own = OwnKey::new(&i.key).ok_or(code(LaunchError::Invalid))?;
            native(&i.package, Some(&own))
        }),
        _ => request.respond::<Install>(|i| {
            let _place = place;
            native(&i.package, None)
        }),
    };
    if let Some(what) = done {
        note(launcher, by, what);
    }
    sent
}

/// `launcher.uninstall`, reported when done.
pub(crate) fn uninstall(
    request: IncomingRequest,
    launcher: &Launcher,
    asking: Option<Asking<'_>>,
) -> Result<(), BusError> {
    let by = request.caller().to_owned();
    let (ask, place) = asking.map(|a| (a.ask, a.place)).unzip();
    let mut done = None;
    let sent = request.respond::<Uninstall>(|u| {
        let _place = place;
        let stopped = match ask {
            Some(ask) => launcher.uninstall_asking(&u.app, u.keep_data, ask),
            None => launcher.uninstall(&u.app, u.keep_data),
        }
        .map_err(code)?;
        done = Some(installed(&u.app, false));
        Ok(UninstallReply { stopped })
    });
    if let Some(what) = done {
        note(launcher, by, what);
    }
    sent
}

/// `launcher.rollback` (OFFEN-PLAN 2.13), reported like an installation when done.
pub(crate) fn rollback(
    request: IncomingRequest,
    launcher: &Launcher,
    asking: Option<Asking<'_>>,
) -> Result<(), BusError> {
    let by = request.caller().to_owned();
    let (ask, place) = asking.map(|a| (a.ask, a.place)).unzip();
    let mut done = None;
    let sent = request.respond::<Rollback>(|r| {
        let _place = place;
        let reply = match ask {
            Some(ask) => launcher.rollback_asking(&r.app, ask),
            None => launcher.rollback(&r.app),
        }
        .map_err(code)?;
        done = Some(installed(&reply.app, true));
        Ok(reply)
    });
    if let Some(what) = done {
        note(launcher, by, what);
    }
    sent
}
