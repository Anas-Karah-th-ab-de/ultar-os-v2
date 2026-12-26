//! End to end (OFFEN-PLAN 5.4): the phone's shell with the real compositor (headless, the size of
//! a phone) and the bus, a stand-in in the place of the helper. The figure stands over the home
//! screen; a finger on it opens the helper's page, what is typed there reaches the helper, the
//! edges of the screen glow while it works, its answer stands on the page – the field keeps the
//! keyboard, a list stays where it was scrolled –, a drag moves the figure for good, and the
//! answer to a proposal goes to the helper. With the real keyboard on the screen (`ultar-osk`) the
//! field, which stands at the lower edge, comes to stand above it.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{
    AgentState, Answer, Area, Ask, Brain, Card, CardState, Progress, Step, StepOutcome,
};
use ultar_bus::messages::agent_suggest::{Suggestion, SuggestionAnswer, SuggestionTaken};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_bus::{Text, TextArg};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::osk::OskApp;
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_mobile::click::Click;
use ultar_mobile::model::Screen;
use ultar_mobile::program::{shell::ShellProgram, Options};
use ultar_surface::proto::{Rights, Role};
use ultar_ui::geom::Point;
use ultar_ui::tokens::ColorRole;

const W: u32 = 360;
const H: u32 = 760;
const LIMIT: Duration = Duration::from_secs(20);
/// "mute" and Enter as key codes (US layout).
const MUTE: [u16; 5] = [50, 22, 20, 18, 28];

/// What the test sees of the shell's thread.
#[derive(Default, Clone)]
struct Seen {
    screen: Option<Screen>,
    figure: Option<Point>,
    field: String,
    said: Option<String>,
    proposal: Option<Point>,
    /// "Send" on the helper's page: the field stands beside it.
    send: Option<Point>,
}

struct World {
    comp: Compositor,
    dir: PathBuf,
    seen: Arc<Mutex<Seen>>,
    stop: Arc<AtomicBool>,
    /// The programs of the phone: the shell, the keyboard on the screen.
    programs: Vec<std::thread::JoinHandle<()>>,
    /// The helper's place on the bus.
    helper: Client,
    /// What the helper was asked, and the answers to its proposals.
    asked: Receiver<String>,
    /// The helper answers when this is set.
    answers: Arc<AtomicBool>,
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
            if let Ok(ask) = request.decode::<Ask>() {
                tx.send(ask.text).unwrap();
                while !answers.load(Ordering::SeqCst) && !stop.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                let words = TextArg::Verbatim("It is quiet now.".into());
                let _ = request.reply(&Answer {
                    text: Text::key("agent.says").with(words),
                    ..Answer::default()
                });
            } else if let Ok(answer) = request.decode::<SuggestionAnswer>() {
                tx.send(format!("{} {}", answer.id, answer.yes)).unwrap();
                let _ = request.reply(&SuggestionTaken { taken: true });
            }
        }
    });
    asked
}

fn options(w: &World) -> Options {
    Options {
        compositor: w.dir.join("c.sock"),
        bus: Some(w.dir.join("bus.sock")),
        lang: ultar_ui::Lang::En,
        light: false,
        user: Some("amal".into()),
        state: Some(w.dir.join("state")),
    }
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
            layouts: vec![ultar_compositor::keymap::Layout::English],
            lang: ultar_ui::Lang::En,
            ..Config::default()
        };
        let mut comp = Compositor::new(
            config,
            Box::new(Headless::new(&[(W, H)])),
            Box::new(MonotonicClock::default()),
        );
        let listener = UnixListener::bind(dir.join("c.sock")).unwrap();
        comp.set_listener(listener).unwrap();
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
        World {
            comp,
            dir,
            seen: Arc::default(),
            stop,
            programs: Vec::new(),
            helper,
            asked,
            answers,
            _broker: broker,
        }
    }

    /// The shell on a thread of its own, telling what it shows after every turn.
    fn spawn(&mut self) {
        let (options, stop, seen) = (options(self), self.stop.clone(), self.seen.clone());
        self.programs.push(std::thread::spawn(move || {
            let mut app = ShellProgram::start(&options).unwrap();
            while !stop.load(Ordering::SeqCst) {
                app.turn().unwrap();
                let proposed = app.model.status.helper.proposed.as_ref().map(|p| p.0);
                let mut at = |click: Click| app.locate(&click).map(|r| r.center());
                let yes = proposed.and_then(|id| at(Click::HelperProposal(id, true)));
                let send = at(Click::HelperSend);
                let helper = &app.model.status.helper;
                let last = helper.talk.last();
                *seen.lock().unwrap() = Seen {
                    screen: Some(app.model.screen),
                    field: helper.query.clone(),
                    said: last.and_then(|t| t.said.as_ref()).map(|t| format!("{t:?}")),
                    figure: app.locate_figure().map(|(_, at)| at),
                    proposal: yes,
                    send,
                };
            }
        }));
    }

    /// The keyboard on the screen, the program the phone runs; no real one is attached.
    fn spawn_keyboard(&mut self) {
        let options = ultar_desktop::app::Options {
            compositor: self.dir.join("c.sock"),
            bus: Some(self.dir.join("bus.sock")),
            lang: ultar_ui::Lang::En,
            light: false,
            bar: None,
            state: None,
            desk_folder: None,
            areas: None,
        };
        let stop = self.stop.clone();
        self.programs.push(std::thread::spawn(move || {
            let mut keyboard = OskApp::start(&options).unwrap();
            let _ = keyboard.run(&|| stop.load(Ordering::SeqCst));
        }));
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&Compositor, &Seen) -> bool) -> Seen {
        let start = Instant::now();
        loop {
            let seen = self.seen.lock().unwrap().clone();
            if done(&self.comp, &seen) {
                break;
            }
            let (field, said) = (&seen.field, &seen.said);
            let what = format!("{what}: {:?} {field:?} {said:?}", seen.screen);
            assert!(start.elapsed() < LIMIT, "never: {what}");
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
        self.pump(80);
        self.seen.lock().unwrap().clone()
    }

    /// Waits until what `at` names is on the screen – not only decided: a tap there reaches it,
    /// not the home screen behind – and says where.
    fn there(&mut self, what: &str, at: impl Fn(&Seen) -> Option<Point>) -> Point {
        let reached = |c: &Compositor, at: Point| {
            let hit = c.state.hit_test(at.x.into(), at.y.into());
            let role = hit.and_then(|(key, ..)| Some(c.state.surface(key)?.role));
            matches!(role, Some(Role::Popup { .. }))
        };
        let seen = self.until(what, |c, s| at(s).is_some_and(|p| reached(c, p)));
        at(&seen).unwrap()
    }

    fn figure(&mut self) -> Point {
        self.there("the figure", |s| s.figure)
    }

    /// The next word the helper gets.
    fn asked(&mut self) -> String {
        let start = Instant::now();
        while start.elapsed() < LIMIT {
            if let Ok(asked) = self.asked.try_recv() {
                return asked;
            }
            self.pump(20);
        }
        panic!("the helper heard nothing");
    }

    fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn input(&mut self, kind: InputEventKind) {
        let device = InputDeviceId(0);
        self.comp.inject(&[InputEvent {
            device,
            time_us: 0,
            kind,
        }]);
        self.pump(40);
    }

    fn finger(&mut self, at: Point) {
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0).clamp(0.0, 65535.0) as u16;
        self.input(InputEventKind::PointerAbsolute {
            x: abs(at.x, W),
            y: abs(at.y, H),
        });
    }

    fn press(&mut self, pressed: bool) {
        let button = PointerButton::Primary;
        self.input(InputEventKind::PointerButton { button, pressed });
    }

    fn tap(&mut self, at: Point) {
        self.finger(at);
        self.press(true);
        self.press(false);
    }

    fn key(&mut self, code: u16) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.input(InputEventKind::Key { code, state });
        }
    }

    fn picture(&mut self, name: &str) {
        let Some(dir) = std::env::var_os("ULTAR_MOBILE_OUT") else {
            return;
        };
        self.comp.render_now();
        let frame = self.comp.frame(ultar_surface::proto::OutputId(0)).unwrap();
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
        while self.programs.iter().any(|p| !p.is_finished()) {
            let _ = self.comp.dispatch(Some(Duration::from_millis(5)));
        }
        for program in self.programs.drain(..) {
            let _ = program.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn the_figure_leads_to_the_helper_and_the_screen_glows_while_it_works() {
    let mut w = World::new("page");
    w.spawn();
    let at = w.figure();
    assert_eq!(w.comp.state.glow(), None);
    w.picture("e2e-figure.png");
    w.tap(at);
    let seen = w.until("the page", |_, s| s.screen == Some(Screen::Helper));
    assert_eq!(seen.figure, None, "the open page stands in its place");
    let field = |s: &Seen| Some(Point::new(120.0, s.send.filter(|at| at.x > 0.0)?.y));
    let field = w.there("the field", field);
    w.tap(field);
    for code in &MUTE[..4] {
        w.key(*code);
    }
    w.until("typed", |_, s| s.field == "mute");
    w.key(MUTE[4]);
    w.until("the glow", |c, _| c.state.glow() == Some(ColorRole::Accent));
    assert_eq!(w.asked(), "mute");
    let card = |state| Card {
        id: 5,
        state,
        ..Card::default()
    };
    w.helper.publish(&card(CardState::Working)).unwrap();
    let step = Step::new("mute", StepOutcome::Done, Area::Sound);
    w.helper.publish(&Progress::Step(step)).unwrap();
    // the page is built again for every step: the field still has the keyboard
    w.pump(300);
    w.key(MUTE[0]);
    w.until("typed on", |_, s| s.field == "m");
    w.picture("e2e-working.png");
    w.answers.store(true, Ordering::SeqCst);
    w.until("the answer", |_, s| {
        s.said.as_ref().is_some_and(|t| t.contains("quiet now"))
    });
    w.helper.publish(&card(CardState::Done)).unwrap();
    w.until("the glow gone", |c, _| c.state.glow().is_none());
    w.picture("e2e-answer.png");
}

/// Board CompactHelper: the field stands at the lower edge. A finger on it brings the keyboard on
/// the screen; the page gets lower, the field stands directly above it and takes what is typed.
#[test]
fn the_field_stands_above_the_keyboard_on_the_screen() {
    let mut w = World::new("keyboard");
    w.spawn();
    w.spawn_keyboard();
    let at = w.figure();
    w.tap(at);
    let field = |s: &Seen| Some(Point::new(120.0, s.send.filter(|at| at.x > 0.0)?.y));
    let low = w.there("the field", field);
    assert!(low.y > 0.85 * H as f32, "at the lower edge: {low:?}");
    w.picture("e2e-field.png");
    w.tap(low);
    // (its panel takes two fifths of the screen)
    let keys = 0.6 * H as f32;
    let above = |s: &Seen| field(s).filter(|at| at.y < keys);
    let up = w.there("the field above the keyboard", above);
    assert!(up.y > keys - 80.0, "directly above it: {up:?}");
    w.key(MUTE[0]);
    w.until("typed", |_, s| s.field == "m");
    w.picture("e2e-keyboard.png");
}

#[test]
fn the_figure_stays_where_it_was_put_and_a_proposal_is_answered() {
    let mut w = World::new("figure");
    w.spawn();
    let from = w.figure();
    // a drag in steps, as a finger does it
    let to = Point::new(120.0, 300.0);
    w.finger(from);
    w.press(true);
    for i in 1..=4 {
        let part = i as f32 / 4.0;
        let (dx, dy) = ((to.x - from.x) * part, (to.y - from.y) * part);
        w.finger(Point::new(from.x + dx, from.y + dy));
    }
    w.press(false);
    let near = |p: Point| (p.x - to.x).abs() < 2.0 && (p.y - to.y).abs() < 2.0;
    w.until("moved", |_, s| s.figure.is_some_and(near));
    let kept = std::fs::read_to_string(w.dir.join("state/amal/figure")).unwrap();
    assert!(kept.trim().split(' ').count() == 2, "{kept}");
    let text = Text::key("agent.suggest.mute").with(TextArg::Verbatim("true".into()));
    w.helper.publish(&Suggestion { id: 9, text }).unwrap();
    // (above the navigation bar: below it there was no surface to hit)
    let seen = w.until("the proposal", |c, s| {
        s.proposal
            .is_some_and(|at| at.x > 0.0 && c.state.hit_test(at.x.into(), at.y.into()).is_some())
    });
    w.pump(300);
    w.picture("e2e-proposal.png");
    w.tap(seen.proposal.unwrap());
    assert_eq!(w.asked(), "9 true");
    w.until("the proposal gone", |_, s| s.proposal.is_none());
}
