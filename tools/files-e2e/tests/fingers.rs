//! A finger in the apps that draw their picture themselves – the editor's text, the paper of the
//! document, the grid of the sheet, the terminal's output: the real programs in a real
//! compositor with a touch screen. The picture goes as far as the finger. Before, a finger did
//! nothing in any of them: their windows took the pointer's events alone.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Once;
use std::time::{Duration, Instant};
use ultar_compositor::backend::Headless;
use ultar_compositor::geom::Rect;
use ultar_compositor::keymap::Layout;
use ultar_compositor::{Compositor, Config, MonotonicClock};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState};
use ultar_surface::proto::WindowState;

const WIDE: (u32, u32) = (1000, 760);
const WAIT: Duration = Duration::from_secs(60);
/// How far the finger moves.
const WAY: i32 = 210;
/// The height of a line, at most.
const LINE: i32 = 32;

/// A program of the workspace, built if needed (a test of another package has no
/// `CARGO_BIN_EXE_` for it).
fn program(name: &str) -> PathBuf {
    static BUILT: Once = Once::new();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    BUILT.call_once(|| {
        let packages = ["ultar-editor", "ultar-doc", "ultar-sheet", "ultar-terminal"];
        let status = Command::new(&cargo)
            .args(["build", "-q"])
            .args(packages.map(|p| ["-p", p]).concat())
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the programs build");
    });
    let exe = std::env::current_exe().unwrap();
    let debug = exe.parent().and_then(Path::parent).unwrap();
    debug.join(name)
}

/// A screen that is touched, with one program on it.
struct Screen {
    comp: Compositor,
    app: Child,
    dir: PathBuf,
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.app.kill();
        let _ = self.app.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

type Picture = Vec<Vec<u32>>;

impl Screen {
    /// `name` with `args` over the whole screen; it opens `file` (the terminal has it in the
    /// person's folder).
    fn new(name: &str, args: &[&str], (file, text): (&str, &str)) -> Screen {
        let dir = format!("ultar-fingers-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["areas/documents", "home", "data"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let config = Config {
            inline_only: true,
            cursor: false,
            layouts: vec![Layout::English],
            ..Config::default()
        };
        let clock = Box::new(MonotonicClock::default());
        let mut comp = Compositor::new(config, Box::new(Headless::new(&[WIDE])), clock);
        let socket = dir.join("compositor");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        comp.set_listener(listener).unwrap();
        let mut command = Command::new(program(name));
        command.arg("--compositor").arg(&socket).args(args);
        if name == "ultar-terminal" {
            std::fs::write(dir.join("home").join(file), text).unwrap();
            command.arg("--home").arg(dir.join("home"));
            command.arg("--data").arg(dir.join("data"));
        } else {
            std::fs::write(dir.join("areas/documents").join(file), text).unwrap();
            command.arg("--areas").arg(dir.join("areas"));
            command.arg(format!("files://documents/{file}"));
        }
        let app = command
            .env("ULTAR_APP_DATA", dir.join("data"))
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut screen = Screen { comp, app, dir };
        let mapped = |c: &Compositor| c.state.windows.iter().any(|w| w.mapped);
        assert!(screen.until(|s| mapped(&s.comp)), "{name} shows its window");
        let whole = WindowState::Maximized;
        screen.comp.state.set_window_state(0, whole, None);
        assert!(screen.until(|s| s.middle().is_some()), "{name} fills it");
        screen
    }

    fn run(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.comp.dispatch(Some(Duration::from_millis(4))).unwrap();
        }
    }

    fn until(&mut self, mut done: impl FnMut(&mut Screen) -> bool) -> bool {
        let end = Instant::now() + WAIT;
        while !done(self) {
            if Instant::now() > end {
                return false;
            }
            self.run(Duration::from_millis(40));
        }
        true
    }

    /// Where the window's content lies on the screen.
    fn content(&self) -> Rect {
        self.comp.state.windows[0].content()
    }

    /// The lower middle of the picture the window gave last: neither the bars around the text nor
    /// a caret that blinks at its start. `None`: it has not drawn its new size yet.
    fn middle(&self) -> Option<Picture> {
        let window = self.comp.state.windows.first()?;
        let image = self.comp.state.surface(window.key)?.image.as_ref()?;
        let (c, whole) = (window.content(), image.bounds());
        let (w, h) = (whole.w, whole.h);
        if (w, h) != (c.w, c.h) {
            return None;
        }
        let row = |y| {
            let xs = w / 20..19 * w / 20;
            xs.map(move |x| image.pixel(x, y).unwrap_or(0)).collect()
        };
        Some((h * 2 / 5..h * 7 / 8).map(row).collect())
    }

    /// Waits until the picture stands still, and gives it.
    fn settled(&mut self) -> Picture {
        let mut last = self.middle();
        for _ in 0..100 {
            self.run(Duration::from_millis(500));
            let now = self.middle();
            if let Some(now) = now.clone().filter(|_| now == last) {
                return now;
            }
            last = now;
        }
        panic!("the picture never stands still");
    }

    fn inject(&mut self, kind: InputEventKind) {
        let device = InputDeviceId(0);
        self.comp.inject(&[InputEvent {
            device,
            time_us: 0,
            kind,
        }]);
    }

    /// A finger comes down in the middle of the content, `by` moves it, and it leaves again.
    fn swipe(&mut self, by: i32) {
        let c = self.content();
        let (x, y) = (c.x + c.w / 2, c.y + c.h * 3 / 5 - by / 2);
        let raw = |at: i32, of: u32| ((at as f64 + 0.5) * 65536.0 / f64::from(of)) as u16;
        let (x, slot) = (raw(x, WIDE.0), 0);
        self.inject(InputEventKind::TouchDown {
            slot,
            x,
            y: raw(y, WIDE.1),
        });
        for step in 1..=12 {
            self.run(Duration::from_millis(12));
            let y = raw(y + by * step / 12, WIDE.1);
            self.inject(InputEventKind::TouchMove { slot, x, y });
        }
        self.run(Duration::from_millis(12));
        self.inject(InputEventKind::TouchUp { slot });
    }

    fn key(&mut self, code: u16) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.inject(InputEventKind::Key { code, state });
            self.run(Duration::from_millis(12));
        }
    }
}

/// How far the picture moved from `before` to `after` (up: negative) when the finger moved `way`:
/// the place where a strip of the first is found in the second. `None`: nowhere.
fn moved(before: &Picture, after: &Picture, way: i32) -> Option<i32> {
    let (rows, strip) = (before.len() as i32, 60);
    // the strip that is still to be seen when the picture went with the finger
    let from = if way < 0 { rows - strip } else { 0 };
    let of = |p: &Picture, at: i32| p[at as usize..(at + strip) as usize].to_vec();
    let wanted = of(before, from);
    (0..=rows - strip)
        .filter(|at| of(after, *at) == wanted)
        .map(|at| at - from)
        .min_by_key(|by| (by - way).abs())
}

/// The picture of `screen` goes with the finger, up and down again.
fn goes_with_the_finger(screen: &mut Screen, first: i32, name: &str) {
    let text = |p: Picture| p.windows(2).filter(|w| w[0] != w[1]).count() > 100;
    let shown = screen.until(|s| s.middle().is_some_and(text));
    assert!(shown, "{name}: it shows its text");
    let mut before = screen.settled();
    for way in [first, -first] {
        screen.swipe(way);
        // whole lines alone, where the picture goes by lines
        let by = |p: &Picture| moved(&before, p, way);
        let far = |p: &Picture| by(p).is_some_and(|by| (by - way).abs() <= LINE);
        screen.until(|s| s.middle().is_some_and(|p| far(&p)));
        let after = screen.settled();
        assert!(far(&after), "{name}: {:?}, the finger {way}", by(&after));
        before = after;
    }
}

fn lines(count: usize) -> String {
    let line = |i: usize| format!("line {i} of the text, {}\n", i * 7919);
    (1..=count).map(line).collect()
}

const ENGLISH: [&str; 2] = ["--lang", "en"];

#[test]
fn the_text_of_the_editor_goes_with_the_finger() {
    let text = lines(400);
    let mut screen = Screen::new("ultar-editor", &ENGLISH, ("long.txt", &text));
    goes_with_the_finger(&mut screen, -WAY, "editor");
}

#[test]
fn the_paper_of_the_document_goes_with_the_finger() {
    let text = lines(400);
    let mut screen = Screen::new("ultar-doc", &ENGLISH, ("long.txt", &text));
    goes_with_the_finger(&mut screen, -WAY, "document");
}

#[test]
fn the_grid_of_the_sheet_goes_with_the_finger() {
    let row = |i: usize| format!("{i},{},{}\n", i * 7919, i * i);
    let text: String = (1..=400).map(row).collect();
    let mut screen = Screen::new("ultar-sheet", &ENGLISH, ("long.csv", &text));
    goes_with_the_finger(&mut screen, -WAY, "sheet");
}

/// The newest output is at the end: the finger moves down to see what came before.
#[test]
fn the_output_of_the_terminal_goes_with_the_finger() {
    let text = lines(400);
    let mut screen = Screen::new("ultar-terminal", &ENGLISH, ("long", &text));
    // "cat long" and Enter
    for code in [46, 30, 20, 57, 38, 24, 49, 34, 28] {
        screen.key(code);
    }
    goes_with_the_finger(&mut screen, WAY, "terminal");
}
