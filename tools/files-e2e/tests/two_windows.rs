//! Items dragged from one window of Files to another (OFFEN-PLAN 9.4): the real loop of two
//! windows (`ultar_files::window::turn`) in a real compositor (headless, in a thread), driven by
//! the pointer alone. The items land in the folder under the pointer, and the window they came
//! from no longer shows them.

use std::cell::RefCell;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ultar_compositor::backend::Headless;
use ultar_compositor::geom::Rect;
use ultar_compositor::wm::Snap;
use ultar_compositor::{Compositor, Config, MonotonicClock};
use ultar_files::action::Target;
use ultar_files::fs::Fs;
use ultar_files::service::{Fake, FakePlaces};
use ultar_files::window::{turn, with_app};
use ultar_files::{App, Mode, Ports};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, PointerButton};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::proto::WindowState;
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Lang, Size};

type Order = Box<dyn FnOnce(&mut Compositor) + Send>;

/// A compositor in a thread that does what it is told.
struct Screen {
    orders: Sender<Order>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Screen {
    fn new() -> Screen {
        let (orders, told): (Sender<Order>, Receiver<Order>) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let end = stop.clone();
        let thread = std::thread::spawn(move || {
            let config = Config {
                inline_only: true,
                cursor: false,
                ..Config::default()
            };
            let screen = Box::new(Headless::new(&[(2400, 1000)]));
            let clock = Box::new(MonotonicClock::default());
            let mut comp = Compositor::new(config, screen, clock);
            while !end.load(Ordering::SeqCst) {
                for order in told.try_iter() {
                    order(&mut comp);
                }
                comp.dispatch(Some(Duration::from_millis(2))).unwrap();
            }
        });
        Screen {
            orders,
            stop,
            thread: Some(thread),
        }
    }

    /// Does `order` in the compositor and waits for its answer.
    fn ask<T: Send + 'static>(
        &self,
        order: impl FnOnce(&mut Compositor) -> T + Send + 'static,
    ) -> T {
        let (answer, answered) = channel();
        let order = move |comp: &mut Compositor| {
            let _ = answer.send(order(comp));
        };
        self.orders.send(Box::new(order)).unwrap();
        answered.recv().unwrap()
    }

    fn client(&self) -> UnixStream {
        let (ours, theirs) = UnixStream::pair().unwrap();
        self.ask(move |comp| {
            comp.add_stream(theirs);
        });
        ours
    }

    fn input(&self, kind: InputEventKind) {
        let event = InputEvent {
            device: InputDeviceId(0),
            time_us: 0,
            kind,
        };
        self.ask(move |comp| comp.inject(&[event]));
    }

    fn point(&self, x: f64, y: f64) {
        let (px, py) = self.ask(|comp| (comp.state.pointer.x, comp.state.pointer.y));
        let (dx, dy) = ((x - px) as f32, (y - py) as f32);
        self.input(InputEventKind::PointerMotion { dx, dy });
    }

    fn press(&self, pressed: bool) {
        let button = PointerButton::Primary;
        self.input(InputEventKind::PointerButton { button, pressed });
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The person's places in a folder of its own.
struct Places(PathBuf);

impl Places {
    fn new(name: &str) -> Places {
        let name = format!("ultar-files-e2e-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        for area in ["home", "documents", "downloads", "trash", "removable/usb0"] {
            std::fs::create_dir_all(dir.join(area)).unwrap();
        }
        Places(dir)
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn text(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.0.join(rel)).ok()
    }
}

impl Drop for Places {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tree(size: Size) -> Ui {
    let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
    let tr = ultar_files::i18n::translator(Lang::En);
    Ui::new(env, InputMode::Pointer, size, tr).unwrap()
}

/// A window of Files as the program makes it, on services that answer nothing.
struct Files {
    window: RefCell<UiWindow>,
    app: App,
}

impl Files {
    fn new(screen: &Screen, areas: &Path, uri: &str) -> Files {
        let client = Client::with_stream(screen.client(), "org.ultar.files").unwrap();
        let small = Size::new(1.0, 1.0);
        let config = WindowConfig::toplevel("Files");
        let mut window = UiWindow::new(client, &config, tree(small)).unwrap();
        let ports = Ports {
            launcher: Box::new(Fake::default()),
            volumes: Box::new(Fake::default()),
            foreign: Box::new(Fake::default()),
            pick: Box::new(Fake::default()),
            mesh: Box::new(Fake::default()),
            places: Box::new(FakePlaces::default()),
        };
        let ui = std::mem::replace(window.ui_mut(), tree(small));
        let root = Some(areas.to_owned());
        let fs = Fs::open(areas);
        let mut app = App::new(ui, fs, root, ports, Mode::Window, Some(uri)).unwrap();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        let window = RefCell::new(window);
        Files { window, app }
    }

    fn turn(&mut self) {
        let open = turn(&self.window, &mut self.app, Duration::from_millis(2));
        assert!(open.unwrap(), "the window closed itself");
    }

    /// The middle of `target`, from the window's corner.
    fn place(&mut self, target: &Target) -> Option<(f64, f64)> {
        let node = self.app.built().node(target)?;
        with_app(&self.window, &mut self.app, |app| {
            app.ui.layout();
            let middle = app.ui.rect(node)?.center();
            Some((f64::from(middle.x), f64::from(middle.y)))
        })
    }

    fn names(&self) -> Vec<&str> {
        let items = self.app.state.items.iter();
        items.map(|i| i.entry.name.as_str()).collect()
    }
}

/// Two windows beside each other: "Documents" on the left, "Downloads" on the right.
struct Two {
    left: Files,
    right: Files,
    screen: Screen,
    /// Where the content of each lies on the screen.
    at: [Rect; 2],
}

/// How many windows stand on the screen.
fn shown(screen: &Screen) -> usize {
    screen.ask(|comp| {
        let windows = comp.state.windows.iter();
        windows.filter(|w| w.mapped).count()
    })
}

fn two(places: &Places) -> Two {
    let screen = Screen::new();
    let mut left = Files::new(&screen, &places.0, "files://documents/");
    let from = Instant::now();
    while shown(&screen) < 1 {
        assert!(from.elapsed() < Duration::from_secs(30), "the first window");
        left.turn();
    }
    // the person opens the second: it comes in front of the first
    screen.ask(|comp| comp.state.set_focus(None));
    let mut two = Two {
        left,
        right: Files::new(&screen, &places.0, "files://downloads/"),
        screen,
        at: [Rect::default(); 2],
    };
    // each fills half of the screen, as with Super and an arrow
    two.until("both windows are shown", |two| shown(&two.screen) == 2);
    two.screen.ask(|comp| {
        for (i, half) in [Snap::Left, Snap::Right].into_iter().enumerate() {
            let state = WindowState::Normal;
            comp.state.set_window_state(i, state, Some(half));
        }
    });
    two.until("each fills its half", |two| {
        let contents = two.screen.ask(|comp| {
            let windows = comp.state.windows.iter();
            windows.map(|w| w.content()).collect::<Vec<Rect>>()
        });
        two.at.copy_from_slice(&contents);
        let [left, right] = &two.at;
        let drawn = |f: &Files| f.window.borrow_mut().ui_mut().size().w;
        let sizes = [drawn(&two.left), drawn(&two.right)];
        let same = |r: &Rect, w: f32| (r.w as f32 - w).abs() < 1.0;
        let beside = left.x + left.w <= right.x;
        beside && same(left, sizes[0]) && same(right, sizes[1])
    });
    two
}

impl Two {
    fn turns(&mut self, count: usize) {
        for _ in 0..count {
            self.left.turn();
            self.right.turn();
        }
    }

    /// Both windows go on until `done`.
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Two) -> bool) {
        let from = Instant::now();
        while !done(self) {
            assert!(from.elapsed() < Duration::from_secs(30), "never: {what}");
            self.turns(1);
        }
    }

    /// A place in the left (0) or right (1) window, on the screen.
    fn on_screen(&self, window: usize, place: (f64, f64)) -> (f64, f64) {
        let at = &self.at[window];
        (place.0 + f64::from(at.x), place.1 + f64::from(at.y))
    }

    /// The empty room below the items of a window.
    fn room(&self, window: usize) -> (f64, f64) {
        let at = &self.at[window];
        self.on_screen(window, (f64::from(at.w) * 0.7, f64::from(at.h) * 0.8))
    }

    /// Drags from `from` in the left window to the place `end` of the screen and lets go there.
    fn drag(&mut self, from: &Target, end: (f64, f64)) {
        let from = self.left.place(from).expect("the item is shown");
        let start = self.on_screen(0, from);
        self.screen.point(start.0, start.1);
        self.turns(3);
        self.screen.press(true);
        self.turns(3);
        for step in 1..=20 {
            let part = f64::from(step) / 20.0;
            let at = |a: f64, b: f64| a + (b - a) * part;
            self.screen.point(at(start.0, end.0), at(start.1, end.1));
            self.turns(2);
        }
        self.turns(5);
        self.screen.press(false);
        self.turns(3);
    }
}

fn item(name: &str) -> Target {
    Target::Item(name.to_owned())
}

#[test]
fn an_item_goes_to_the_folder_shown_in_the_other_window() {
    let places = Places::new("window");
    places.write("documents/Bericht.txt", "one");
    places.write("documents/bleibt.txt", "two");
    places.write("downloads/da.txt", "three");
    let mut two = two(&places);
    let room = two.room(1);
    two.drag(&item("Bericht.txt"), room);
    two.until("the file is in Downloads", |_| {
        places.text("downloads/Bericht.txt").is_some()
    });
    assert_eq!(places.text("downloads/Bericht.txt").unwrap(), "one");
    assert_eq!(places.text("documents/Bericht.txt"), None, "moved");
    // the window it lies in now shows it, and the one it came from no longer does
    two.until("both show it", |two| {
        let here = two.right.names().contains(&"Bericht.txt");
        here && two.left.names() == ["bleibt.txt"]
    });
}

#[test]
fn several_marked_items_go_into_the_folder_under_the_pointer() {
    let places = Places::new("folder");
    for name in ["a.txt", "b.txt", "c.txt"] {
        places.write(&format!("documents/{name}"), name);
    }
    places.write("downloads/Reise/alt.txt", "old");
    let mut two = two(&places);
    let marked = ["a.txt", "b.txt"];
    two.left.app.state.selected = marked.map(str::to_owned).to_vec();
    let left = &mut two.left;
    with_app(&left.window, &mut left.app, |app| app.rebuild()).unwrap();
    two.turns(3);
    let folder = two.right.place(&item("Reise")).unwrap();
    let folder = two.on_screen(1, folder);
    two.drag(&item("b.txt"), folder);
    two.until("both files are in the folder", |_| {
        let there = |n: &&str| places.text(&format!("downloads/Reise/{n}")).is_some();
        marked.iter().all(there)
    });
    assert_eq!(places.text("documents/c.txt").unwrap(), "c.txt");
    assert_eq!(places.text("documents/a.txt"), None);
}

#[test]
fn a_drag_that_comes_back_or_ends_nowhere_changes_nothing() {
    let places = Places::new("nowhere");
    places.write("documents/Bericht.txt", "one");
    let mut two = two(&places);
    // on the title bar of the other window: outside the content of both
    let title = f64::from(two.at[1].y) - 10.0;
    let (x, _) = two.room(1);
    two.drag(&item("Bericht.txt"), (x, title));
    // and in the room of its own folder
    let own = two.room(0);
    two.drag(&item("Bericht.txt"), own);
    two.turns(30);
    assert_eq!(places.text("documents/Bericht.txt").unwrap(), "one");
    let downloads = std::fs::read_dir(places.0.join("downloads")).unwrap();
    assert_eq!(downloads.count(), 0);
    // the window works on: the item can still be chosen with a click
    let at = two.left.place(&item("Bericht.txt")).unwrap();
    let (x, y) = two.on_screen(0, at);
    two.screen.point(x, y);
    two.screen.press(true);
    two.screen.press(false);
    two.until("it is chosen", |two| {
        two.left.app.state.selected == ["Bericht.txt"]
    });
}
