//! The desktop's shell on the real compositor (headless) and the bus, with a stand-in in the
//! place of the helper: what a person does with the pointer and the keyboard goes through all of
//! it. With `ULTAR_SHOTS_DIR` set, [`World::picture`] writes the screen there.
#![allow(dead_code)]

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{AgentState, Answer, Ask, Brain};
use ultar_bus::messages::agent_suggest::{SuggestionAnswer, SuggestionTaken};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_bus::{Call as _, Text, TextArg};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::{desktop::DesktopApp, Options};
use ultar_desktop::model::{time::Clock, Open};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_surface::proto::{OutputId, Rights, Role};

pub const W: u32 = 1280;
pub const H: u32 = 800;
pub const LIMIT: Duration = Duration::from_secs(20);

/// What the test sees of the shell's thread: what is open, the text in the field, when the
/// banners shown now came.
type Seen = Arc<Mutex<(Open, String, Vec<u64>)>>;

pub struct World {
    pub comp: Compositor,
    dir: PathBuf,
    pub seen: Seen,
    stop: Arc<AtomicBool>,
    /// The helper answers when this is set.
    pub answers: Arc<AtomicBool>,
    shell: Option<std::thread::JoinHandle<()>>,
    pub helper: Client,
    asked: Receiver<String>,
    /// What became of the helper's cards: the number and "Do it" or not.
    told: Receiver<(u64, bool)>,
    _broker: Broker,
}

/// The helper: notes what it is asked and answers when it is told to; a card is answered at once.
fn serve(
    client: &Client,
    stop: &Arc<AtomicBool>,
    answers: &Arc<AtomicBool>,
) -> (Receiver<String>, Receiver<(u64, bool)>) {
    let ((tx, asked), (card, told)) = (channel(), channel());
    let endpoint = client.register("agent").unwrap();
    let (stop, answers) = (stop.clone(), answers.clone());
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(20)) else {
                continue;
            };
            if request.method() == SuggestionAnswer::METHOD {
                let answer = request.decode::<SuggestionAnswer>().unwrap();
                card.send((answer.id, answer.yes)).unwrap();
                let _ = request.reply(&SuggestionTaken { taken: true });
                continue;
            }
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
    (asked, told)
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
    pub fn new() -> World {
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
        let (asked, told) = serve(&helper, &stop, &answers);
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
            told,
            _broker: broker,
        }
    }

    pub fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    pub fn until(&mut self, what: &str, mut done: impl FnMut(&World) -> bool) {
        let start = Instant::now();
        while !done(self) {
            let seen = self.seen.lock().unwrap().clone();
            assert!(start.elapsed() < LIMIT, "never: {what} ({seen:?})");
            self.pump(5);
        }
        self.pump(80);
    }

    /// What the helper is asked. The compositor goes on meanwhile: Enter may be on its way still.
    pub fn asked(&mut self) -> String {
        self.next("asked", |w| w.asked.try_recv().ok())
    }

    /// What became of the helper's card: its number, and whether it was "Do it".
    pub fn told(&mut self) -> (u64, bool) {
        self.next("told", |w| w.told.try_recv().ok())
    }

    /// Whether the helper heard of its card since the last look.
    pub fn was_told(&self) -> bool {
        self.told.try_recv().is_ok()
    }

    fn next<T>(&mut self, what: &str, mut take: impl FnMut(&World) -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(it) = take(self) {
                return it;
            }
            assert!(start.elapsed() < LIMIT, "never {what}");
            self.pump(5);
        }
    }

    /// Where the only popup stands: the figure.
    pub fn popup(&self) -> Option<(f32, f32)> {
        let state = &self.comp.state;
        let role = |key| state.surface(key).map(|s| s.role);
        let popups = state.layers.iter().copied();
        let mut popups = popups.filter(|k| matches!(role(*k), Some(Role::Popup { .. })));
        let at = state.layer_rect(popups.next()?)?;
        let (x, y) = (at.x as f32, at.y as f32);
        Some((x + at.w as f32 / 2.0, y + at.h as f32 / 2.0))
    }

    pub fn input(&mut self, kind: InputEventKind) {
        let (device, time_us) = (InputDeviceId(0), 0);
        self.comp.inject(&[InputEvent {
            device,
            time_us,
            kind,
        }]);
        self.pump(40);
    }

    /// Moves the pointer there.
    pub fn point(&mut self, (x, y): (f32, f32)) {
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0).clamp(0.0, 65535.0) as u16;
        let (x, y) = (abs(x, W), abs(y, H));
        self.input(InputEventKind::PointerAbsolute { x, y });
    }

    pub fn click(&mut self, at: (f32, f32)) {
        self.point(at);
        let button = PointerButton::Primary;
        for pressed in [true, false] {
            self.input(InputEventKind::PointerButton { button, pressed });
        }
    }

    pub fn key(&mut self, code: u16) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.input(InputEventKind::Key { code, state });
        }
    }

    /// Presses `code` while `held` is down.
    pub fn chord(&mut self, held: u16, code: u16) {
        let key = |code, state| InputEventKind::Key { code, state };
        self.input(key(held, KeyState::Pressed));
        self.input(key(code, KeyState::Pressed));
        self.input(key(code, KeyState::Released));
        self.input(key(held, KeyState::Released));
    }

    /// The middle of every filled golden button on the screen, from the top (the figure of the
    /// helper is narrower, a frame is no filling).
    pub fn golden(&mut self) -> Vec<(f32, f32)> {
        self.comp.render_now();
        let frame = self.comp.frame(OutputId(0)).unwrap();
        let gold = |x: u32, y: u32| {
            let [b, g, r, _] = frame.data()[(y * W + x) as usize].to_le_bytes();
            r > 125 && g > 95 && i32::from(r) - i32::from(b) > 85
        };
        let mut found: Vec<[u32; 4]> = Vec::new();
        for y in 0..H {
            let mut x = 0;
            while x < W {
                let left = x;
                x += (x..W).take_while(|x| gold(*x, y)).count() as u32;
                let known = |[l, _, r, low]: &[u32; 4]| left + 20 >= *l && left < *r && y < *low;
                if x - left >= 50 && !found.iter().any(known) {
                    let high = (y..H).take_while(|y| gold(left + 6, *y)).count() as u32;
                    found.push([left, y, x, y + high]);
                }
                x += 1;
            }
        }
        found.retain(|[_, top, _, low]| low - top >= 20);
        let middle = |[l, top, r, low]: [u32; 4]| ((l + r) as f32 / 2.0, (top + low) as f32 / 2.0);
        found.into_iter().map(middle).collect()
    }

    pub fn picture(&mut self, name: &str) {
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
