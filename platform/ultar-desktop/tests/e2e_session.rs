//! Changing persons at the lock screen, end to end on Linux: the real compositor (headless
//! output), the real bus and the real lock screen program; stand-ins for the authentication and
//! the session service (`docs/archiv/architecture/adr-personen.md`). A right password alone does not
//! lift the lock – only the session service's yes, once the person's files are in place; after a
//! session ended the others are offered; a restarted lock screen knows whose session it locks.

use std::collections::VecDeque;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::auth::{
    Outcome as AuthOutcome, UserInfo, Users, UsersReply, Verify, VerifyReply, SERVICE as AUTH,
};
use ultar_bus::messages::lock::Lock;
use ultar_bus::messages::session::{SessionOutcome, SessionReply, SessionState, SignedIn};
use ultar_bus::messages::settings::{Changed, SettingValue};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::keymap::Layout;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::lock::{LockApp, APP_ID};
use ultar_desktop::app::Options;
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState};
use ultar_surface::proto::Rights;

/// What the session service was asked, and what it answers how late.
#[derive(Default)]
struct Session {
    asked: Vec<String>,
    answers: VecDeque<(u64, SessionOutcome)>,
}

struct World {
    comp: Compositor,
    options: Options,
    bus: PathBuf,
    _broker: Broker,
    stop: Arc<AtomicBool>,
    session: Arc<Mutex<Session>>,
    sessiond: Client,
}

/// Two accounts with the same password ("geheim1").
fn fake_auth(client: Client, stop: &AtomicBool) {
    let endpoint = client.register(AUTH).unwrap();
    let user = |name: &str| UserInfo {
        name: name.into(),
        display_name: name.into(),
        has_pin: false,
        admin: name == "anas",
    };
    while !stop.load(Ordering::SeqCst) {
        let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
            continue;
        };
        if request.decode::<Users>().is_ok() {
            let users = vec![user("anas"), user("leila")];
            let _ = request.reply(&UsersReply { users });
        } else if let Ok(v) = request.decode::<Verify>() {
            let outcome = if v.secret.expose() == "geheim1" {
                AuthOutcome::Granted
            } else {
                AuthOutcome::Denied { retry_after_ms: 0 }
            };
            let _ = request.reply(&VerifyReply { outcome });
        }
    }
}

fn fake_session(client: Client, stop: &AtomicBool, session: &Mutex<Session>) {
    let endpoint = client.register("session").unwrap();
    while !stop.load(Ordering::SeqCst) {
        let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
            continue;
        };
        let Ok(call) = request.decode::<SignedIn>() else {
            let _ = request.fail(ultar_bus::ErrorCode::UnknownMethod);
            continue;
        };
        let (late, outcome) = {
            let mut session = session.lock().unwrap();
            session.asked.push(call.user.clone());
            session.answers.pop_front().expect("asked once more")
        };
        std::thread::sleep(Duration::from_millis(late));
        if outcome == SessionOutcome::Done {
            client.publish(&in_front(Some(&call.user))).unwrap();
        }
        let _ = request.reply(&SessionReply { outcome });
    }
}

fn in_front(user: Option<&str>) -> SessionState {
    SessionState {
        user: user.map(str::to_owned),
        signed_in: user.into_iter().map(str::to_owned).collect(),
    }
}

fn world(tag: &str) -> World {
    let dir = std::env::temp_dir().join(format!("udesk-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (a, _b) = UnixStream::pair().unwrap();
    let mut rights = RightsTable::default();
    rights.grant(ultar_compositor::server::peer_of(&a).uid, Rights::ALL);
    let config = Config {
        rights,
        inline_only: true,
        cursor: false,
        layouts: vec![Layout::English],
        lang: ultar_ui::Lang::En,
        ..Config::default()
    };
    let output = Box::new(Headless::new(&[(1280, 800)]));
    let mut comp = Compositor::new(config, output, Box::new(MonotonicClock::default()));
    let socket = dir.join("c.sock");
    comp.set_listener(UnixListener::bind(&socket).unwrap())
        .unwrap();
    let bus = dir.join("bus.sock");
    let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&bus, identity)
        .start()
        .unwrap();
    let client = |name: &str| Client::connect(&bus, ClientOptions::named(name)).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let session = Arc::new(Mutex::new(Session::default()));
    let (auth, stop1) = (client("authd"), stop.clone());
    std::thread::spawn(move || fake_auth(auth, &stop1));
    let sessiond = client("sessiond");
    sessiond.publish(&in_front(None)).unwrap();
    let (serving, stop2, shared) = (sessiond.clone(), stop.clone(), session.clone());
    std::thread::spawn(move || fake_session(serving, &stop2, &shared));
    let options = Options {
        compositor: socket,
        bus: Some(bus.clone()),
        lang: ultar_i18n::Lang::En,
        light: false,
        bar: None,
        state: None,
        desk_folder: None,
        areas: None,
    };
    World {
        comp,
        options,
        bus,
        _broker: broker,
        stop,
        session,
        sessiond,
    }
}

// Key codes (English layout).
const SPACE: u16 = 57;
const ENTER: u16 = 28;
const GEHEIM1: [u16; 7] = [34, 18, 35, 18, 23, 50, 2];
const LEILA: [u16; 5] = [38, 18, 23, 38, 30];

/// A running lock screen program.
struct Screen {
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<String>,
}

impl World {
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Compositor) -> bool) {
        let start = Instant::now();
        while !done(&mut self.comp) {
            assert!(start.elapsed() < Duration::from_secs(20), "waiting: {what}");
            self.comp.dispatch(Some(Duration::from_millis(10))).unwrap();
        }
    }

    fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn keys(&mut self, codes: &[u16]) {
        for code in codes {
            for state in [KeyState::Pressed, KeyState::Released] {
                self.comp.inject(&[InputEvent {
                    device: InputDeviceId(0),
                    time_us: 0,
                    kind: InputEventKind::Key { code: *code, state },
                }]);
            }
            self.pump(30);
        }
    }

    fn password(&mut self) {
        self.keys(&GEHEIM1);
        self.keys(&[ENTER]);
    }

    fn screen(&mut self) -> Screen {
        let stop = Arc::new(AtomicBool::new(false));
        let (options, ends) = (self.options.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            let clock = Arc::new(ultar_desktop::model::time::SystemClock::default());
            let mut app = LockApp::start(&options, None, clock).unwrap();
            let _ = app.run(&|| ends.load(Ordering::SeqCst));
            format!("{app:?}")
        });
        self.until("the lock screen", |c| {
            let mut clients = c.state.clients.values();
            clients.any(|x| x.hello && x.app_id == APP_ID)
        });
        Screen { stop, thread }
    }

    /// Ends the program; its last state.
    fn end(&mut self, screen: Screen) -> String {
        screen.stop.store(true, Ordering::SeqCst);
        while !screen.thread.is_finished() {
            self.pump(10);
        }
        screen.thread.join().unwrap()
    }

    /// The session service locks the screen (`lock.lock`).
    fn lock(&mut self) {
        let bus = self.bus.clone();
        let caller = std::thread::spawn(move || {
            let client = Client::connect(&bus, ClientOptions::named("caller")).unwrap();
            client.call(&Lock {}, Duration::from_secs(10)).unwrap()
        });
        self.until("locked", |c| c.state.locked());
        while !caller.is_finished() {
            self.pump(10);
        }
        assert!(caller.join().unwrap().locked);
    }

    fn answers(&self, late: u64, outcome: SessionOutcome) {
        let mut session = self.session.lock().unwrap();
        session.answers.push_back((late, outcome));
    }

    fn asked(&mut self, users: &[&str]) {
        let session = self.session.clone();
        self.until("the session service is asked", |_| {
            session.lock().unwrap().asked.len() >= users.len()
        });
        let asked = std::mem::take(&mut self.session.lock().unwrap().asked);
        assert_eq!(asked, users);
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

#[test]
fn the_lock_lifts_for_the_next_person_once_their_files_are_in_place() {
    let mut w = world("persons");
    let screen = w.screen();
    w.lock();
    // a right password, and the session service takes its time: still locked
    w.answers(900, SessionOutcome::Done);
    w.keys(&[SPACE]);
    w.password();
    w.asked(&["anas"]);
    w.pump(500);
    assert!(w.comp.state.locked(), "the password alone lifts nothing");
    w.until("anas is in", |c| !c.state.locked());
    // he signs out: locked, then his session ends; the other person is offered at once – no
    // key wakes the cover, the password goes straight into her field
    w.lock();
    w.sessiond.publish(&in_front(None)).unwrap();
    w.pump(600);
    w.answers(0, SessionOutcome::Files);
    w.password();
    w.asked(&["leila"]);
    w.pump(500);
    assert!(w.comp.state.locked(), "without her files nobody comes in");
    w.answers(0, SessionOutcome::Done);
    w.password();
    w.until("leila is in", |c| !c.state.locked());
    w.asked(&["leila"]);
    // her session is locked and the lock screen starts again: it knows whose session it is
    w.lock();
    let before = w.end(screen);
    assert!(before.contains("owner: Some(\"leila\")"), "{before}");
    let screen = w.screen();
    w.until("the new lock screen", |c| c.state.lock_surface().is_some());
    w.pump(300);
    w.answers(0, SessionOutcome::Done);
    w.keys(&[SPACE]);
    w.password();
    w.asked(&["leila"]);
    w.until("leila is back", |c| !c.state.locked());
    w.end(screen);
}

/// `users.list_on_login` off: the accounts are not shown, and whoever has one types its name.
#[test]
fn where_the_accounts_are_not_listed_everybody_comes_in_by_name() {
    let mut w = world("names");
    let screen = w.screen();
    // (locked by its own service: from then on it hears what is published)
    w.lock();
    let settingsd = Client::connect(&w.bus, ClientOptions::named("settingsd")).unwrap();
    let (key, value) = ("users.list_on_login".to_owned(), SettingValue::Flag(false));
    settingsd.publish(&Changed { key, value }).unwrap();
    w.pump(300);
    w.answers(0, SessionOutcome::Done);
    w.keys(&[SPACE]);
    // the caret waits in the field for the name; Enter leads on to the password
    w.keys(&LEILA);
    w.keys(&[ENTER]);
    w.password();
    w.asked(&["leila"]);
    w.until("leila is in", |c| !c.state.locked());
    w.end(screen);
}

/// The session service refuses whoever is not the person in front (S-1): still locked, and the
/// lock screen says why.
#[test]
fn a_right_password_of_somebody_else_lifts_nothing() {
    let mut w = world("other");
    let screen = w.screen();
    w.lock();
    w.answers(0, SessionOutcome::Occupied);
    w.keys(&[SPACE]);
    w.password();
    w.asked(&["anas"]);
    w.pump(600);
    assert!(w.comp.state.locked());
    let state = w.end(screen);
    assert!(state.contains("error: Some(OtherUser)"), "{state}");
}
