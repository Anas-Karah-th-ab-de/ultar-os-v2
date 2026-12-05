//! The Ultar account link on its own thread of the daemon: talking to the server
//! takes up to a few seconds and must not hold up the local users. Split from
//! [`crate::daemon`] so that file stays the command line and the service loop.

use crate::daemon::Args;
use crate::link::{Link, LinkCall};
use crate::link_cloud::CloudServer;
use crate::link_store::Store;
use crate::mesh_bind::MeshBind;
use std::time::Instant;
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_service::BusSession;

/// The kind word of this device for the account's device list.
fn device_kind() -> String {
    match std::env::var("ULTAR_EDITION").as_deref() {
        Ok("phone") => "phone".into(),
        Ok("server") => "server".into(),
        _ => "desktop".into(),
    }
}

/// This device's name as the account lists it.
fn device_name() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|h| h.trim().chars().take(64).collect::<String>())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "Ultar".into())
}

fn decode_link(r: &IncomingRequest) -> Option<LinkCall> {
    use ultar_bus::messages::account_service as a;
    let m = r.method();
    Some(match m {
        _ if m == a::Status::METHOD => LinkCall::Status,
        _ if m == a::SignOut::METHOD => LinkCall::SignOut,
        _ if m == a::SignIn::METHOD => LinkCall::SignIn(r.decode().ok()?),
        _ if m == a::Create::METHOD => LinkCall::Create(r.decode().ok()?),
        _ if m == a::SetServer::METHOD => LinkCall::SetServer(r.decode().ok()?),
        _ if m == a::SetService::METHOD => LinkCall::SetService(r.decode().ok()?),
        _ if m == a::ChangePassword::METHOD => LinkCall::ChangePassword(r.decode().ok()?),
        _ if m == a::Delete::METHOD => LinkCall::Delete(r.decode().ok()?),
        _ if m == a::DeviceSignOut::METHOD => LinkCall::DeviceSignOut(r.decode().ok()?),
        _ if m == a::DeviceRemove::METHOD => LinkCall::DeviceRemove(r.decode().ok()?),
        _ if m == a::PortalStart::METHOD => LinkCall::PortalStart(r.decode().ok()?),
        _ if m == a::PortalCancel::METHOD => LinkCall::PortalCancel,
        _ => return None,
    })
}

/// The link of this device (its store, the cloud server, name and kind) and the binding of the
/// mesh key to the device key.
fn open_link(args: &Args) -> (Link<CloudServer>, MeshBind) {
    let store = Store::new(&args.dir, args.relay_token.clone(), args.relay_group);
    let link = Link::open(
        CloudServer::new(&args.dir),
        &args.account_server,
        store,
        &device_name(),
        &device_kind(),
    );
    // The mesh key's binding follows the device key: written once both keys exist,
    // withdrawn when a call ended with the device key reset (removed or replaced device).
    let bind = MeshBind::new(
        crate::link_cloud::device_home(&args.dir),
        args.mesh_key.clone(),
        args.mesh_binding.clone(),
        args.relay_group,
    );
    (link, bind)
}

/// Runs the link until the calls channel ends (the service loop dropped it).
pub(crate) fn serve_link(
    args: &Args,
    calls: std::sync::mpsc::Receiver<Box<IncomingRequest>>,
    session: &BusSession,
) {
    let (mut link, bind) = open_link(args);
    let _ = session.publish_retained(&link.state(Instant::now()));
    link.refresh();
    bind.sync();
    let _ = session.publish_retained(&link.state(Instant::now()));
    loop {
        // while a sign-in through the portal waits, wake up to ask the portal again
        let r = match link.next_wake() {
            Some(at) => match calls.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(r) => r,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if link.tick(Instant::now()) {
                        bind.sync();
                        let _ = session.publish_retained(&link.state(Instant::now()));
                    }
                    continue;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match calls.recv() {
                Ok(r) => r,
                Err(_) => break,
            },
        };
        if crate::link::is_device_method(r.method()) {
            let _ = match crate::link::decode_device(&r) {
                Some(call) => r.reply(&link.device(call)),
                None => r.fail(ErrorCode::BadPayload),
            };
            bind.sync();
            continue;
        }
        let Some(call) = decode_link(&r) else {
            let _ = r.fail(ErrorCode::BadPayload);
            continue;
        };
        let reply = link.call(call, Instant::now());
        bind.sync();
        let _ = r.reply(&reply);
        let _ = session.publish_retained(&link.state(Instant::now()));
    }
}
