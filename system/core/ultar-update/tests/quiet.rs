//! The service runs only when it is needed (OFFEN-PLAN 3.6): it ends by itself after its quiet,
//! never during an operation or when its window would pass, and the next run goes on – with the
//! settings and the network as they are then.

mod common;
#[path = "common/http.rs"]
mod http;
#[path = "common/program.rs"]
mod program;

use common::rig::*;
use common::*;
use http::{Behaviour, TestServer};
use program::{publish, DaemonDevice};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::net::{Internet, NetState};
use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_svckit::quiet::Quiet;
use ultar_update::bootctl::Slot;
use ultar_update::busfront::{serve_while_needed, BusPublisher};
use ultar_update::contract::{Check, GetPolicy, Phase, PolicyMessage, Progress, Status};
use ultar_update::error::UpdateError;
use ultar_update::rest::{Rest, SLEEPS_AT_MOST};
use ultar_update::service::SourceFactory;
use ultar_update::source::UpdateSource;

const IDLE: u64 = 5;

/// A server that answers only when it is let.
struct Slow(Arc<AtomicBool>);

impl SourceFactory for Slow {
    fn open(&self) -> Result<Box<dyn UpdateSource + Send>, UpdateError> {
        while !self.0.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(UpdateError::NoUpdate)
    }
}

#[test]
fn it_ends_after_its_quiet_but_not_during_an_operation() {
    let dir = tempfile::tempdir().unwrap();
    let mut builder = Broker::builder(Policy::allow_all());
    for identity in [ADMIN, "system.updated"] {
        let auth = Arc::new(FixedIdentity::new(Identity::new(identity).unwrap()));
        builder = builder.listen(&dir.path().join(identity), auth);
    }
    let _broker = builder.start().unwrap();
    let connect = |identity: &str| {
        Client::connect(&dir.path().join(identity), ClientOptions::named(identity)).unwrap()
    };
    let (service, admin) = (connect("system.updated"), connect(ADMIN));
    let device = Device::new();
    let answers = Arc::new(AtomicBool::new(false));
    let publisher = Arc::new(BusPublisher(service.clone()));
    let (core, _cancel) = core_on(&device, Arc::new(Slow(answers.clone())), publisher);
    let endpoint = service.register("update").unwrap();
    let rest = Rest::new(service.clone(), Quiet::new(Some(IDLE)));
    let serving = core.clone();
    let runs = std::thread::spawn(move || serve_while_needed(serving, endpoint, Some(rest)));

    // an operation that takes longer than the quiet: it stays and answers
    admin.call(&Check {}, WAIT).unwrap();
    std::thread::sleep(Duration::from_secs(IDLE + 2));
    assert!(!runs.is_finished() && core.is_busy());
    let status = admin.call(&Status {}, WAIT).unwrap();
    assert_eq!(status.progress.phase, Phase::Checking);
    // the operation is over: it ends one quiet later, and nothing can begin any more
    answers.store(true, Ordering::SeqCst);
    let over = Instant::now();
    assert!(runs.join().unwrap(), "ended for quiet");
    assert!(over.elapsed() >= Duration::from_secs(IDLE - 1));
    assert!(matches!(core.tick(), Ok(())) && core.is_busy());
    assert!(matches!(
        admin.call(&Status {}, WAIT),
        Err(BusError::Remote(ErrorCode::UnknownService))
    ));
    // what it said last stays on the bus
    let said = admin.subscribe::<Progress>().unwrap();
    let last = said.recv_timeout(WAIT).unwrap();
    assert_eq!(last.phase, Phase::Idle);
}

#[test]
fn it_stays_for_a_window_that_would_pass_while_it_sleeps() {
    let rig = rig();
    let policy = |automatic: bool, window: Option<(u16, u16)>| PolicyMessage {
        automatic,
        window,
        zone: "UTC".into(),
        channel: "stable".into(),
        allow_metered: false,
        rate_limit_kib: 0,
    };
    let set = |p: PolicyMessage| rig.core.set_policy(ADMIN, &p).unwrap();
    let minute = |of: u64| (of / 60 % 1440) as u16;
    let now = ultar_update::clock::Clock::now_unix(&*rig.device.clock);
    let soon = minute(now + 1800);
    // half an hour from now, ten minutes long: a look every hour could miss it
    set(policy(true, Some((soon, minute(now + 2400)))));
    assert!(rig.core.window_would_pass());
    // three hours long: some look falls into it; switched off or without a window: nothing passes
    set(policy(true, Some((soon, minute(now + 1800 + 3 * 3600)))));
    assert!(!rig.core.window_would_pass());
    set(policy(false, Some((soon, minute(now + 2400)))));
    assert!(!rig.core.window_would_pass());
    set(policy(true, None));
    assert!(!rig.core.window_would_pass());
    // begins only after the next look: that one decides
    let later = now + SLEEPS_AT_MOST + 120;
    set(policy(true, Some((minute(later), minute(later + 600)))));
    assert!(!rig.core.window_would_pass());
    // the run took place: due again in hours, nothing to wait for
    set(policy(true, Some((minute(now), minute(now + 600)))));
    assert!(rig.core.window_would_pass());
    rig.core.network(NET, false).unwrap();
    rig.core.tick().unwrap();
    assert!(!rig.core.window_would_pass());
}

/// `settings.get` of a person who lets the device install updates at any time of the day, as
/// long as `automatic` is on.
fn settings_at_any_time(device: &DaemonDevice, automatic: Arc<AtomicBool>) -> Client {
    let client = device.client("system.settingsd");
    let endpoint = client.register("settings").unwrap();
    std::thread::spawn(move || {
        while let Ok(request) = endpoint.recv() {
            let _ = request.respond::<Get>(|call| {
                let on = automatic.load(Ordering::SeqCst);
                let value = match call.key.as_str() {
                    "updates.auto_system" => Some(SettingValue::Flag(on)),
                    key if key.starts_with("updates.window.") => {
                        Some(SettingValue::Text("00:00".into()))
                    }
                    _ => None,
                };
                Ok(GetReply { value })
            });
        }
    });
    client
}

fn on() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(true))
}

/// The service counts with the timer that wakes it (`rest::SLEEPS_AT_MOST`).
#[test]
fn the_shipped_service_file_wakes_it_as_often_as_it_counts_with() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../rootfs/etc/ultar/services/updated.toml");
    let text = std::fs::read_to_string(file).unwrap();
    let hours: u64 = (text.split("\"timer:").nth(1))
        .and_then(|rest| rest.split("h\"").next())
        .and_then(|hours| hours.parse().ok())
        .expect("a timer in hours");
    assert!(hours * 3600 < SLEEPS_AT_MOST);
    assert!(text.contains("\nidle_stop = ") && text.contains("\"call:update\""));
}

fn network(metered: bool) -> NetState {
    NetState {
        internet: Internet::Connected,
        metered,
        ..NetState::default()
    }
}

/// A device with a release on its server, and the bus as at a start of the system.
fn device_with_release(dir: &std::path::Path) -> (DaemonDevice, TestServer) {
    let publisher = publish(dir, "0.7.1", "2");
    let bundle = std::fs::read(dir.join("release.uup")).unwrap();
    let server = TestServer::start(Behaviour {
        latest: Some(TestServer::latest_json(bundle.len() as u64)),
        file: bundle,
        ..Behaviour::default()
    });
    (DaemonDevice::new(&publisher, &server.base), server)
}

/// What the service said last.
fn last_said(client: &Client) -> Progress {
    let said = client.subscribe::<Progress>().unwrap();
    said.recv_timeout(WAIT).unwrap()
}

#[test]
fn the_automatic_run_goes_by_the_network_of_its_own_start() {
    let dir = tempfile::tempdir().unwrap();
    let (device, server) = device_with_release(dir.path());
    let _settings = settings_at_any_time(&device, on());
    let (net, person) = (device.client("system.net"), device.client("app.files"));
    // a metered network: nothing is fetched, and the service ends by itself
    net.publish(&network(true)).unwrap();
    let mut daemon = device.start_resting(IDLE);
    assert_eq!(daemon.ends_within(WAIT), Some(Some(0)));
    assert!(server.seen().is_empty(), "{:?}", server.seen());
    assert_eq!(last_said(&person).phase, Phase::Idle);
    // another network while it sleeps: its next start (the timer of the service manager) sees
    // it, fetches and installs the release, and ends again
    net.publish(&network(false)).unwrap();
    let mut daemon = device.start_resting(IDLE);
    assert_eq!(daemon.ends_within(WAIT * 2), Some(Some(0)));
    let said = last_said(&person);
    assert_eq!(said.phase, Phase::RebootRequired);
    assert_eq!(said.version.as_deref(), Some("0.7.1"));
    // a network that is metered now, although the last run saw an unmetered one
    net.publish(&network(true)).unwrap();
    let requests = server.seen().len();
    let mut daemon = device.start_resting(IDLE);
    let status = person.call(&Status {}, WAIT).unwrap();
    assert_eq!(status.metered, Some(true));
    assert_eq!(status.progress.phase, Phase::RebootRequired);
    assert_eq!(daemon.ends_within(WAIT), Some(Some(0)));
    assert_eq!(server.seen().len(), requests);
    assert_eq!(device.boot.simulate_boot().unwrap(), Slot::B);
}

#[test]
fn a_network_that_becomes_usable_starts_the_waiting_run_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (device, _server) = device_with_release(dir.path());
    let _settings = settings_at_any_time(&device, on());
    let (net, person) = (device.client("system.net"), device.client("app.files"));
    // no way out yet, as at a start of the system
    let offline = NetState::default();
    net.publish(&offline).unwrap();
    let _daemon = device.start_resting(60);
    let status = person.call(&Status {}, WAIT).unwrap();
    assert_eq!(status.metered, None, "nothing is known without a way out");
    net.publish(&network(false)).unwrap();
    let said = person.subscribe::<Progress>().unwrap();
    let end = Instant::now() + WAIT;
    while said.recv_timeout(WAIT).unwrap().phase != Phase::RebootRequired {
        assert!(Instant::now() < end, "the run did not begin at once");
    }
}

#[test]
fn a_setting_changed_while_it_slept_counts_from_the_first_moment() {
    let dir = tempfile::tempdir().unwrap();
    let (device, server) = device_with_release(dir.path());
    let automatic = on();
    let _settings = settings_at_any_time(&device, automatic.clone());
    let (net, person) = (device.client("system.net"), device.client("app.files"));
    net.publish(&network(true)).unwrap();
    let mut daemon = device.start_resting(IDLE);
    assert!(person.call(&GetPolicy {}, WAIT).unwrap().automatic);
    assert_eq!(daemon.ends_within(WAIT), Some(Some(0)));
    // switched off while nobody listens, and the network would allow it now
    automatic.store(false, Ordering::SeqCst);
    net.publish(&network(false)).unwrap();
    let mut daemon = device.start_resting(IDLE);
    assert!(!person.call(&GetPolicy {}, WAIT).unwrap().automatic);
    assert_eq!(daemon.ends_within(WAIT), Some(Some(0)));
    assert!(server.seen().is_empty(), "{:?}", server.seen());
}
