//! The Ultar account link on its own thread of the daemon: talking to the server
//! takes up to a few seconds and must not hold up the local users. Split from
//! [`crate::daemon`] so that file stays the command line and the service loop.

use crate::daemon::Args;
use crate::link::RemoteCommand;
use crate::link::{Link, LinkCall};
use crate::link_cloud::CloudServer;
use crate::link_store::Store;
use crate::mesh_bind::MeshBind;
use std::time::{Duration, Instant};
use ultar_bus::messages::account_service::{
    AccountFeatures, HelperTicket, MeshProof, MeshProofReply,
};
use ultar_bus::messages::lock::Lock;
use ultar_bus::messages::notify::{Body, Category, Post, Urgency};
use ultar_bus::{Call, ErrorCode, IncomingRequest, Text};
use ultar_service::BusSession;

/// Sender of the alerts of portal commands.
const APP_ID: &str = "tech.code-craft.account";
/// Longest wait for the lock screen or the notification service.
const RUN_WAIT: Duration = Duration::from_secs(5);

/// Runs one command of the portal on this device; true when it was done.
fn run_command(session: &BusSession, c: &RemoteCommand) -> bool {
    let client = session.client();
    let alert = |title: &str, body: Body| Post {
        urgency: Urgency::High,
        category: Category::System,
        app_id: APP_ID.into(),
        title: Text::key(title),
        body,
        actions: Vec::new(),
    };
    match c.command.as_str() {
        "lock" => client.call(&Lock {}, RUN_WAIT).is_ok_and(|r| r.locked),
        "ring" => {
            let ring = alert(
                "accountd.remote.ring.title",
                Body::Localized(Text::key("accountd.remote.ring.body")),
            );
            client.call(&ring, RUN_WAIT).is_ok()
        }
        "message" => {
            // the customer's words, shown as they are (data, not interface text)
            let note = alert(
                "accountd.remote.message.title",
                Body::Verbatim(c.text.clone()),
            );
            client.call(&note, RUN_WAIT).is_ok()
        }
        _ => false,
    }
}

/// Asks the portal when it is time, and runs and reports the commands that came. True when the
/// account's state changed.
fn due_work(link: &mut Link<CloudServer>, session: &BusSession, now: Instant) -> bool {
    let changed = link.tick(now);
    let signed_in = link.state(now).phase;
    for c in link.due_commands(now) {
        let ok = run_command(session, &c);
        link.command_done(c.id, ok);
    }
    changed || link.state(now).phase != signed_in
}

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

/// Publishes the account as this device knows it, and apart from it only its paid functions
/// (`account.features`, for services that must not see the rest).
fn publish(session: &BusSession, link: &Link<CloudServer>) {
    let state = link.state(Instant::now());
    let _ = session.publish_retained(&AccountFeatures {
        features: state.features.clone(),
    });
    let _ = session.publish_retained(&state);
}

/// `account.mesh_proof`: the device key signs one channel of the mesh (OFFEN-PLAN 6.3b).
fn answer_mesh_proof(r: IncomingRequest, bind: &MeshBind) {
    let _ = match r.decode::<MeshProof>() {
        Ok(asked) => r.reply(&MeshProofReply {
            proof: bind.channel_proof(&asked.hash),
        }),
        Err(_) => r.fail(ErrorCode::BadPayload),
    };
}

/// Runs the link until the calls channel ends (the service loop dropped it).
pub(crate) fn serve_link(
    args: &Args,
    calls: std::sync::mpsc::Receiver<Box<IncomingRequest>>,
    session: &BusSession,
) {
    let (mut link, bind) = open_link(args);
    publish(session, &link);
    link.refresh();
    bind.sync();
    publish(session, &link);
    // the mesh binding is renewed in time even while nothing else happens (6.3b)
    let mut bind_due = Instant::now() + crate::mesh_bind::RESYNC;
    loop {
        if bind_due <= Instant::now() {
            bind_due = Instant::now() + crate::mesh_bind::RESYNC;
            bind.sync();
        }
        // wake up to ask the portal again while a sign-in waits, and for the portal's commands
        if link.next_wake().is_some_and(|at| at <= Instant::now()) {
            if due_work(&mut link, session, Instant::now()) {
                bind.sync();
                publish(session, &link);
            }
            continue;
        }
        let wake = link.next_wake().map_or(bind_due, |at| at.min(bind_due));
        let r = match calls.recv_timeout(wake.saturating_duration_since(Instant::now())) {
            Ok(r) => r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if r.method() == MeshProof::METHOD {
            answer_mesh_proof(*r, &bind);
            continue;
        }
        if r.method() == HelperTicket::METHOD {
            let _ = r.reply(&link.helper_ticket());
            continue;
        }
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
        publish(session, &link);
    }
}
