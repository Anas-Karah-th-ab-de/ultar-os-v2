//! The real `ultar-btd` on a machine tree without Bluetooth: it says so; the device
//! calls answer "no device"; apps are refused. With a controller (the other end of a pseudo
//! terminal): it sleeps while nobody wants anything (4.2b), tells changes at once and can be
//! switched off and on.

use rustix::pty::{grantpt, openpt, ptsname, unlockpt, OpenptFlags};
use rustix::termios::{tcgetattr, tcsetattr, OptionalActions};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::bluetooth::{BluetoothState, BtOutcome, Devices, Forget, Pair, Scan, Set};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.btd"
register = ["bluetooth"]
publish = ["bluetooth.state"]

[[rule]]
identity = "system.shell"
call = ["bluetooth.set", "bluetooth.devices", "bluetooth.connect", "bluetooth.disconnect", "bluetooth.scan", "bluetooth.pair", "bluetooth.forget"]
subscribe = ["bluetooth.state"]

[[rule]]
identity = "app.any"
call = []
"#;

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(10));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

#[test]
fn without_bluetooth_the_service_says_so() {
    let world = World::new("bt", POLICY, &["system.btd", "system.shell", "app.any"]);
    let (root, state) = (world.subdir("root"), world.subdir("state"));
    let mut daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-btd"),
        "system.btd",
        &[
            "--root",
            root.to_str().unwrap(),
            "--state",
            state.to_str().unwrap(),
        ],
    );
    let shell = world.client("system.shell");
    let app = world.client("app.any");
    let s = shell
        .subscribe::<BluetoothState>()
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap();
    assert!(!s.present && !s.devices_supported);
    assert_eq!(
        call(&shell, &Set { on: true }).unwrap().outcome,
        BtOutcome::NoDevice
    );
    assert_eq!(
        call(&shell, &Devices {}).unwrap().outcome,
        BtOutcome::NoDevice
    );
    for outcome in [
        call(&shell, &Scan { on: true }).unwrap().outcome,
        call(
            &shell,
            &Pair {
                id: "11:22:33:44:55:66".into(),
            },
        )
        .unwrap()
        .outcome,
        call(&shell, &Forget { id: "junk".into() }).unwrap().outcome,
    ] {
        assert_eq!(outcome, BtOutcome::NoDevice);
    }
    assert!(matches!(
        app.call(
            &Pair {
                id: "11:22:33:44:55:66".into()
            },
            WAIT
        ),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    assert!(matches!(
        app.call(&Set { on: false }, WAIT),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    assert_eq!(daemon.terminate(), Some(0));
}

/// The commands a controller got, as opcodes.
type Heard = Arc<Mutex<Vec<u16>>>;

const RESET: u16 = 0x0C03;
const READ_BD_ADDR: u16 = 0x1009;
const LE_SET_SCAN_ENABLE: u16 = 0x200C;

/// Puts a controller's node (`dev/ultar/hci0`) into the machine tree `root`: a pseudo terminal
/// whose other end answers every command. What only Intel's controllers know (vendor commands) it
/// refuses.
fn controller(root: &Path) -> Heard {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let mut raw = tcgetattr(&master).unwrap();
    raw.make_raw();
    tcsetattr(&master, OptionalActions::Now, &raw).unwrap();
    let node = ptsname(&master, Vec::new()).unwrap();
    let dir = root.join("dev/ultar");
    std::fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(node.to_str().unwrap(), dir.join("hci0")).unwrap();
    let heard = Heard::default();
    let list = heard.clone();
    std::thread::spawn(move || answer(std::fs::File::from(master), &list));
    heard
}

fn answer(mut air: std::fs::File, heard: &Mutex<Vec<u16>>) {
    let (mut waiting, mut buf) = (Vec::new(), [0; 512]);
    loop {
        let Ok(n) = air.read(&mut buf) else {
            // nobody has the node open just now
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        waiting.extend_from_slice(&buf[..n]);
        while waiting.len() >= 4 && waiting.len() >= 4 + usize::from(waiting[3]) {
            let rest = waiting.split_off(4 + usize::from(waiting[3]));
            let (lo, hi) = (waiting[1], waiting[2]);
            let opcode = u16::from_le_bytes([lo, hi]);
            heard.lock().unwrap().push(opcode);
            let mut event = vec![4, 0x0E, 4, 1, lo, hi, u8::from(hi >> 2 == 0x3F)];
            if opcode == READ_BD_ADDR {
                event[2] = 10;
                event.extend([1, 2, 3, 4, 5, 6]);
            }
            let _ = air.write_all(&event);
            waiting = rest;
        }
    }
}

/// How often each thread of process `pid` fell asleep so far: every wake-up ends in one.
fn sleeps(pid: u32) -> BTreeMap<String, u64> {
    let tasks = std::fs::read_dir(format!("/proc/{pid}/task")).unwrap();
    let of = |task: std::fs::DirEntry| {
        let status = std::fs::read_to_string(task.path().join("status")).ok()?;
        let word = |name| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(name))
                .map(str::trim)
        };
        let count = word("voluntary_ctxt_switches:")?.parse().ok()?;
        let thread = format!("{} {}", word("Name:")?, task.file_name().display());
        Some((thread, count))
    };
    tasks.flatten().filter_map(of).collect()
}

struct Running {
    world: World,
    daemon: ultar_svckit::testkit::Daemon,
    shell: Client,
    heard: Heard,
}

/// The service with a controller, set up and usable.
fn with_controller(name: &str) -> Running {
    let world = World::new(name, POLICY, &["system.btd", "system.shell"]);
    let (root, state) = (world.subdir("root"), world.subdir("state"));
    let heard = controller(&root);
    let (root, state) = (root.to_str().unwrap(), state.to_str().unwrap());
    let args = ["--root", root, "--state", state];
    let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-btd"), "system.btd", &args);
    let shell = world.client("system.shell");
    let r = Running {
        world,
        daemon,
        shell,
        heard,
    };
    r.state_is("usable", |s| s.present && s.on && s.devices_supported);
    r
}

impl Running {
    /// Waits for a state that `fits` and returns how long that took.
    fn state_is(&self, what: &str, fits: impl Fn(&BluetoothState) -> bool) -> Duration {
        let t = Instant::now();
        let states = self.shell.subscribe::<BluetoothState>().unwrap();
        loop {
            let left = WAIT.checked_sub(t.elapsed()).unwrap_or_default();
            match states.recv_timeout(left) {
                Ok(s) if fits(&s) => return t.elapsed(),
                Ok(_) => {}
                Err(e) => panic!("{what}: {e:?}"),
            }
        }
    }
}

/// OFFEN-PLAN 4.2b. On the device 1324 wake-ups in 60 s were counted on 25.12.2026: the stack
/// looked for packets every 50 ms and the service for news every 500 ms.
#[test]
fn an_idle_service_with_a_controller_wakes_less_than_once_a_second() {
    let mut r = with_controller("btidle");
    std::thread::sleep(Duration::from_secs(1));
    let pid = r.daemon.0.id();
    let before = sleeps(pid);
    std::thread::sleep(Duration::from_secs(8));
    let mut woken = sleeps(pid);
    for (thread, count) in &mut woken {
        *count -= before.get(thread).copied().unwrap_or(0);
    }
    let idle: u64 = woken.values().sum();
    assert!(idle < 8, "{idle} wake-ups in 8 s at rest: {woken:?}");
    // asleep, but not deaf: what changes is told without waiting for the next look (10 s)
    let on = call(&r.shell, &Scan { on: true }).unwrap().outcome;
    assert_eq!(on, BtOutcome::Done);
    let took = r.state_is("scanning", |s| s.scanning);
    assert!(took < Duration::from_secs(3), "{took:?}");
    // (the news of it comes before the last of its commands)
    let heard = || r.heard.lock().unwrap().contains(&LE_SET_SCAN_ENABLE);
    assert!(wait_until(WAIT, heard), "the controller scans");
    assert_eq!(r.daemon.terminate(), Some(0));
    drop(r.world);
}

/// The Ultar kernel has no radio switches: the service itself is the switch. Until 25.12.2026 it
/// answered "no device", and Bluetooth could not be switched off.
#[test]
fn a_controller_without_a_radio_switch_is_switched_off_and_on() {
    let mut r = with_controller("btswitch");
    let set = |on| call(&r.shell, &Set { on }).unwrap().outcome;
    assert_eq!(set(false), BtOutcome::Done);
    r.state_is("off", |s| s.present && !s.on && !s.devices_supported);
    let silenced = || r.heard.lock().unwrap().last() == Some(&RESET);
    assert!(wait_until(WAIT, silenced), "nothing stays on the air");
    let devices = call(&r.shell, &Devices {}).unwrap().outcome;
    assert_eq!(devices, BtOutcome::NoDevice);
    assert_eq!(set(true), BtOutcome::Done);
    r.state_is("on again", |s| s.present && s.on && s.devices_supported);
    assert_eq!(r.daemon.terminate(), Some(0));
    drop(r.world);
}
