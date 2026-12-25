//! The phone of `e2e.rs`: the compositor, the bus with the services standing in for the real ones,
//! the phone's two programs on threads of their own, and the pointer and fingers that work them.

use super::stand_ins::{auth, services};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::lock::Lock;
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_lock_core::Stage;
use ultar_mobile::click::Click;
use ultar_mobile::model::quick::Toggle;
use ultar_mobile::model::Screen;
use ultar_mobile::program::{lock::LockProgram, shell::ShellProgram, Options};
use ultar_surface::proto::{Rights, Role};
use ultar_svckit::testkit::{wait_until, WAIT};
use ultar_ui::geom::Rect;

const W: u32 = 360;
const H: u32 = 760;
/// "falsch" and "geheim1" as key codes (US layout).
pub const FALSCH: [u16; 6] = [33, 30, 38, 31, 46, 35];
pub const GEHEIM1: [u16; 7] = [34, 18, 35, 18, 23, 50, 2];

fn now_ms() -> u64 {
    let since = std::time::SystemTime::UNIX_EPOCH.elapsed();
    since.map_or(0, |d| d.as_millis() as u64)
}

fn my_uid() -> u32 {
    let (a, _b) = UnixStream::pair().unwrap();
    ultar_compositor::server::peer_of(&a).uid
}

/// What the test sees of the programs' threads.
#[derive(Default)]
pub struct Seen {
    pub screen: Option<Screen>,
    pub dnd: bool,
    /// How many apps the home screen has, and whether there is a torch.
    pub apps: usize,
    pub torch: bool,
    pub shell: Vec<(Click, Rect)>,
    pub lock: Vec<(Click, Rect)>,
    pub field: Option<Rect>,
    pub lock_state: String,
    /// The password field takes keys (no wait after a wrong try), and how many it holds.
    pub ready: bool,
    pub typed: usize,
    pub recents: Vec<String>,
}

const SHELL_CLICKS: [Click; 8] = [
    Click::Status,
    Click::Toggle(Toggle::Dnd),
    Click::Toggle(Toggle::Torch),
    Click::Toggle(Toggle::MobileData),
    Click::Home,
    Click::Recents,
    Click::Back,
    Click::Search,
];

pub struct World {
    pub comp: Compositor,
    pub bus: PathBuf,
    pub socket: PathBuf,
    pub stop: Arc<AtomicBool>,
    pub seen: Arc<Mutex<Seen>>,
    pub starts: Arc<Mutex<Vec<String>>>,
    pub threads: Vec<std::thread::JoinHandle<()>>,
    /// Whose session the lock screen starts with.
    pub user: Option<String>,
}

impl World {
    pub fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("umobile-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut rights = RightsTable::default();
        rights.grant(my_uid(), Rights::ALL);
        let config = Config {
            rights,
            inline_only: true,
            cursor: false,
            layouts: vec![ultar_compositor::keymap::Layout::English],
            lang: ultar_ui::Lang::En,
            ..Config::default()
        };
        let mut comp = Compositor::new(
            config,
            Box::new(Headless::new(&[(W, H)])),
            Box::new(MonotonicClock::default()),
        );
        let socket = dir.join("c.sock");
        comp.set_listener(UnixListener::bind(&socket).unwrap())
            .unwrap();
        let bus = dir.join("bus.sock");
        let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&bus, identity)
            .start()
            .unwrap();
        std::mem::forget(broker);
        let stop = Arc::new(AtomicBool::new(false));
        let starts = Arc::new(Mutex::new(Vec::new()));
        if tag != "lateservices" {
            services(&bus, &stop, &starts);
        }
        match tag {
            "lateauth" => {}
            "noaccount" => auth(&bus, &stop, &[]),
            "persons" => auth(&bus, &stop, &["anas", "leila"]),
            _ => auth(&bus, &stop, &["anas"]),
        }
        World {
            comp,
            bus,
            socket,
            stop,
            seen: Arc::new(Mutex::new(Seen::default())),
            starts,
            threads: Vec::new(),
            user: (tag != "persons").then(|| "anas".into()),
        }
    }

    fn options(&self) -> Options {
        Options {
            compositor: self.socket.clone(),
            bus: Some(self.bus.clone()),
            lang: ultar_ui::Lang::En,
            light: false,
            user: self.user.clone(),
            state: None,
        }
    }

    pub fn spawn_shell(&mut self) {
        let (options, stop, seen) = (self.options(), self.stop.clone(), self.seen.clone());
        self.threads.push(std::thread::spawn(move || {
            let mut app = ShellProgram::start(&options).unwrap();
            while !stop.load(Ordering::SeqCst) {
                if app.turn().is_err() {
                    break;
                }
                let mut s = seen.lock().unwrap();
                s.screen = Some(app.model.screen);
                s.dnd = app.model.quick.is_on(Toggle::Dnd);
                s.apps = app.model.launcher.apps.len();
                s.torch = app.model.hardware.torch;
                s.recents = app.model.recents.clone();
                s.shell = SHELL_CLICKS
                    .iter()
                    .chain(
                        [
                            Click::App("org.ultar.files".into()),
                            Click::App("org.ultar.settings".into()),
                        ]
                        .iter(),
                    )
                    .filter_map(|c| app.locate(c).map(|r| (c.clone(), r)))
                    .collect();
            }
        }));
    }

    pub fn spawn_lock(&mut self) {
        let (options, stop, seen) = (self.options(), self.stop.clone(), self.seen.clone());
        self.threads.push(std::thread::spawn(move || {
            let mut app = LockProgram::start(&options).unwrap();
            while !stop.load(Ordering::SeqCst) {
                // over before the turn, and no new wait in it: the turn has shown the open field
                let (over, wait) = (app.state.wait_ms(now_ms()) == 0, app.state.retry_until_ms);
                if app.turn().is_err() {
                    break;
                }
                let mut s = seen.lock().unwrap();
                s.ready = over
                    && wait == app.state.retry_until_ms
                    && app.state.stage == Stage::SignIn
                    && app.state.user.is_some();
                s.typed = app.typed();
                s.lock = [Click::Unlock, Click::Submit]
                    .iter()
                    .filter_map(|c| app.locate(c).map(|r| (c.clone(), r)))
                    .collect();
                s.field = app.field();
                s.lock_state = format!(
                    "{:?} {:?} typed {}",
                    app.state.stage,
                    app.state.error,
                    app.typed()
                );
            }
        }));
    }

    pub fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    pub fn until(&mut self, what: &str, mut done: impl FnMut(&mut World) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "timed out waiting for: {what}; {}",
                self.what_is_there()
            );
            self.comp.dispatch(Some(Duration::from_millis(10))).unwrap();
        }
        self.pump(60);
    }

    /// The screen, the surfaces and the windows, for a test that waited in vain.
    fn what_is_there(&self) -> String {
        let windows = self
            .comp
            .state
            .windows
            .iter()
            .map(|w| (w.state, w.visible()));
        let seen = self.seen.lock().unwrap();
        format!(
            "{:?}, layers {:?}, windows {:?}, places {:?}, recents {:?}, lock {} typed {}",
            seen.screen,
            self.roles(),
            windows.collect::<Vec<_>>(),
            seen.shell,
            seen.recents,
            seen.lock_state,
            seen.typed
        )
    }

    fn input(&mut self, kind: InputEventKind) {
        self.comp.inject(&[InputEvent {
            device: InputDeviceId(0),
            time_us: 0,
            kind,
        }]);
    }

    fn tap_at(&mut self, x: f32, y: f32) {
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0).clamp(0.0, 65535.0) as u16;
        self.input(InputEventKind::PointerAbsolute {
            x: abs(x, W),
            y: abs(y, H),
        });
        self.pump(40);
        for pressed in [true, false] {
            self.input(InputEventKind::PointerButton {
                button: PointerButton::Primary,
                pressed,
            });
            self.pump(40);
        }
    }

    /// A finger comes down at `from`, moves to `to` and goes up there (no pointer anywhere).
    pub fn finger(&mut self, from: (f32, f32), to: (f32, f32)) {
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0).clamp(0.0, 65535.0) as u16;
        let ((x, y), slot) = ((abs(from.0, W), abs(from.1, H)), 2);
        self.input(InputEventKind::TouchDown { slot, x, y });
        self.pump(40);
        let (x, y) = (abs(to.0, W), abs(to.1, H));
        self.input(InputEventKind::TouchMove { slot, x, y });
        self.pump(40);
        self.input(InputEventKind::TouchUp { slot });
        self.pump(40);
    }

    /// Taps `click` with a finger once it is in front.
    pub fn finger_on(&mut self, click: &Click, lock: bool) {
        let r = self.place(click, lock);
        let at = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        self.finger(at, at);
    }

    pub fn rect(&self, click: &Click, lock: bool) -> Option<Rect> {
        let s = self.seen.lock().unwrap();
        let list = if lock { &s.lock } else { &s.shell };
        list.iter().find(|(c, _)| c == click).map(|(_, r)| *r)
    }

    /// Where `click` is, once it is in front.
    fn place(&mut self, click: &Click, lock: bool) -> Rect {
        self.until(&format!("{click:?} shown and in front"), |w| {
            w.rect(click, lock).is_some_and(|r| w.in_front(click, r))
        });
        self.rect(click, lock).unwrap()
    }

    pub fn tap(&mut self, click: &Click, lock: bool) {
        let r = self.place(click, lock);
        self.tap_at(r.x + r.w / 2.0, r.y + r.h / 2.0);
    }

    /// A finger in the middle of `r` reaches the surface that shows `click`: the program may
    /// already know where it is while a window or a sheet still covers it.
    fn in_front(&self, click: &Click, r: Rect) -> bool {
        let at = (f64::from(r.x + r.w / 2.0), f64::from(r.y + r.h / 2.0));
        let state = &self.comp.state;
        let hit = state.hit_test(at.0, at.1);
        let Some(role) = hit.and_then(|(key, ..)| state.surface(key).map(|s| s.role)) else {
            return false;
        };
        match click {
            Click::Unlock | Click::Submit => role == Role::Lock,
            Click::App(_) | Click::Search => role == Role::Background,
            Click::Toggle(_) => matches!(role, Role::Popup { .. }),
            // the bars; an open sheet has its own way home and back
            _ => matches!(role, Role::Panel { .. } | Role::Popup { .. }),
        }
    }

    /// Types `keys` into the open password field and submits them.
    pub fn sign_in(&mut self, keys: &[u16]) {
        self.until("the field open", |w| w.seen.lock().unwrap().ready);
        for code in keys {
            self.key(*code);
        }
        self.until("the password typed", |w| {
            w.seen.lock().unwrap().typed == keys.len()
        });
        self.key(28);
    }

    /// Asks for the lock as the shell does, once the lock program serves it; what it answered.
    pub fn lock(&mut self) -> Option<bool> {
        let bus = self.bus.clone();
        let caller = std::thread::spawn(move || {
            let client = Client::connect(&bus, ClientOptions::named("shell")).unwrap();
            let mut last = Err(BusError::Timeout);
            wait_until(WAIT, || {
                last = client.call(&Lock {}, Duration::from_secs(10));
                !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
            });
            last.ok().map(|r| r.locked)
        });
        while !caller.is_finished() {
            self.pump(20);
        }
        caller.join().unwrap()
    }

    /// The launcher's five apps and the torch of the power service are on the screen.
    pub fn until_the_services_are_known(&mut self) {
        self.until("the launcher's apps and the torch", |w| {
            let seen = w.seen.lock().unwrap();
            seen.apps == 5 && seen.torch
        });
    }

    pub fn screen(&self) -> Option<Screen> {
        self.seen.lock().unwrap().screen
    }

    fn key(&mut self, code: u16) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.input(InputEventKind::Key { code, state });
        }
        self.pump(30);
    }

    pub fn roles(&self) -> Vec<Role> {
        let c = &self.comp;
        c.state
            .layers
            .iter()
            .filter_map(|k| c.state.surface(*k).map(|s| s.role))
            .collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let start = Instant::now();
            while !t.is_finished() && start.elapsed() < Duration::from_secs(5) {
                let _ = self.comp.dispatch(Some(Duration::from_millis(10)));
            }
            let _ = t.join();
        }
    }
}
