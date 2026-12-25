//! The system dialogs rest while nobody asks anything. A question, a display change that waits
//! for "keep?" and a call that rings start the program – with a real compositor (headless), so
//! that the question really stands on the screen and a key press answers it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{World, WAIT};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::call::{CallInfo, CallState, Direction, Media, Phase, Way};
use ultar_bus::messages::settings::{
    Get, GetReply, ItemInfo, ItemKind, ListReply, ListRequest, PanelInfo, PendingConfirmation,
    PendingReply, Revert, RiskInfo, ScopeInfo, SettingValue,
};
use ultar_bus::messages::sysdialog::{AskPermission, Decision, Permission};
use ultar_bus::{Client, Text};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState};
use ultar_surface::proto::Rights;
use ultar_svckit::testkit::wait_until;

const ESCAPE: u16 = 1;

/// A compositor in a thread of its own: what is on it, and the keyboard before it.
struct Screen {
    keys: Sender<u16>,
    windows: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn key(code: u16, state: KeyState) -> InputEvent {
    InputEvent {
        device: InputDeviceId(0),
        time_us: 0,
        kind: InputEventKind::Key { code, state },
    }
}

fn compose(listener: UnixListener, keys: &Receiver<u16>, windows: &AtomicUsize, stop: &AtomicBool) {
    let (own, _other) = UnixStream::pair().unwrap();
    let mut rights = RightsTable::default();
    let dialogs = Rights::SYSTEM_DIALOG.union(Rights::CALL_SCREEN);
    rights.grant(ultar_compositor::server::peer_of(&own).uid, dialogs);
    rights.grant(common::USER, dialogs);
    let config = Config {
        rights,
        inline_only: true,
        cursor: false,
        ..Config::default()
    };
    let screen = Box::new(Headless::new(&[(1280, 800)]));
    let mut comp = Compositor::new(config, screen, Box::new(MonotonicClock::default()));
    comp.set_listener(listener).unwrap();
    while !stop.load(Ordering::SeqCst) {
        for code in keys.try_iter() {
            comp.inject(&[key(code, KeyState::Pressed), key(code, KeyState::Released)]);
        }
        comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        windows.store(comp.state.scene().len(), Ordering::SeqCst);
    }
}

impl Screen {
    fn new(socket: &Path) -> Screen {
        let listener = UnixListener::bind(socket).unwrap();
        std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o666)).unwrap();
        let (keys, pressed) = channel();
        let (windows, stop) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let (on, ends) = (windows.clone(), stop.clone());
        let thread = std::thread::spawn(move || compose(listener, &pressed, &on, &ends));
        Screen {
            keys,
            windows,
            stop,
            thread: Some(thread),
        }
    }

    fn shows(&self, count: usize) -> bool {
        wait_until(WAIT, || self.windows.load(Ordering::SeqCst) == count)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.thread.take().map(std::thread::JoinHandle::join);
    }
}

fn start(others: &[&str]) -> (World, Screen) {
    let mut world = World::new("sysdialog", "system.sysdialog", others);
    let socket = world.at("compositor.sock");
    let screen = Screen::new(Path::new(&socket));
    let bus = world.socket("system.sysdialog");
    world.start("ultar-sysdialog", &["--compositor", &socket, "--bus", &bus]);
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        world.lines("start").is_empty(),
        "it does not start with the system"
    );
    (world, screen)
}

#[test]
fn a_question_starts_the_dialogs_and_is_answered_by_the_person() {
    let (world, screen) = start(&["system.audiod"]);
    for round in 1..=2 {
        let sound = world.client("system.audiod");
        let ask = AskPermission {
            app_id: "org.ultar.files".into(),
            app_name: "Dateien".into(),
            permission: Permission::Microphone,
            reason: None,
        };
        let asked = std::thread::spawn(move || sound.call(&ask, WAIT * 2));
        let pid = world.started(round);
        world.woken_by("by=system.audiod service=sysdialog");
        assert!(screen.shows(1), "the question stands on the screen");
        if round == 1 {
            world.memory(pid);
            // the person thinks: the question stays, and so does the program
            world.stays(1);
        }
        screen.keys.send(ESCAPE).unwrap();
        let reply = asked.join().unwrap().unwrap();
        assert_eq!(reply.decision, Decision::Deny);
        assert!(screen.shows(0));
        world.rests(round);
    }
}

/// A settings service with one display change that waits for "keep?" while `waits` is set; the
/// keys that were taken back.
fn settings(client: &Client, waits: Arc<AtomicBool>) -> Arc<Mutex<Vec<String>>> {
    let endpoint = client.register("settings").unwrap();
    let back: Arc<Mutex<Vec<String>>> = Arc::default();
    let taken = back.clone();
    let item = move |pending| ItemInfo {
        key: "display.edp-1.scale".into(),
        label: Text::key("x"),
        description: Text::key("x"),
        kind: ItemKind::Toggle,
        value: SettingValue::Integer(150),
        default: SettingValue::Integer(100),
        risk: RiskInfo::Safe,
        scope: ScopeInfo::DisplayCombination,
        writable: true,
        pending,
        template: false,
    };
    std::thread::spawn(move || {
        while let Ok(request) = endpoint.recv() {
            if request.decode::<ListRequest>().is_ok() {
                let panel = PanelInfo {
                    id: "display".into(),
                    title: Text::key("x"),
                    items: vec![item(waits.load(Ordering::SeqCst))],
                };
                let _ = request.reply(&ListReply {
                    panels: vec![panel],
                });
            } else if let Ok(revert) = request.decode::<Revert>() {
                taken.lock().unwrap().extend(revert.key);
                let _ = request.reply(&PendingReply { resolved: 1 });
            } else {
                let _ = request.respond::<Get>(|_| Ok(GetReply { value: None }));
            }
        }
    });
    back
}

/// The change is told once, before the program listens: it asks for what waits.
#[test]
fn a_display_change_that_waits_starts_the_dialogs() {
    let (world, screen) = start(&["system.settingsd"]);
    let service = world.client("system.settingsd");
    let back = settings(&service, Arc::new(AtomicBool::new(true)));
    let change = PendingConfirmation {
        key: "display.edp-1.scale".into(),
        value: SettingValue::Integer(150),
        previous: SettingValue::Integer(100),
        seconds: 15,
    };
    service.publish(&change).unwrap();
    world.started(1);
    world.woken_by("by=system.settingsd service=topic:settings.pending");
    assert!(screen.shows(1), "\"keep these settings?\"");
    screen.keys.send(ESCAPE).unwrap();
    assert!(wait_until(WAIT, || !back.lock().unwrap().is_empty()));
    assert_eq!(*back.lock().unwrap(), ["display.edp-1.scale"]);
}

#[test]
fn a_call_that_rings_starts_the_dialogs() {
    let (world, screen) = start(&["system.calld"]);
    let phone = world.client("system.calld");
    let state = |calls: Vec<CallInfo>| CallState {
        calls,
        ..CallState::default()
    };
    let rings = CallInfo {
        id: 7,
        way: Way::Ultar,
        direction: Direction::Incoming,
        number: "+4930123456".into(),
        name: Some("Amal".into()),
        phase: Phase::Ringing,
        media: Media::default(),
        encrypted: true,
        active_since_ms: None,
        safety: None,
        key_changed: false,
    };
    phone.publish(&state(vec![rings])).unwrap();
    world.started(1);
    world.woken_by("by=system.calld service=topic:call.state");
    assert!(screen.shows(1), "the band of the call");
    world.stays(1);
    phone.publish(&state(Vec::new())).unwrap();
    assert!(screen.shows(0));
    world.rests(1);
}
