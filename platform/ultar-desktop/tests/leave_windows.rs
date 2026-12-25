//! End to end: "Sign out" in the power menu waits for the open windows. The real compositor
//! (headless), the real shell, a stand-in session service and two apps over real sockets. After
//! the shell's question one closes its window when it is asked to, the other keeps it as an app
//! with unsaved work does. Nobody is signed out before the second window is gone too.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ultar_bus::messages::session::{SessionOutcome, SessionReply, SessionState, SignOut};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::{desktop::DesktopApp, Options};
use ultar_desktop::model::{leave, Open};
use ultar_desktop::view::Target;
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_surface::client::{Client as Surface, Window, WindowConfig};
use ultar_surface::proto::{Event, Rights, Role};
use ultar_ui::geom::Rect;

const W: u32 = 1280;
const H: u32 = 800;
const DOWN: u16 = 108;
const ENTER: u16 = 28;
const TAB: u16 = 15;

/// What the shell shows: open sheet, the two controls clicked here, the waiting notice.
#[derive(Default)]
struct Seen {
    open: Open,
    places: Vec<(Target, bool, Rect)>,
    windows: usize,
    notice: Option<u64>,
}

struct World {
    comp: Compositor,
    socket: PathBuf,
    seen: Arc<Mutex<Seen>>,
    signed_out: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

fn session(bus: &Path, stop: Arc<AtomicBool>, signed_out: Arc<AtomicU32>) {
    let client = Client::connect(bus, ClientOptions::named("session")).unwrap();
    let endpoint = client.register("session").unwrap();
    let state = SessionState {
        user: Some("anas".into()),
        signed_in: vec!["anas".into()],
    };
    client.publish(&state).unwrap();
    std::thread::spawn(move || {
        let _keep = client;
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            let _ = request.respond::<SignOut>(|_| {
                signed_out.fetch_add(1, Ordering::SeqCst);
                Ok(SessionReply {
                    outcome: SessionOutcome::Done,
                })
            });
        }
    });
}

impl World {
    fn new() -> (World, JoinHandle<()>) {
        let dir = std::env::temp_dir().join(format!("udesk-leave-{}", std::process::id()));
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
        let mut comp = Compositor::new(
            config,
            Box::new(Headless::new(&[(W, H)])),
            Box::new(MonotonicClock::default()),
        );
        let (socket, bus) = (dir.join("c.sock"), dir.join("bus.sock"));
        comp.set_listener(UnixListener::bind(&socket).unwrap())
            .unwrap();
        let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&bus, identity)
            .start()
            .unwrap();
        std::mem::forget(broker);
        let w = World {
            comp,
            socket: socket.clone(),
            seen: Arc::default(),
            signed_out: Arc::default(),
            stop: Arc::default(),
        };
        session(&bus, w.stop.clone(), w.signed_out.clone());
        let options = Options {
            compositor: socket,
            bus: Some(bus),
            lang: ultar_i18n::Lang::En,
            light: false,
            bar: None,
            state: None,
            desk_folder: None,
            areas: None,
        };
        let shell = run_shell(options, w.stop.clone(), w.seen.clone());
        (w, shell)
    }

    fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Seen) -> bool) {
        let start = Instant::now();
        while !done(&self.seen.lock().unwrap()) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "timed out waiting for: {what}"
            );
            self.comp.dispatch(Some(Duration::from_millis(10))).unwrap();
        }
        self.pump(80);
    }

    fn input(&mut self, kind: InputEventKind) {
        self.comp.inject(&[InputEvent {
            device: InputDeviceId(0),
            time_us: 0,
            kind,
        }]);
        self.pump(60);
    }

    fn key(&mut self, code: u16) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.input(InputEventKind::Key { code, state });
        }
    }

    /// The screen place of the shell's popup (or its bar).
    fn layer(&self, popup: bool) -> Option<Rect> {
        let c = &self.comp;
        let key = *c.state.layers.iter().find(|k| {
            let role = c.state.surface(**k).map(|s| s.role);
            match role {
                Some(Role::Popup { .. }) => popup,
                Some(Role::Panel { .. }) => !popup,
                _ => false,
            }
        })?;
        let r = c.state.layer_rect(key)?;
        Some(Rect::new(r.x as f32, r.y as f32, r.w as f32, r.h as f32))
    }

    /// Clicks the control `target`, `share` of its width from its left edge.
    fn click(&mut self, target: &Target, share: f32) {
        let shown = |s: &Seen| s.places.iter().any(|(t, ..)| t == target);
        self.until(&format!("{target:?}"), shown);
        let (popup, r) = {
            let seen = self.seen.lock().unwrap();
            let (_, popup, r) = seen.places.iter().find(|(t, ..)| t == target).unwrap();
            (*popup, *r)
        };
        // the shell has placed it; its surface may still be on its way
        let start = Instant::now();
        let at = loop {
            if let Some(at) = self.layer(popup) {
                break at;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "its surface");
            self.pump(10);
        };
        let place = (at.x + r.x + r.w * share, at.y + r.y + r.h / 2.0);
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0).clamp(0.0, 65535.0) as u16;
        let (x, y) = (abs(place.0, W), abs(place.1, H));
        self.input(InputEventKind::PointerAbsolute { x, y });
        for pressed in [true, false] {
            let button = PointerButton::Primary;
            self.input(InputEventKind::PointerButton { button, pressed });
        }
    }

    fn end(&mut self, threads: Vec<JoinHandle<()>>) {
        self.stop.store(true, Ordering::SeqCst);
        let start = Instant::now();
        while threads.iter().any(|t| !t.is_finished()) {
            assert!(start.elapsed() < Duration::from_secs(20), "a thread hangs");
            self.pump(10);
        }
        threads.into_iter().for_each(|t| t.join().unwrap());
    }
}

fn run_shell(options: Options, stop: Arc<AtomicBool>, seen: Arc<Mutex<Seen>>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let clock = Arc::new(ultar_desktop::model::time::SystemClock::default());
        let mut app = DesktopApp::start(&options, "anas", clock).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            let d = &app.shell().d;
            let notes = d.notes.banners(0);
            let notice = notes.iter().find(|n| n.title.key == "desk.leave.open");
            let places = [Target::Status, Target::Power].into_iter();
            *seen.lock().unwrap() = Seen {
                open: d.open,
                windows: d.windows.len(),
                notice: notice.map(|n| n.id),
                places: places
                    .filter_map(|t| app.locate(&t).map(|(popup, r)| (t, popup, r)))
                    .collect(),
            };
        }
    })
}

/// An app with one window. Asked to close it, it does so once `may_close` says it may (an app
/// with unsaved work asks the person first); `asked` counts the requests.
fn app(
    w: &World,
    title: &'static str,
    may_close: Arc<AtomicBool>,
    asked: Arc<AtomicU32>,
) -> JoinHandle<()> {
    let (socket, stop) = (w.socket.clone(), w.stop.clone());
    std::thread::spawn(move || {
        let mut c = Surface::connect(&socket, "org.ultar.editor").unwrap();
        let mut win = Window::create(&mut c, &WindowConfig::toplevel(title)).unwrap();
        let mut wanted = false;
        while !stop.load(Ordering::SeqCst) && !(wanted && may_close.load(Ordering::SeqCst)) {
            let Ok(event) = c.next_event(Some(Duration::from_millis(20))) else {
                break;
            };
            let Some(e) = event else { continue };
            if let Event::CloseRequested { .. } = e {
                asked.fetch_add(1, Ordering::SeqCst);
                wanted = true;
            }
            if let (true, Event::Configure(cf), true) = (win.handle(&e), &e, win.can_draw()) {
                let px = vec![0x80u8; (cf.width * cf.height * 4) as usize];
                let _ = win.present(&mut c, &px, (cf.width, cf.height), &[]);
            }
        }
    })
}

#[test]
fn signing_out_waits_for_a_window_with_unsaved_work() {
    let (mut w, shell) = World::new();
    let (yes, saved) = (
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(false)),
    );
    let asked = Arc::new(AtomicU32::new(0));
    let ready = app(&w, "a.txt", yes, asked.clone());
    let unsaved = app(&w, "b.txt", saved.clone(), asked.clone());
    w.until("both windows", |s| s.windows == 2);

    // the power menu's entry "Sign out" (the only one offered first: no power service here)
    w.click(&Target::Status, 0.05);
    w.click(&Target::Power, 0.5);
    w.until("the power menu", |s| s.open == Open::PowerMenu);
    w.key(DOWN);
    w.key(ENTER);
    // the shell names the open apps and asks; "Cancel" has the focus, "Sign out" is next to it
    w.until("the question", |s| matches!(s.open, Open::Leave(_)));
    assert_eq!(
        asked.load(Ordering::SeqCst),
        0,
        "no window is asked before the answer"
    );
    w.key(TAB);
    w.key(ENTER);

    // both apps were asked; the one that may closes, the other stays and nobody is signed out
    w.until("one window left", |s| s.windows == 1);
    w.until("the notice", |s| s.notice.is_some());
    assert_eq!(asked.load(Ordering::SeqCst), 2, "each window asked once");
    assert_eq!(
        w.signed_out.load(Ordering::SeqCst),
        0,
        "signed out too early"
    );
    w.pump(leave::CLOSE_MS / 2);
    assert_eq!(w.signed_out.load(Ordering::SeqCst), 0);

    // saved: its window closes and the sign-out goes on by itself, the notice is gone
    saved.store(true, Ordering::SeqCst);
    w.until("no window", |s| s.windows == 0 && s.notice.is_none());
    let start = Instant::now();
    while w.signed_out.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_secs(20) {
        w.pump(20);
    }
    assert_eq!(w.signed_out.load(Ordering::SeqCst), 1, "signed out once");
    w.end(vec![shell, ready, unsaved]);
}
