//! Request dispatch of the bus service: malformed requests never stop the daemon.

mod rig;

use rig::kernel_fmt::beelink;
use rig::Rig;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::device_service::{List, Shutdown};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_devd::daemon::Daemon;

const WAIT: Duration = Duration::from_secs(30);

#[test]
fn malformed_requests_get_typed_errors_and_do_not_stop_the_service() {
    let rig = Rig::new("service");
    let machine = beelink();
    machine.write_ultar_root(&rig.root);
    rig.standard_depot();
    let socket = rig.root.parent().unwrap().join("bus.sock");
    let identity = Arc::new(FixedIdentity::new(Identity::new("test.peer").unwrap()));
    let _broker: Broker = Broker::builder(Policy::allow_all())
        .listen(&socket, identity)
        .start()
        .unwrap();
    let bus = Client::connect(&socket, ClientOptions::named("ultar-devd")).unwrap();
    let endpoint = Daemon::register(&bus).unwrap();
    let mut daemon = Daemon::start(rig.config(), Box::new(bus.clone())).unwrap();
    let server = std::thread::spawn(move || daemon.serve(&endpoint));
    let caller = Client::connect(&socket, ClientOptions::named("caller")).unwrap();
    let raw = |method: &str, payload: &[u8]| -> Result<(), BusError> {
        caller.request("devices", method, &payload.to_vec(), WAIT)
    };
    // Untyped requests carry contract version 0: refused, also for `shutdown`.
    for method in [
        "shutdown",
        "switch",
        "list",
        "rescan",
        "rollback",
        "clear_quarantine",
    ] {
        let result = raw(method, b"\xff\xff\xff");
        let refused = matches!(
            result,
            Err(BusError::Remote(
                ErrorCode::VersionMismatch | ErrorCode::BadPayload
            ))
        );
        assert!(refused, "{method}: {result:?}");
    }
    assert!(matches!(
        raw("reboot", b""),
        Err(BusError::Remote(ErrorCode::UnknownMethod))
    ));
    // The service is still there and stops only on a proper request.
    assert_eq!(caller.call(&List {}, WAIT).unwrap().devices.len(), 14);
    caller.call(&Shutdown {}, WAIT).unwrap();
    assert!(server.join().unwrap().is_ok());
}

/// Voluntary context switches of this process's thread named `name` (Linux: how often it gave the
/// processor up to wait – each wake-up of a waiting thread counts one).
fn waits_of(name: &str) -> Option<u64> {
    for task in std::fs::read_dir("/proc/self/task").ok()?.flatten() {
        let comm = std::fs::read_to_string(task.path().join("comm")).unwrap_or_default();
        if comm.trim_end() != name {
            continue;
        }
        let status = std::fs::read_to_string(task.path().join("status")).ok()?;
        return status
            .lines()
            .find_map(|l| l.strip_prefix("voluntary_ctxt_switches:"))
            .and_then(|v| v.trim().parse().ok());
    }
    None
}

/// Sends a device event the way the kernel does (netlink, multicast group 1); `false` when this
/// host does not let us.
fn announce(devpath: &str) -> bool {
    use rustix::net::netlink::{self, SocketAddrNetlink};
    use rustix::net::{sendto, socket_with, AddressFamily, SendFlags, SocketFlags, SocketType};
    let Ok(fd) = socket_with(
        AddressFamily::NETLINK,
        SocketType::DGRAM,
        SocketFlags::CLOEXEC,
        Some(netlink::KOBJECT_UEVENT),
    ) else {
        return false;
    };
    let message =
        format!("remove@{devpath}\0ACTION=remove\0DEVPATH={devpath}\0SUBSYSTEM=pci\0SEQNUM=7\0");
    sendto(
        &fd,
        message.as_bytes(),
        SendFlags::empty(),
        &SocketAddrNetlink::new(0, 1),
    )
    .is_ok()
}

/// Quiet: no request, no event – the serving thread stays asleep (before: one wake a second).
/// Device events of the host itself (other tests running at the same time make and remove
/// devices) do wake it, as they should: they are counted on a socket of their own and allowed
/// (a loaded host woke it 7 times in 4 s, 16.12.2026).
fn stays_asleep_while_nothing_happens() {
    std::thread::sleep(Duration::from_millis(300));
    let watch = ultar_sys::uevent::UeventSocket::open().unwrap();
    let w0 = waits_of("devd-serve").expect("serving thread");
    std::thread::sleep(Duration::from_secs(4));
    let w1 = waits_of("devd-serve").expect("serving thread");
    let mut events = 0;
    while let Ok(Some(_)) = watch.next(Some(Duration::from_millis(1))) {
        events += 1;
    }
    assert!(
        w1 - w0 <= 1 + events,
        "the daemon woke {} times in 4 s with {events} device events",
        w1 - w0
    );
}

/// OFFEN-PLAN 3.19: the daemon waits for the bus and the kernel's device events in one `poll`
/// without a time limit – it does not wake while nothing happens (it used to every second) – and a
/// device event still makes it read the hardware again at once.
#[test]
fn the_service_sleeps_until_a_request_or_a_device_event() {
    if ultar_sys::uevent::UeventSocket::open().is_err() {
        eprintln!("skipped: this host refuses the kernel's device event socket");
        return;
    }
    let rig = Rig::new("service-quiet");
    let mut machine = beelink();
    machine.write_ultar_root(&rig.root);
    rig.standard_depot();
    let socket = rig.root.parent().unwrap().join("bus.sock");
    let identity = Arc::new(FixedIdentity::new(Identity::new("test.peer").unwrap()));
    let _broker: Broker = Broker::builder(Policy::allow_all())
        .listen(&socket, identity)
        .start()
        .unwrap();
    let bus = Client::connect(&socket, ClientOptions::named("ultar-devd")).unwrap();
    let endpoint = Daemon::register(&bus).unwrap();
    let mut daemon = Daemon::start(rig.config(), Box::new(bus.clone())).unwrap();
    let server = std::thread::Builder::new()
        .name("devd-serve".into())
        .spawn(move || daemon.serve(&endpoint))
        .unwrap();
    let caller = Client::connect(&socket, ClientOptions::named("caller")).unwrap();
    let before = caller.call(&List {}, WAIT).unwrap().devices.len();
    assert_eq!(before, 14);
    stays_asleep_while_nothing_happens();
    // a device went: the kernel's event makes it read the hardware again
    let gone = machine.pci.pop().expect("a PCI device");
    machine.write_ultar_root(&rig.root);
    if announce(&format!("/devices/pci0000:00/{}", gone.slot)) {
        let start = std::time::Instant::now();
        let mut now = before;
        while start.elapsed() < WAIT && now == before {
            std::thread::sleep(Duration::from_millis(50));
            now = caller.call(&List {}, WAIT).unwrap().devices.len();
        }
        assert_eq!(
            now,
            before - 1,
            "the device event did not lead to a new look"
        );
    } else {
        eprintln!("event part skipped: sending a device event is not permitted here");
    }
    caller.call(&Shutdown {}, WAIT).unwrap();
    assert!(server.join().unwrap().is_ok());
}
