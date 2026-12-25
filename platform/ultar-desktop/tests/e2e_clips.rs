//! The clipboard's history through the real compositor (OFFEN-PLAN 11.14): a text is copied in an
//! app with Ctrl+C, Super+V shows it, and a click puts it where the person was typing.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::{desktop::DesktopApp, Options};
use ultar_desktop::model::Open;
use ultar_desktop::view::Target;
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::proto::{Rights, Role};
use ultar_surface::ui::UiWindow;
use ultar_ui::geom::{Rect, Size};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::{Label, TextField};
use ultar_ui::Lang;

const W: u32 = 1280;
const H: u32 = 800;
const CTRL: u16 = 29;
const SUPER: u16 = 125;

/// What the shell and the app show.
#[derive(Debug, Default)]
struct Seen {
    open: Open,
    clips: usize,
    entry: Option<Rect>,
    field: String,
}

struct World {
    comp: Compositor,
    dir: PathBuf,
    seen: Arc<Mutex<Seen>>,
    stop: Arc<AtomicBool>,
}

impl World {
    fn new(name: &str) -> World {
        let name = format!("udesk-clips-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, _b) = UnixStream::pair().unwrap();
        let mut rights = RightsTable::default();
        rights.grant(ultar_compositor::server::peer_of(&a).uid, Rights::ALL);
        let config = Config {
            rights,
            inline_only: true,
            cursor: false,
            lang: Lang::En,
            ..Config::default()
        };
        let screen = Box::new(Headless::new(&[(W, H)]));
        let mut comp = Compositor::new(config, screen, Box::new(MonotonicClock::default()));
        comp.set_listener(UnixListener::bind(dir.join("c.sock")).unwrap())
            .unwrap();
        World {
            comp,
            dir,
            seen: Arc::default(),
            stop: Arc::default(),
        }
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
            let late = start.elapsed() > Duration::from_secs(20);
            assert!(
                !late,
                "{what} did not come: {:?}",
                self.seen.lock().unwrap()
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
        self.pump(30);
    }

    /// Waits until the threads are over.
    fn ends(&mut self, threads: Vec<JoinHandle<()>>) {
        let start = Instant::now();
        while !threads.iter().all(JoinHandle::is_finished) {
            assert!(start.elapsed() < Duration::from_secs(20), "a thread hangs");
            self.pump(10);
        }
        for t in threads {
            t.join().unwrap();
        }
    }

    /// Presses `code` while `held` is down.
    fn chord(&mut self, held: u16, code: u16) {
        let key = |code, state| InputEventKind::Key { code, state };
        self.input(key(held, KeyState::Pressed));
        self.input(key(code, KeyState::Pressed));
        self.input(key(code, KeyState::Released));
        self.input(key(held, KeyState::Released));
    }

    /// Clicks the entry of the open sheet.
    fn click_entry(&mut self) {
        // (the sheet is laid out anew now and then: the place is the one of the look that had it)
        let place = std::cell::Cell::new(None);
        self.until("the entry", |s| {
            place.set(s.entry);
            s.entry.is_some()
        });
        let r = place.get().unwrap();
        let state = &self.comp.state;
        let popup = state.layers.iter().find(|k| {
            let role = state.surface(**k).map(|s| s.role);
            matches!(role, Some(Role::Popup { .. }))
        });
        let at = state.layer_rect(*popup.expect("the sheet")).unwrap();
        let place = (at.x as f32 + r.x + 40.0, at.y as f32 + r.y + r.h / 2.0);
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0) as u16;
        let (x, y) = (abs(place.0, W), abs(place.1, H));
        self.input(InputEventKind::PointerAbsolute { x, y });
        for pressed in [true, false] {
            let button = PointerButton::Primary;
            self.input(InputEventKind::PointerButton { button, pressed });
        }
    }
}

fn run_shell(w: &World) -> JoinHandle<()> {
    let options = Options {
        compositor: w.dir.join("c.sock"),
        bus: None,
        lang: ultar_i18n::Lang::En,
        light: false,
        bar: None,
        state: None,
        desk_folder: None,
        areas: None,
    };
    let (stop, seen) = (w.stop.clone(), w.seen.clone());
    std::thread::spawn(move || {
        let clock = Arc::new(ultar_desktop::model::time::SystemClock::default());
        let mut app = DesktopApp::start(&options, "anas", clock).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            let mut now = seen.lock().unwrap();
            now.open = app.shell().d.open;
            now.clips = app.shell().d.overview.clips.list().count();
            now.entry = app.locate(&Target::Clip(1)).map(|(_, r)| r);
        }
    })
}

/// An app with one text field that has the keys, until `stop`.
fn run_editor(w: &World, text: &'static str, stop: &Arc<AtomicBool>) -> JoinHandle<()> {
    let (socket, stop, seen) = (w.dir.join("c.sock"), stop.clone(), w.seen.clone());
    std::thread::spawn(move || {
        let size = Size::new(480.0, 160.0);
        let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
        let tr = ultar_i18n::Translator::empty(Lang::En);
        let mut ui = Ui::new(env, InputMode::Pointer, size, tr).unwrap();
        let root = ui.root();
        let field = TextField::new(Label::data("Note")).text(text);
        let field = ui.add(root, field).unwrap();
        ui.focus(field).unwrap();
        let client = Client::connect(&socket, "org.ultar.editor").unwrap();
        let mut window = UiWindow::new(client, &WindowConfig::toplevel("Note"), ui).unwrap();
        while !stop.load(Ordering::SeqCst) {
            if window.dispatch(Some(Duration::from_millis(20))).is_err() {
                break;
            }
            let text = window.ui_mut().text(field).unwrap().to_owned();
            seen.lock().unwrap().field = text;
        }
    })
}

#[test]
fn a_copied_text_comes_back_with_super_v_where_the_person_types() {
    let (a, c, v) = (30, 46, 47); // Linux key codes: A, C, V
    let mut w = World::new("e2e");
    let shell = run_shell(&w);
    let editor = run_editor(&w, "Gate 14", &w.stop);
    w.until("the app's window", |s| s.field == "Gate 14");
    w.pump(300);
    w.chord(CTRL, a);
    w.chord(CTRL, c);
    w.until("the copy in the history", |s| s.clips == 1);
    let end = |state| InputEventKind::Key { code: 107, state };
    w.input(end(KeyState::Pressed));
    w.input(end(KeyState::Released));

    w.chord(SUPER, v);
    w.until("the sheet", |s| s.open == Open::Clips);
    w.click_entry();
    w.until("the text in the field", |s| s.field == "Gate 14Gate 14");
    let seen = w.seen.lock().unwrap();
    assert_eq!((seen.open, seen.clips), (Open::None, 1), "still one entry");
    drop(seen);

    w.stop.store(true, Ordering::SeqCst);
    w.ends(vec![shell, editor]);
    let _ = std::fs::remove_dir_all(&w.dir);
}

/// Found in the VM before the device run of 25 December 2026: the key copied in the text
/// editor could not be pasted in Settings once the editor was closed.
#[test]
fn a_copied_text_is_pasted_after_its_app_was_closed() {
    let (a, c, v) = (30, 46, 47); // Linux key codes: A, C, V
    let mut w = World::new("closed");
    let shell = run_shell(&w);
    let first = Arc::default();
    let editor = run_editor(&w, "Gate 14", &first);
    w.until("the app's window", |s| s.field == "Gate 14");
    w.pump(300);
    w.chord(CTRL, a);
    w.chord(CTRL, c);
    w.until("the copy in the history", |s| s.clips == 1);
    first.store(true, Ordering::SeqCst);
    w.ends(vec![editor]);
    let other = run_editor(&w, "Row ", &w.stop);
    w.until("another app's window", |s| s.field == "Row ");
    w.pump(300);
    let end = |state| InputEventKind::Key { code: 107, state };
    w.input(end(KeyState::Pressed));
    w.input(end(KeyState::Released));
    w.chord(CTRL, v);
    w.until("the text in the field", |s| s.field == "Row Gate 14");
    w.stop.store(true, Ordering::SeqCst);
    w.ends(vec![shell, other]);
    let _ = std::fs::remove_dir_all(&w.dir);
}
