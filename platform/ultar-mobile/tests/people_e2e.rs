//! The phone's shell and the people of the device, end to end (OFFEN-PLAN 1.6): the shell with the
//! real compositor (headless, the size of a phone) and the bus, apps as clients of their own.
//! Signing out waits for the apps: each is asked to close, the person is brought to those that ask
//! back, one after the other, and nothing ends before they decided. And what the phone kept before
//! it told people apart is the first administrator's.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::account_local::{LocalUser, LocalUsers, PictureInfo, UserKind};
use ultar_bus::messages::session::{SessionOutcome, SessionReply, SessionState, SignOut};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, PointerButton};
use ultar_mobile::click::Click;
use ultar_mobile::program::{shell, shell::ShellProgram, Options};
use ultar_surface::client::{Client as Screen, Window, WindowConfig};
use ultar_surface::proto::{Event, Rights, Role};
use ultar_ui::geom::Rect;

const W: u32 = 360;
const H: u32 = 760;
const LIMIT: Duration = Duration::from_secs(20);

/// An app with a window: how often it was asked to close, and whether it may.
struct App {
    asked: Arc<AtomicUsize>,
    saved: Arc<AtomicBool>,
}

/// Where the strip's buttons are.
type Strip = Option<(Rect, Rect)>;

struct World {
    comp: Compositor,
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    strip: Arc<Mutex<Strip>>,
    /// How many windows the shell knows.
    known: Arc<AtomicUsize>,
    /// How often the session service was asked to end the session.
    ended: Arc<AtomicUsize>,
    threads: Vec<std::thread::JoinHandle<()>>,
    _broker: Broker,
}

impl World {
    fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("umobile-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, _b) = UnixStream::pair().unwrap();
        let mut rights = RightsTable::default();
        rights.grant(ultar_compositor::server::peer_of(&a).uid, Rights::ALL);
        let config = Config {
            rights,
            inline_only: true,
            cursor: false,
            lang: ultar_ui::Lang::En,
            ..Config::default()
        };
        let screen = Box::new(Headless::new(&[(W, H)]));
        let mut comp = Compositor::new(config, screen, Box::new(MonotonicClock::default()));
        let listener = UnixListener::bind(dir.join("c.sock")).unwrap();
        comp.set_listener(listener).unwrap();
        let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&dir.join("bus.sock"), identity)
            .start()
            .unwrap();
        World {
            comp,
            dir,
            stop: Arc::default(),
            strip: Arc::default(),
            known: Arc::default(),
            ended: Arc::default(),
            threads: Vec::new(),
            _broker: broker,
        }
    }

    fn options(&self) -> Options {
        Options {
            compositor: self.dir.join("c.sock"),
            bus: Some(self.dir.join("bus.sock")),
            lang: ultar_ui::Lang::En,
            light: false,
            user: Some("anas".into()),
            state: Some(self.dir.join("state")),
        }
    }

    fn bus(&self) -> Client {
        Client::connect(&self.dir.join("bus.sock"), ClientOptions::named("test")).unwrap()
    }

    /// The session service: counts who asks it to end the session.
    fn serve_session(&mut self) {
        let client = self.bus();
        let endpoint = client.register("session").unwrap();
        let (stop, ended) = (self.stop.clone(), self.ended.clone());
        self.threads.push(std::thread::spawn(move || {
            let _client = client;
            while !stop.load(Ordering::SeqCst) {
                let Ok(request) = endpoint.recv_timeout(Duration::from_millis(20)) else {
                    continue;
                };
                request.decode::<SignOut>().unwrap();
                ended.fetch_add(1, Ordering::SeqCst);
                let outcome = SessionOutcome::Done;
                let _ = request.reply(&SessionReply { outcome });
            }
        }));
    }

    /// The shell on a thread of its own; what is sent is tapped.
    fn shell(&mut self) -> Sender<Click> {
        let (options, stop) = (self.options(), self.stop.clone());
        let (strip, known) = (self.strip.clone(), self.known.clone());
        let (clicks, taps) = channel();
        self.threads.push(std::thread::spawn(move || {
            let mut app = ShellProgram::start(&options).unwrap();
            while !stop.load(Ordering::SeqCst) {
                for click in taps.try_iter() {
                    app.click(click);
                }
                app.turn().unwrap();
                known.store(app.model.windows.len(), Ordering::SeqCst);
                let stay = app.locate(&Click::Stay);
                *strip.lock().unwrap() = stay.zip(app.locate(&Click::Anyway));
            }
        }));
        clicks
    }

    /// An app shows its window; `asks`: with unsaved work, so it stays until that is saved.
    fn app(&mut self, id: &'static str, asks: bool) -> App {
        let (socket, stop) = (self.dir.join("c.sock"), self.stop.clone());
        let app = App {
            asked: Arc::default(),
            saved: Arc::new(AtomicBool::new(!asks)),
        };
        let (asked, saved) = (app.asked.clone(), app.saved.clone());
        let before = self.windows().len();
        self.threads.push(std::thread::spawn(move || {
            let mut c = Screen::connect(&socket, id).unwrap();
            let mut win = Window::create(&mut c, &WindowConfig::toplevel(id)).unwrap();
            let mut closing = false;
            while !(stop.load(Ordering::SeqCst) || closing && saved.load(Ordering::SeqCst)) {
                let Ok(Some(e)) = c.next_event(Some(Duration::from_millis(20))) else {
                    continue;
                };
                if !win.handle(&e) {
                    continue;
                }
                if let (Event::Configure(cf), true) = (&e, win.can_draw()) {
                    let px = vec![0x80u8; (cf.width * cf.height * 4) as usize];
                    let _ = win.present(&mut c, &px, (cf.width, cf.height), &[]);
                }
                if win.close_requested() {
                    asked.fetch_add(1, Ordering::SeqCst);
                    closing = true;
                    win.keep_open();
                }
            }
        }));
        self.until("its window", |w| w.windows().len() > before);
        app
    }

    /// The apps' windows from the bottom to the top.
    fn windows(&self) -> Vec<String> {
        let state = &self.comp.state;
        let surfaces = state.windows.iter().filter_map(|w| state.surface(w.key));
        surfaces.map(|s| s.title.clone()).collect()
    }

    /// The app the person sees (its window has the keyboard).
    fn in_front(&self) -> Option<String> {
        let state = &self.comp.state;
        let front = state.windows.iter().rev().find(|w| w.visible())?;
        state.surface(front.key).map(|s| s.title.clone())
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
            let there = self.windows();
            assert!(start.elapsed() < LIMIT, "in vain: {what}; {there:?}");
            self.comp.dispatch(Some(Duration::from_millis(10))).unwrap();
        }
        self.pump(60);
    }

    /// The shell knows every window there is.
    fn until_known(&mut self) {
        self.until("the shell knows them", |w| {
            w.known.load(Ordering::SeqCst) == w.windows().len()
        });
    }

    /// The strip stands in front of the app.
    fn strip_shown(&self) -> bool {
        let strip = *self.strip.lock().unwrap();
        strip.is_some_and(|(stay, _)| {
            let (state, at) = (&self.comp.state, stay.center());
            let hit = state.hit_test(f64::from(at.x), f64::from(at.y));
            let role = hit.and_then(|(key, ..)| state.surface(key).map(|s| s.role));
            matches!(role, Some(Role::Popup { .. }))
        })
    }

    /// A tap on "Stay" or "anyway".
    fn tap_strip(&mut self, anyway: bool) {
        self.until("the strip", |w| w.strip_shown());
        let (stay, go) = self.strip.lock().unwrap().unwrap();
        let at = if anyway { go } else { stay }.center();
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0) as u16;
        let (x, y) = (abs(at.x, W), abs(at.y, H));
        let down = |pressed| InputEventKind::PointerButton {
            button: PointerButton::Primary,
            pressed,
        };
        for kind in [
            InputEventKind::PointerAbsolute { x, y },
            down(true),
            down(false),
        ] {
            let device = InputDeviceId(0);
            let time_us = 0;
            self.comp.inject(&[InputEvent {
                device,
                time_us,
                kind,
            }]);
            self.pump(40);
        }
        self.until("the strip goes", |w| w.strip.lock().unwrap().is_none());
    }

    fn ended(&self) -> usize {
        self.ended.load(Ordering::SeqCst)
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
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn times(app: &App) -> usize {
    app.asked.load(Ordering::SeqCst)
}

/// Taps "Sign out" and, as the open apps are named first, "Sign out" there.
fn sign_out(w: &mut World, shell: &Sender<Click>) {
    w.until_known();
    for click in [Click::Power, Click::SignOut, Click::SignOut] {
        shell.send(click).unwrap();
    }
}

#[test]
fn signing_out_brings_the_person_to_each_app_with_unsaved_work() {
    let mut w = World::new("leave");
    w.serve_session();
    let shell = w.shell();
    let editor = w.app("org.ultar.editor", true);
    let sheet = w.app("org.ultar.sheet", true);
    let files = w.app("org.ultar.files", false);
    sign_out(&mut w, &shell);
    // what has nothing to ask closes; the topmost of the others is in front, and nothing ended
    w.until("the files close", |w| w.windows().len() == 2);
    w.until("the strip", |w| w.strip_shown());
    assert_eq!((times(&files), times(&editor), times(&sheet)), (1, 1, 1));
    assert_eq!(w.in_front(), Some("org.ultar.editor".into()));
    assert_eq!(w.ended(), 0);
    // that one is saved: the other question comes to the front, though its window lay behind
    editor.saved.store(true, Ordering::SeqCst);
    w.until("the sheet in front", |w| {
        w.windows() == ["org.ultar.sheet"] && w.in_front().is_some() && w.strip_shown()
    });
    // the person stays: nothing ends, however long it takes
    w.tap_strip(false);
    w.pump(1500);
    assert_eq!((w.ended(), w.windows().len(), times(&sheet)), (0, 1, 1));
    // once more: asked again, saved, signed out – once
    sign_out(&mut w, &shell);
    w.until("asked again", |_| times(&sheet) == 2);
    sheet.saved.store(true, Ordering::SeqCst);
    w.until("the session ends", |w| w.ended() == 1);
    w.pump(600);
    assert_eq!((w.ended(), w.windows().len()), (1, 0));
}

#[test]
fn anyway_ends_the_session_with_the_app_still_open() {
    let mut w = World::new("anyway");
    w.serve_session();
    let shell = w.shell();
    let editor = w.app("org.ultar.editor", true);
    // it was put away: its question would stand where nobody looks
    w.until_known();
    shell.send(Click::Home).unwrap();
    w.until("the home screen", |w| w.in_front().is_none());
    sign_out(&mut w, &shell);
    w.until("the editor in front", |w| w.in_front().is_some());
    assert_eq!(w.ended(), 0);
    w.tap_strip(true);
    w.until("the session ends", |w| w.ended() == 1);
    assert_eq!(
        (times(&editor), w.windows().len()),
        (1, 1),
        "it was asked once"
    );
}

fn account(name: &str, uid: u32, kind: UserKind) -> LocalUser {
    LocalUser {
        name: name.into(),
        uid,
        display_name: name.into(),
        kind,
        picture: PictureInfo::default(),
        auto_login: false,
        current: false,
        can_sign_in: true,
    }
}

/// The arrangement of a phone from before 1.6 lies in no person's folder. The second account comes
/// in front first and does not get it; the first administrator finds it.
#[test]
fn the_home_screen_from_before_is_the_first_administrators() {
    let mut w = World::new("before");
    let state = w.dir.join("state");
    let own = |name: &str| state.join(name).join("home");
    std::fs::create_dir_all(state.join("default")).unwrap();
    std::fs::write(own("default"), "ULTAR-HOME 1\napp org.ultar.camera\n").unwrap();
    let bus = w.bus();
    let front = |name: &str| {
        let user = Some(name.to_owned());
        let signed_in = vec![name.to_owned()];
        bus.publish(&SessionState { user, signed_in }).unwrap();
    };
    front("leila");
    let users = vec![
        account("leila", 1002, UserKind::Administrator),
        account("anas", 1000, UserKind::Administrator),
        account("omar", 1001, UserKind::Standard),
    ];
    bus.publish(&LocalUsers {
        users,
        ..LocalUsers::default()
    })
    .unwrap();
    let (mut options, stop) = (w.options(), w.stop.clone());
    options.user = Some("leila".into());
    w.threads.push(std::thread::spawn(move || {
        shell::run(&options, &|| stop.load(Ordering::SeqCst)).unwrap();
    }));
    w.pump(1500);
    assert!(
        !own("leila").exists() && own("default").exists(),
        "not hers"
    );
    front("anas");
    let there = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
    w.until("it is his", |_| {
        there(&own("anas")).contains("org.ultar.camera")
    });
    assert!(!state.join("default").exists());
    front("leila");
    w.pump(1500);
    assert!(!own("leila").exists() && own("anas").exists());
}
