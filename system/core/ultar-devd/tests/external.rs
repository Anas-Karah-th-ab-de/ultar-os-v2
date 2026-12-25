//! A device on a USB4 port wants PCIe: the daemon behind a real broker asks through the notification service, takes the
//! button that was pressed and writes the answer where the kernel reads it – but not while the screen is locked.
//! The kernel's side is a file here; what it does with the answers is `tools/kern-test/pci-hotplug.sh`.

mod rig;

use rig::Rig;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::device_external::{
    AllowExternal, External, ExternalDevices, ExternalState, ForbidExternal,
};
use ultar_bus::messages::device_service::{RefusalKind, Shutdown};
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::notify::{
    Dismiss, Invoked, InvokedHint, NoteOutcome, NoteReply, Post, PostReply, TakeInvoked,
    TakeInvokedReply,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, FixedIdentity, Identity, Policy, Text, TextArg,
};
use ultar_devd::daemon::Daemon;

const WAIT: Duration = Duration::from_secs(30);
/// Time in which nothing may happen.
const QUIET: Duration = Duration::from_millis(1500);
const DOCK: &str = "8087578600000001";

/// What the notification service was asked.
#[derive(Debug, PartialEq)]
enum Asked {
    Post(u64, Post),
    Dismiss(u64),
}

/// Stands in for `notifyd`: numbers the posts, gives out the buttons that were "pressed".
fn notify_service(bus: &Client, asked: Sender<Asked>, presses: Receiver<Invoked>) {
    let endpoint = bus.register("notify").unwrap();
    std::thread::spawn(move || {
        let mut next = 0;
        endpoint.run(|request| match request.method() {
            "post" => {
                next += 1;
                let post = request.decode::<Post>().unwrap();
                asked.send(Asked::Post(next, post)).unwrap();
                request.reply(&PostReply { id: next }).unwrap();
            }
            "dismiss" => {
                let id = request.decode::<Dismiss>().unwrap().id;
                asked.send(Asked::Dismiss(id)).unwrap();
                let outcome = NoteOutcome::Done;
                request.reply(&NoteReply { outcome }).unwrap();
            }
            _ => {
                request.decode::<TakeInvoked>().unwrap();
                let invoked = presses.try_iter().collect();
                request.reply(&TakeInvokedReply { invoked }).unwrap();
            }
        });
    });
}

struct Desk {
    control: PathBuf,
    state: PathBuf,
    bus: Client,
    asked: Receiver<Asked>,
    press: Sender<Invoked>,
    daemon: std::thread::JoinHandle<Result<(), BusError>>,
    _broker: Broker,
    _rig: Rig,
}

fn desk(tag: &str) -> Desk {
    let rig = Rig::new(tag);
    rig::kernel_fmt::beelink().write_ultar_root(&rig.root);
    rig.standard_depot();
    let control = rig.root.join("sys/kernel/ultar/usb4");
    std::fs::create_dir_all(control.parent().unwrap()).unwrap();
    std::fs::write(&control, "pcie ask\n").unwrap();
    let socket = rig.root.parent().unwrap().join("bus.sock");
    let identity = Arc::new(FixedIdentity::new(Identity::new("test.peer").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&socket, identity)
        .start()
        .unwrap();
    let connect = |name| Client::connect(&socket, ClientOptions::named(name)).unwrap();
    let bus = connect("desk");
    let (out, asked) = std::sync::mpsc::channel();
    let (press, presses) = std::sync::mpsc::channel();
    notify_service(&bus, out, presses);
    let own = connect("ultar-devd");
    let endpoint = Daemon::register(&own).unwrap();
    let mut daemon = Daemon::start(rig.config(), Box::new(own.clone())).unwrap();
    daemon.ask_through(own).unwrap();
    let state = rig.state.clone();
    let daemon = std::thread::spawn(move || daemon.serve(&endpoint));
    Desk {
        control,
        state,
        bus,
        asked,
        press,
        daemon,
        _broker: broker,
        _rig: rig,
    }
}

impl Desk {
    fn kernel_says(&self, lines: &str) {
        // whoever reads the kernel's file gets one text whole, never the beginning of the next
        let next = self.control.with_extension("next");
        std::fs::write(&next, format!("pcie ask\n{lines}")).unwrap();
        std::fs::rename(&next, &self.control).unwrap();
        // the kernel's event wakes the daemon; here a call does
        self.bus.call(&External {}, WAIT).unwrap();
        self.bus.call(&External {}, WAIT).unwrap();
    }

    fn screen(&self, user: Option<&str>, locked: bool) {
        let state = SessionState {
            user: user.map(str::to_owned),
            signed_in: Vec::new(),
        };
        self.bus.publish(&LockStatus { locked }).unwrap();
        self.bus.publish(&state).unwrap();
    }

    fn pressed(&self, id: u64, action: &str) {
        self.press
            .send(Invoked {
                id,
                action: action.into(),
            })
            .unwrap();
        self.bus
            .publish(&InvokedHint {
                sender: "test.peer".into(),
            })
            .unwrap();
    }

    fn question(&self) -> u64 {
        match self.asked.recv_timeout(WAIT).unwrap() {
            Asked::Post(id, post) => {
                assert_eq!(post.title.key, "devd.external.title");
                assert_eq!(post.title.args, [TextArg::Verbatim("Example Dock".into())]);
                id
            }
            other => panic!("{other:?}"),
        }
    }

    /// Until the kernel's file starts with `line`.
    fn kernel_was_told(&self, line: &str) {
        let end = Instant::now() + WAIT;
        while !std::fs::read_to_string(&self.control)
            .unwrap()
            .starts_with(line)
        {
            assert!(Instant::now() < end, "{line} never came");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn a_yes_reaches_the_kernel_and_only_from_an_unlocked_screen() {
    let d = desk("external-yes");
    let states = d.bus.subscribe::<ExternalDevices>().unwrap();
    // at the sign-in screen and with a locked screen nobody is asked
    d.kernel_says(&format!("device {DOCK} waits 8087:5786 1 Example Dock\n"));
    d.screen(None, false);
    d.screen(Some("amal"), true);
    assert!(d.asked.recv_timeout(QUIET).is_err());
    d.screen(Some("amal"), false);
    let note = d.question();
    // locked before the button was pressed: the yes does not count, and it is asked again
    d.screen(Some("amal"), true);
    d.pressed(note, "allow");
    assert!(d.asked.recv_timeout(QUIET).is_err());
    assert!(std::fs::read_to_string(&d.control)
        .unwrap()
        .starts_with("pcie ask"));
    d.screen(Some("amal"), false);
    let note = d.question();
    d.pressed(note, "allow");
    d.kernel_was_told(&format!("allow {DOCK}\n"));
    let kept = std::fs::read_to_string(d.state.join("external.toml")).unwrap();
    assert!(kept.contains(DOCK) && kept.contains("Example Dock"));
    d.kernel_says(&format!(
        "allowed {DOCK}\ndevice {DOCK} on 8087:5786 1 Example Dock\n"
    ));
    // everybody who shows the list hears of it
    let on = |l: &ExternalDevices| l.devices.iter().any(|x| x.state == ExternalState::On);
    while !on(&states.recv_timeout(WAIT).unwrap()) {}
    assert!(d.asked.try_recv().is_err());
    // Settings takes it back
    let reply = d
        .bus
        .call(&ForbidExternal { id: DOCK.into() }, WAIT)
        .unwrap();
    assert_eq!(reply.refused, None);
    d.kernel_was_told(&format!("forbid {DOCK}\n"));
    let nobody = AllowExternal {
        id: "0000000000000009".into(),
    };
    let refused = d.bus.call(&nobody, WAIT).unwrap().refused.unwrap();
    assert_eq!(refused.kind, RefusalKind::UnknownDevice);
    assert_eq!(refused.reason, Text::key("devd.error.external-unknown"));
    d.bus.call(&Shutdown {}, WAIT).unwrap();
    d.daemon.join().unwrap().unwrap();
}

#[test]
fn a_question_goes_when_the_device_is_pulled() {
    let d = desk("external-pulled");
    d.screen(Some("amal"), false);
    d.kernel_says(&format!("device {DOCK} waits 8087:5786 1 Example Dock\n"));
    let note = d.question();
    d.kernel_says("");
    assert_eq!(d.asked.recv_timeout(WAIT).unwrap(), Asked::Dismiss(note));
    // a no is no reason to ask again while it stays plugged in
    d.kernel_says(&format!("device {DOCK} waits 8087:5786 1 Example Dock\n"));
    let note = d.question();
    d.pressed(note, "deny");
    let dock = format!("device {DOCK} waits 8087:5786 1 Example Dock\n");
    d.kernel_says(&(dock + "device 00000000000000aa on 1:1 3 \n"));
    assert!(d.asked.recv_timeout(QUIET).is_err());
    assert!(!d.state.join("external.toml").exists());
    d.bus.call(&Shutdown {}, WAIT).unwrap();
    d.daemon.join().unwrap().unwrap();
}
