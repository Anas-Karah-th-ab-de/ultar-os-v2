//! End to end (OFFEN-PLAN 5.4): the desktop's shell with the real compositor (headless) and the
//! bus, a stand-in in the place of the helper. A click on the figure opens the helper's sheet, what
//! is typed there reaches the helper, and the edges of the screen glow from the request until its
//! answer – no longer. With `ULTAR_SHOTS_DIR` set, the screen is written there as
//! `helper-glow.png`.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{AgentState, Answer, Ask, Brain, Card, CardState};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_bus::{Text, TextArg};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::{desktop::DesktopApp, Options};
use ultar_desktop::model::Open;
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_surface::proto::{OutputId, Rights, Role};
use ultar_ui::tokens::ColorRole;

const W: u32 = 1280;
const H: u32 = 800;
const LIMIT: Duration = Duration::from_secs(20);
/// "mute" and Enter as key codes (US layout).
const MUTE: [u16; 5] = [50, 22, 20, 18, 28];

/// What the test sees of the shell's thread: what is open, the text in the field.
type Seen = Arc<Mutex<(Open, String)>>;

struct World {
    comp: Compositor,
    dir: PathBuf,
    seen: Seen,
    stop: Arc<AtomicBool>,
    /// The helper answers when this is set.
    answers: Arc<AtomicBool>,
    shell: Option<std::thread::JoinHandle<()>>,
    helper: Client,
    asked: Receiver<String>,
    _broker: Broker,
}

/// The helper: notes what it is asked and answers when it is told to.
fn serve(client: &Client, stop: &Arc<AtomicBool>, answers: &Arc<AtomicBool>) -> Receiver<String> {
    let (tx, asked) = channel();
    let endpoint = client.register("agent").unwrap();
    let (stop, answers) = (stop.clone(), answers.clone());
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(20)) else {
                continue;
            };
            let Ok(ask) = request.decode::<Ask>() else {
                continue;
            };
            tx.send(ask.text).unwrap();
            while !answers.load(Ordering::SeqCst) && !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            let words = TextArg::Verbatim("It is quiet now.".into());
            let _ = request.reply(&Answer {
                text: Text::key("agent.says").with(words),
                ..Answer::default()
            });
        }
    });
    asked
}

fn compositor(dir: &std::path::Path) -> Compositor {
    let (a, _b) = UnixStream::pair().unwrap();
    let mut rights = RightsTable::default();
    rights.grant(ultar_compositor::server::peer_of(&a).uid, Rights::ALL);
    let config = Config {
        rights,
        inline_only: true,
        cursor: false,
        layouts: vec![ultar_compositor::keymap::Layout::English],
        lang: ultar_ui::Lang::En,
        ..Config::default()
    };
    let screen = Box::new(Headless::new(&[(W, H)]));
    let mut comp = Compositor::new(config, screen, Box::new(MonotonicClock::default()));
    let listener = UnixListener::bind(dir.join("c.sock")).unwrap();
    comp.set_listener(listener).unwrap();
    comp
}

/// The shell on a thread of its own, telling what it shows after every turn.
fn spawn(options: Options, stop: Arc<AtomicBool>, seen: Seen) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let clock = Arc::new(ultar_desktop::model::time::SystemClock::default());
        let mut app = DesktopApp::start(&options, "amal", clock).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            let d = &app.shell().d;
            *seen.lock().unwrap() = (d.open, d.overview.helper.query.clone());
        }
    })
}

impl World {
    fn new() -> World {
        let dir = std::env::temp_dir().join(format!("udesk-helper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let comp = compositor(&dir);
        let bus = dir.join("bus.sock");
        let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&bus, identity)
            .start()
            .unwrap();
        let helper = Client::connect(&bus, ClientOptions::named("helper")).unwrap();
        let (stop, answers) = (Arc::default(), Arc::default());
        let asked = serve(&helper, &stop, &answers);
        let state = AgentState {
            brain: Brain::Local,
            ..AgentState::default()
        };
        helper.publish(&state).unwrap();
        let options = Options {
            compositor: dir.join("c.sock"),
            bus: Some(bus),
            lang: ultar_i18n::Lang::En,
            light: false,
            bar: None,
            state: None,
            desk_folder: None,
            areas: None,
        };
        let seen = Seen::default();
        World {
            shell: Some(spawn(options, stop.clone(), seen.clone())),
            comp,
            dir,
            seen,
            stop,
            answers,
            helper,
            asked,
            _broker: broker,
        }
    }

    fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&World) -> bool) {
        let start = Instant::now();
        while !done(self) {
            let seen = self.seen.lock().unwrap().clone();
            assert!(start.elapsed() < LIMIT, "never: {what} ({seen:?})");
            self.pump(5);
        }
        self.pump(80);
    }

    /// Where the only popup stands: the figure.
    fn popup(&self) -> Option<(f32, f32)> {
        let state = &self.comp.state;
        let role = |key| state.surface(key).map(|s| s.role);
        let popups = state.layers.iter().copied();
        let mut popups = popups.filter(|k| matches!(role(*k), Some(Role::Popup { .. })));
        let at = state.layer_rect(popups.next()?)?;
        let (x, y) = (at.x as f32, at.y as f32);
        Some((x + at.w as f32 / 2.0, y + at.h as f32 / 2.0))
    }

    fn input(&mut self, kind: InputEventKind) {
        let (device, time_us) = (InputDeviceId(0), 0);
        self.comp.inject(&[InputEvent {
            device,
            time_us,
            kind,
        }]);
        self.pump(40);
    }

    fn click(&mut self, (x, y): (f32, f32)) {
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0).clamp(0.0, 65535.0) as u16;
        let (x, y) = (abs(x, W), abs(y, H));
        self.input(InputEventKind::PointerAbsolute { x, y });
        let button = PointerButton::Primary;
        for pressed in [true, false] {
            self.input(InputEventKind::PointerButton { button, pressed });
        }
    }

    fn key(&mut self, code: u16) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.input(InputEventKind::Key { code, state });
        }
    }

    fn picture(&mut self, name: &str) {
        let Some(dir) = std::env::var_os("ULTAR_SHOTS_DIR") else {
            return;
        };
        self.comp.render_now();
        let frame = self.comp.frame(OutputId(0)).unwrap();
        let rgba = frame.data().iter().flat_map(|p| {
            let [b, g, r, _] = p.to_le_bytes();
            [r, g, b, 255]
        });
        let picture = ultar_ui::snapshot::Image {
            width: W,
            height: H,
            rgba: rgba.collect(),
        };
        let file = std::path::Path::new(&dir).join(name);
        std::fs::write(file, picture.encode_png().unwrap()).unwrap();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        while self.shell.as_ref().is_some_and(|s| !s.is_finished()) {
            let _ = self.comp.dispatch(Some(Duration::from_millis(5)));
        }
        if let Some(shell) = self.shell.take() {
            let _ = shell.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn the_screen_glows_from_the_request_until_the_answer() {
    let mut w = World::new();
    w.until("the figure", |w| w.popup().is_some());
    assert_eq!(w.comp.state.glow(), None);
    let at = w.popup().unwrap();
    w.click(at);
    w.until("the sheet", |w| w.seen.lock().unwrap().0 == Open::Helper);
    for code in &MUTE[..4] {
        w.key(*code);
    }
    w.until("typed", |w| w.seen.lock().unwrap().1 == "mute");
    assert_eq!(w.comp.state.glow(), None, "nothing works yet");
    w.key(MUTE[4]);
    w.until("the glow", |w| {
        w.comp.state.glow() == Some(ColorRole::Accent)
    });
    assert_eq!(w.asked.recv_timeout(LIMIT).unwrap(), "mute");
    let card = |state| Card {
        id: 5,
        state,
        ..Card::default()
    };
    w.helper.publish(&card(CardState::Working)).unwrap();
    w.pump(300);
    w.picture("helper-glow.png");
    w.answers.store(true, Ordering::SeqCst);
    w.helper.publish(&card(CardState::Done)).unwrap();
    w.until("the glow gone", |w| w.comp.state.glow().is_none());
}
