//! The broker's bus calls (`launcher.place_*`, `share_*`, `peer_*`). Who may call them is
//! checked before (`crate::service`): the area and share calls need `launcher.places`,
//! `share_add` also `launcher.choice`, the peer calls `launcher.files`.
//!
//! Calls that may wait for an administrator in the system dialog (`place_unlock`, a folder
//! shared with an app from another system) run on a thread of their own, so the launcher
//! keeps answering meanwhile.

use crate::confirm::{self, Change};
use crate::launcher::Launcher;
use std::os::fd::AsFd;
use std::sync::Arc;
use ultar_bus::messages::launcher::{
    Listing, PeerGone, PeerList, PeerTicket, PlaceAreas, PlaceList, PlaceLock, PlaceOpen, ShareAdd,
    ShareAdded, ShareList, ShareRemove, ShareRemoved, Shares, Unlocked,
};
use ultar_bus::{BusError, ErrorCode, IncomingRequest};

fn decoded<C: ultar_bus::Call>(request: &IncomingRequest) -> Result<C, ErrorCode> {
    request.decode::<C>().map_err(|error| match error {
        BusError::Malformed => ErrorCode::BadPayload,
        other => other.code(),
    })
}

fn open(request: IncomingRequest, launcher: &Launcher) -> Result<(), BusError> {
    let caller = request.caller().to_owned();
    match decoded::<PlaceOpen>(&request).map(|call| launcher.place_open(&caller, &call)) {
        Ok(Ok((file, reply))) => request.reply_with_fds(&reply, &[file.as_fd()]),
        Ok(Err(refusal)) => request.fail(refusal.code()),
        Err(code) => request.fail(code),
    }
}

/// `place_unlock`: asks an administrator; on a thread of its own. An answer that comes when
/// another person is in front counts for nobody.
fn unlock(request: IncomingRequest, launcher: &Arc<Launcher>) {
    let (launcher, era) = (Arc::clone(launcher), launcher.era());
    let work = move || {
        let caller = request.caller().to_owned();
        let yes = confirm::ask(&launcher, &caller, &Change::ShowAll);
        let seconds = if yes && launcher.era() == era {
            launcher.places.open_all(&caller)
        } else {
            0
        };
        launcher.place_note("launcher.place.all", &caller, &caller, true, seconds > 0);
        let _ = request.reply(&Unlocked { seconds });
    };
    let _ = std::thread::Builder::new()
        .name("ultar-launcher-places".into())
        .spawn(work);
}

/// `share_add`: a folder for an app from another system only after an administrator
/// confirmed it; on a thread of its own.
fn share(request: IncomingRequest, launcher: &Arc<Launcher>) {
    let call = match decoded::<ShareAdd>(&request) {
        Ok(call) => call,
        Err(code) => {
            let _ = request.fail(code);
            return;
        }
    };
    let (launcher, era) = (Arc::clone(launcher), launcher.era());
    let work = move || {
        let caller = request.caller().to_owned();
        let folder = launcher.share_is_folder(&call.place).unwrap_or(false);
        if Launcher::share_needs_admin(&call.target, folder) {
            let app = call.target.split_once(':').map_or("", |(_, a)| a);
            let name = crate::handover::Place::parse(&call.place, std::path::Path::new("/"))
                .map(|p| p.name().to_owned())
                .unwrap_or_default();
            let app = launcher.named(app);
            let change = Change::ShareFolder { app, folder: name };
            if !confirm::ask(&launcher, &caller, &change) {
                let _ = request.fail(ErrorCode::PermissionDenied);
                return;
            }
        }
        // the place named is one of the person who asked
        let _files = launcher.turns.files();
        if launcher.era() != era {
            let _ = request.fail(ErrorCode::PermissionDenied);
            return;
        }
        let _ = match launcher.share_add(&caller, &call.place, &call.target) {
            Ok(id) => request.reply(&ShareAdded { id }),
            Err(refusal) => request.fail(refusal.code()),
        };
    };
    let _ = std::thread::Builder::new()
        .name("ultar-launcher-share".into())
        .spawn(work);
}

/// Answers one call of the broker.
pub(crate) fn answer(request: IncomingRequest, launcher: &Arc<Launcher>) {
    let caller = request.caller().to_owned();
    let _ = match request.method() {
        "place_areas" => request.respond::<PlaceAreas>(|_| Ok(launcher.place_areas(&caller))),
        "place_list" => request.respond::<PlaceList>(|call| {
            launcher
                .place_list(&caller, &call)
                .map(|items| Listing { items })
                .map_err(|r| r.code())
        }),
        "place_open" => open(request, launcher),
        "place_unlock" => return unlock(request, launcher),
        "place_lock" => request.respond::<PlaceLock>(|_| {
            launcher.places.close_all(&caller);
            Ok(Unlocked { seconds: 0 })
        }),
        "share_add" => return share(request, launcher),
        "share_list" => request.respond::<ShareList>(|_| {
            Ok(Shares {
                shares: launcher.share_list(),
            })
        }),
        "share_remove" => request.respond::<ShareRemove>(|call| {
            Ok(ShareRemoved {
                removed: launcher.share_remove(&caller, &call.id),
            })
        }),
        "peer_list" => request.respond::<PeerList>(|call| {
            launcher
                .peer_list(&caller, &call)
                .map(|items| Listing { items })
                .map_err(|r| r.code())
        }),
        "peer_ticket" => request.respond::<PeerTicket>(|call| {
            launcher.peer_ticket(&caller, &call).map_err(|r| r.code())
        }),
        "peer_gone" => request.respond::<PeerGone>(|call| {
            let ended = launcher.peer_gone(&caller, &call.devices);
            ended
                .map(|n| ShareRemoved { removed: n > 0 })
                .map_err(|r| r.code())
        }),
        _ => request.fail(ErrorCode::UnknownMethod),
    };
}
