//! End to end (OFFEN-PLAN 5.4): the desktop's shell with the real compositor (headless) and the
//! bus, a stand-in in the place of the helper. A click on the figure opens the helper's sheet, what
//! is typed there reaches the helper, and the edges of the screen glow from the request until its
//! answer – no longer. With `ULTAR_SHOTS_DIR` set, the screen is written there as
//! `helper-glow.png`.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{AgentState, Answer, Ask, Brain, Card, CardState, Progress};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_bus::{Text, TextArg};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::{desktop::DesktopApp, Options};
use ultar_desktop::model::{time::Clock, Open};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_surface::proto::{OutputId, Rights, Role};
use ultar_ui::tokens::ColorRole;

const W: u32 = 1280;
const H: u32 = 800;
const LIMIT: Duration = Duration::from_secs(20);
/// "mute" and Enter as key codes (US layout).
const MUTE: [u16; 5] = [50, 22, 20, 18, 28];

/// What the test sees of the shell's thread: what is open, the text in the field, when the
/// banners shown now came.
type Seen = Arc<Mutex<(Open, String, Vec<u64>)>>;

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
        let mut app = DesktopApp::start(&options, "amal", clock.clone()).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            let d = &app.shell().d;
            let banners = d.banners(clock.now_ms()).iter().map(|n| n.at_ms).collect();
            *seen.lock().unwrap() = (d.open, d.overview.helper.query.clone(), banners);
        }
    })
}

impl World {
    fn new() -> World {
        // (the tests of this file run at once)
        static WORLDS: AtomicU32 = AtomicU32::new(0);
        let (process, world) = (std::process::id(), WORLDS.fetch_add(1, Ordering::SeqCst));
        let dir = std::env::temp_dir().join(format!("udesk-helper-{process}-{world}"));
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

    /// What the helper is asked. The compositor goes on meanwhile: Enter may be on its way still.
    fn asked(&mut self) -> String {
        let start = Instant::now();
        loop {
            if let Ok(text) = self.asked.try_recv() {
                return text;
            }
            assert!(start.elapsed() < LIMIT, "never asked");
            self.pump(5);
        }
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

/// The sheet opened with a click on the figure, "mute" typed into it.
fn typed() -> World {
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
    w
}

/// Asked, the sheet closed, then the answer: it comes as a banner that stays its seconds, with
/// the time of day (test VM, 25.12.2026: gone at once, and "00:26" in the list).
#[test]
fn an_answer_after_the_sheet_is_closed_is_a_banner() {
    let mut w = typed();
    w.key(MUTE[4]);
    w.until("the glow", |w| {
        w.comp.state.glow() == Some(ColorRole::Accent)
    });
    w.click((W as f32 / 3.0, H as f32 / 3.0));
    w.until("the sheet closed", |w| {
        w.seen.lock().unwrap().0 != Open::Helper
    });
    w.answers.store(true, Ordering::SeqCst);
    w.until("the banner", |w| !w.seen.lock().unwrap().2.is_empty());
    w.pump(1_500);
    let came = w.seen.lock().unwrap().2.clone();
    let now = ultar_desktop::model::time::SystemClock::default().now_ms();
    assert!(
        came.len() == 1 && now.abs_diff(came[0]) < 60_000,
        "{came:?}"
    );
}

/// The helper waits for the person in another window (the choice of a file to send, the system
/// dialog): the sheet makes room, it lay over "Choose" and kept the keyboard (two devices in
/// QEMU, 25.12.2026). The request goes on, its answer comes as a banner.
#[test]
fn the_sheet_makes_room_for_the_window_that_asks_the_person() {
    let mut w = typed();
    w.key(MUTE[4]);
    assert_eq!(w.asked(), "mute");
    w.pump(300);
    assert_eq!(w.seen.lock().unwrap().0, Open::Helper, "nobody asks yet");
    let waiting = Progress::Waiting("send_file".into());
    w.helper.publish(&waiting).unwrap();
    w.until("the sheet away", |w| w.seen.lock().unwrap().0 == Open::None);
    assert_eq!(
        w.comp.state.glow(),
        Some(ColorRole::Accent),
        "it still works"
    );
    w.answers.store(true, Ordering::SeqCst);
    w.until("the answer", |w| !w.seen.lock().unwrap().2.is_empty());
}

#[test]
fn the_screen_glows_from_the_request_until_the_answer() {
    let mut w = typed();
    assert_eq!(w.comp.state.glow(), None, "nothing works yet");
    w.key(MUTE[4]);
    w.until("the glow", |w| {
        w.comp.state.glow() == Some(ColorRole::Accent)
    });
    assert_eq!(w.asked(), "mute");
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
