//! End to end on Linux with the real pieces in one test process: the compositor (headless
//! phone-sized output), the bus broker, a launcher and an authentication service standing in
//! for the real ones, and the phone's two programs as clients on their own threads over
//! real sockets. The pointer and real fingers (injected into the compositor) tap the status
//! bar, the quick settings, the navigation bar and an app; the lock screen lifts the lock
//! only for the right password.

mod stand_ins;

use stand_ins::{auth, services};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::lock::{Lock, LockStatus};
use ultar_bus::messages::shell::ShellPerson;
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
const FALSCH: [u16; 6] = [33, 30, 38, 31, 46, 35];
const GEHEIM1: [u16; 7] = [34, 18, 35, 18, 23, 50, 2];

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
struct Seen {
    screen: Option<Screen>,
    dnd: bool,
    /// How many apps the home screen has, and whether there is a torch.
    apps: usize,
    torch: bool,
    shell: Vec<(Click, Rect)>,
    lock: Vec<(Click, Rect)>,
    field: Option<Rect>,
    lock_state: String,
    /// The password field takes keys (no wait after a wrong try), and how many it holds.
    ready: bool,
    typed: usize,
    recents: Vec<String>,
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

struct World {
    comp: Compositor,
    bus: PathBuf,
    socket: PathBuf,
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
    starts: Arc<Mutex<Vec<String>>>,
    threads: Vec<std::thread::JoinHandle<()>>,
    /// Whose session the lock screen starts with.
    user: Option<String>,
}

impl World {
    fn new(tag: &str) -> World {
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

    fn spawn_shell(&mut self) {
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

    fn spawn_lock(&mut self) {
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

    fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&mut World) -> bool) {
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
    fn finger(&mut self, from: (f32, f32), to: (f32, f32)) {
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
    fn finger_on(&mut self, click: &Click, lock: bool) {
        let r = self.place(click, lock);
        let at = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        self.finger(at, at);
    }

    fn rect(&self, click: &Click, lock: bool) -> Option<Rect> {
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

    fn tap(&mut self, click: &Click, lock: bool) {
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
    fn sign_in(&mut self, keys: &[u16]) {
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
    fn lock(&mut self) -> Option<bool> {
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
    fn until_the_services_are_known(&mut self) {
        self.until("the launcher's apps and the torch", |w| {
            let seen = w.seen.lock().unwrap();
            seen.apps == 5 && seen.torch
        });
    }

    fn screen(&self) -> Option<Screen> {
        self.seen.lock().unwrap().screen
    }

    fn key(&mut self, code: u16) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.input(InputEventKind::Key { code, state });
        }
        self.pump(30);
    }

    fn roles(&self) -> Vec<Role> {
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

#[test]
fn the_shell_shows_its_bars_and_home_and_every_tap_works() {
    let mut w = World::new("shell");
    w.spawn_shell();
    w.until("bars and home", |w| {
        let r = w.roles();
        r.iter().filter(|r| matches!(r, Role::Panel { .. })).count() == 2
            && r.contains(&Role::Background)
    });
    w.until("home", |w| w.screen() == Some(Screen::Home));
    // their answers move what is on the screen: no tap before
    w.until_the_services_are_known();
    // Status bar → quick settings as a sheet between the bars.
    w.tap(&Click::Status, false);
    w.until("quick settings", |w| w.screen() == Some(Screen::Quick));
    w.until("the sheet", |w| {
        w.roles().iter().any(|r| matches!(r, Role::Popup { .. }))
    });
    w.tap(&Click::Toggle(Toggle::Dnd), false);
    w.until("do not disturb on", |w| w.seen.lock().unwrap().dnd);
    // Torch (power service) and mobile data (radio service), as on the first Ultar phone.
    w.tap(&Click::Toggle(Toggle::Torch), false);
    w.until("torch on", |w| {
        w.starts.lock().unwrap().contains(&"torch=true".to_owned())
    });
    w.tap(&Click::Toggle(Toggle::MobileData), false);
    w.until("mobile data on", |w| {
        w.starts.lock().unwrap().contains(&"data=true".to_owned())
    });
    // Navigation bar: home closes the sheet.
    w.tap(&Click::Home, false);
    w.until("home again", |w| w.screen() == Some(Screen::Home));
    w.until("the sheet closed", |w| {
        !w.roles().iter().any(|r| matches!(r, Role::Popup { .. }))
    });
    // Recent apps and back.
    w.tap(&Click::Recents, false);
    w.until("recents", |w| w.screen() == Some(Screen::Recents));
    w.tap(&Click::Back, false);
    w.until("home after back", |w| w.screen() == Some(Screen::Home));
    an_apps_window_follows_the_shell(&mut w);
}

/// A phone has no pointer: a tap presses where the finger goes up, and a finger that moves
/// over nothing operable swipes, on the home screen and on the lock.
#[test]
fn fingers_alone_tap_and_swipe() {
    let mut w = World::new("fingers");
    w.spawn_shell();
    w.until("home", |w| w.screen() == Some(Screen::Home));
    w.until_the_services_are_known();
    w.finger_on(&Click::Status, false);
    w.until("quick settings", |w| w.screen() == Some(Screen::Quick));
    w.finger_on(&Click::Home, false);
    w.until("home again", |w| w.screen() == Some(Screen::Home));
    w.until("the sheet closed", |w| {
        !w.roles().iter().any(|r| matches!(r, Role::Popup { .. }))
    });
    // up over the free part of the home screen: the search
    w.finger((180.0, 520.0), (180.0, 300.0));
    w.until("the search", |w| w.screen() == Some(Screen::Search));

    let mut w = World::new("fingerlock");
    w.spawn_lock();
    assert_eq!(w.lock(), Some(true));
    w.until("locked", |w| w.comp.state.locked());
    w.until("the cover", |w| w.rect(&Click::Unlock, true).is_some());
    w.finger((180.0, 420.0), (180.0, 200.0));
    w.until("the sign-in", |w| w.seen.lock().unwrap().field.is_some());
}

/// The shell and the services start together: what a late service has to say is asked again.
#[test]
fn services_that_start_after_the_shell_are_asked_again() {
    let mut w = World::new("lateservices");
    w.spawn_shell();
    w.until("home", |w| w.screen() == Some(Screen::Home));
    assert!(!w.seen.lock().unwrap().torch);
    services(&w.bus, &w.stop, &w.starts);
    w.until_the_services_are_known();
}

/// An app's window: it shows in the recent apps; home puts it away; its icon brings it back.
fn an_apps_window_follows_the_shell(w: &mut World) {
    let socket = w.socket.clone();
    let stop = w.stop.clone();
    w.threads.push(std::thread::spawn(move || {
        let mut c = ultar_surface::client::Client::connect(&socket, "org.ultar.files").unwrap();
        let config = ultar_surface::client::WindowConfig::toplevel("notes.txt");
        let mut win = ultar_surface::client::Window::create(&mut c, &config).unwrap();
        while !stop.load(Ordering::SeqCst) {
            if let Ok(Some(e)) = c.next_event(Some(Duration::from_millis(20))) {
                if win.handle(&e) {
                    if let (ultar_surface::proto::Event::Configure(cf), true) = (&e, win.can_draw())
                    {
                        let px = vec![0x80u8; (cf.width * cf.height * 4) as usize];
                        let _ = win.present(&mut c, &px, (cf.width, cf.height), &[]);
                    }
                }
            }
        }
    }));
    w.until("the window in the recent apps", |w| {
        w.seen.lock().unwrap().recents.first().map(String::as_str) == Some("org.ultar.files")
    });
    w.tap(&Click::Home, false);
    w.until("the window put away", |w| {
        w.comp
            .state
            .windows
            .iter()
            .all(|x| x.state == ultar_surface::proto::WindowState::Minimized)
    });
    // Its icon brings the window back instead of starting the app again.
    w.tap(&Click::App("org.ultar.files".into()), false);
    w.until("the window in front again", |w| {
        w.comp
            .state
            .windows
            .iter()
            .any(|x| x.state != ultar_surface::proto::WindowState::Minimized)
    });
    assert!(!w.starts.lock().unwrap().contains(&"files".to_owned()));
    // An app without a window starts through the launcher (its one-part id).
    w.tap(&Click::Home, false);
    w.tap(&Click::App("org.ultar.settings".into()), false);
    w.until("settings started", |w| {
        w.starts.lock().unwrap().contains(&"settings".to_owned())
    });
}

#[test]
fn the_lock_screen_lifts_the_lock_only_for_the_right_password() {
    let mut w = World::new("lock");
    // the helper and voice control follow `lock.state` (SECURITY-AUDIT S-05)
    let follower = Client::connect(&w.bus, ClientOptions::named("helper")).unwrap();
    let said = follower.subscribe::<LockStatus>().unwrap();
    let mut heard = Vec::new();
    w.spawn_lock();
    assert_eq!(w.lock(), Some(true));
    w.until("locked", |w| w.comp.state.locked());
    w.until("lock.state locked", |_| {
        heard.extend(std::iter::from_fn(|| said.try_recv().ok().flatten()));
        heard.last() == Some(&LockStatus { locked: true })
    });
    w.tap(&Click::Unlock, true);
    w.until("the sign-in", |w| w.seen.lock().unwrap().field.is_some());
    // Wrong: still locked.
    w.sign_in(&FALSCH);
    w.until("the wrong password refused", |w| {
        w.seen.lock().unwrap().lock_state.contains("Some(Wrong)")
    });
    assert!(w.comp.state.locked(), "a wrong password does not unlock");
    // Right, after the wait.
    w.sign_in(&GEHEIM1);
    let start = Instant::now();
    while w.comp.state.locked() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "not unlocked: {}",
            w.seen.lock().unwrap().lock_state
        );
        w.pump(20);
    }
    w.until("lock.state unlocked", |_| {
        heard.extend(std::iter::from_fn(|| said.try_recv().ok().flatten()));
        heard.last() == Some(&LockStatus { locked: false })
    });
}

/// Locks and waits until the lock was there and opened by itself.
fn locked_and_opened(w: &mut World, then: impl FnOnce(&mut World)) {
    let follower = Client::connect(&w.bus, ClientOptions::named("helper")).unwrap();
    let said = follower.subscribe::<LockStatus>().unwrap();
    let mut heard = Vec::new();
    w.spawn_lock();
    assert!(w.lock().is_some(), "the lock program answers");
    then(w);
    w.until("locked and open again", |w| {
        heard.extend(std::iter::from_fn(|| said.try_recv().ok().flatten()));
        heard.contains(&LockStatus { locked: true }) && !w.comp.state.locked()
    });
}

/// A phone without any account (no installer ran): the lock opens by itself.
#[test]
fn a_phone_without_accounts_is_not_locked_out() {
    locked_and_opened(&mut World::new("noaccount"), |_| {});
}

/// The same when the authentication service is still starting while the lock comes up.
#[test]
fn a_phone_without_accounts_opens_once_the_authentication_service_answers() {
    locked_and_opened(&mut World::new("lateauth"), |w| {
        w.until("locked", |w| w.comp.state.locked());
        w.pump(500);
        assert!(w.comp.state.locked(), "no answer keeps it closed");
        auth(&w.bus, &w.stop, &[]);
    });
}

/// Two people (`docs/architecture/adr-personen.md`): the lock lifts only when the session service
/// lets the person in; after a session ended the other one is offered at once.
#[test]
fn the_lock_lifts_for_the_next_person_once_their_files_are_in_place() {
    use ultar_bus::messages::session::{SessionOutcome as O, SessionState};
    let mut w = World::new("persons");
    let (sessiond, session) = stand_ins::session(&w.bus, &w.stop);
    *session.answers.lock().unwrap() = vec![O::Files, O::Done, O::Done];
    w.spawn_lock();
    assert_eq!(w.lock(), Some(true));
    w.tap(&Click::Unlock, true);
    w.sign_in(&GEHEIM1);
    w.until("his files are not there", |w| {
        w.seen.lock().unwrap().lock_state.contains("Some(Files)")
    });
    assert!(w.comp.state.locked(), "the password alone lifts nothing");
    w.sign_in(&GEHEIM1);
    w.until("anas is in", |w| !w.comp.state.locked());
    // he signed out: no tap on the cover, the other person's name stands there
    assert_eq!(w.lock(), Some(true));
    sessiond.publish(&SessionState::default()).unwrap();
    w.sign_in(&GEHEIM1);
    w.until("leila's files are there", |_| {
        session.asked.lock().unwrap().len() == 3
    });
    // the shell still shows his home screen: nothing of it is seen before hers is there
    let start = Instant::now();
    w.pump(600);
    let early = start.elapsed() < Duration::from_secs(2);
    assert!(w.comp.state.locked() || !early, "her own home screen first");
    let shell = Client::connect(&w.bus, ClientOptions::named("shell")).unwrap();
    let user = Some("leila".to_owned());
    shell.publish(&ShellPerson { user }).unwrap();
    w.until("leila is in", |w| !w.comp.state.locked());
    assert_eq!(*session.asked.lock().unwrap(), ["anas", "anas", "leila"]);
}
