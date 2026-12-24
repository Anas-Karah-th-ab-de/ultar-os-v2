//! The screen of one device: a real compositor (headless) in a thread of the test, with the
//! hand of the person in front of it.

use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use ultar_compositor::backend::Headless;
use ultar_compositor::keymap::Layout;
use ultar_compositor::state::{Shown, Window};
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_surface::proto::{OutputId, Rights};

type Job = Box<dyn FnOnce(&mut Compositor) + Send>;

pub const TAB: u16 = 15;
pub const ENTER: u16 = 28;
pub const SHIFT: u16 = 42;
pub const DOWN: u16 = 108;
pub const ESCAPE: u16 = 1;

/// A picture: width, height, pixels `0xRRGGBB`.
pub type Picture = (u32, u32, Vec<u32>);

pub struct Display {
    jobs: mpsc::Sender<Job>,
    stop: Arc<AtomicBool>,
    pub socket: PathBuf,
}

fn event(kind: InputEventKind) -> InputEvent {
    InputEvent {
        device: InputDeviceId(0),
        time_us: 0,
        kind,
    }
}

fn picture(image: &ultar_compositor::pixels::Image) -> Picture {
    let pixels = image.data().iter().map(|p| p & 0xff_ffff).collect();
    (image.width(), image.height(), pixels)
}

impl Display {
    /// Listens at `socket`. The whole test runs as one user, so that user has every right
    /// (on a device each program has its own: `rootfs/etc/ultar/compositor-rights.toml`).
    pub fn start(socket: &Path, layout: Layout) -> Display {
        let listener = UnixListener::bind(socket).unwrap();
        let (jobs, inbox) = mpsc::channel::<Job>();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            let mut rights = RightsTable::default();
            rights.grant(ultar_service::effective_uid(), Rights::ALL);
            let config = Config {
                rights,
                cursor: false,
                inline_only: true,
                layouts: vec![layout],
                ..Config::default()
            };
            let screen = Box::new(Headless::new(&[(960, 640)]));
            let mut comp = Compositor::new(config, screen, Box::new(MonotonicClock::default()));
            comp.set_listener(listener).unwrap();
            while !flag.load(Ordering::SeqCst) {
                while let Ok(job) = inbox.try_recv() {
                    job(&mut comp);
                }
                let _ = comp.dispatch(Some(Duration::from_millis(5)));
            }
        });
        Display {
            jobs,
            stop,
            socket: socket.to_owned(),
        }
    }

    /// Runs `work` in the compositor's thread and returns its result.
    pub fn run<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Compositor) -> R + Send + 'static,
    ) -> R {
        let (tx, rx) = mpsc::channel();
        let job: Job = Box::new(move |comp| {
            let _ = tx.send(work(comp));
        });
        self.jobs.send(job).unwrap();
        rx.recv_timeout(Duration::from_secs(60)).unwrap()
    }

    /// The person presses and releases `code`, with `held` down.
    pub fn press(&self, held: &[u16], code: u16) {
        let down = held.iter().chain([&code]).map(|c| (*c, KeyState::Pressed));
        let up = [&code].into_iter().chain(held.iter().rev());
        let up = up.map(|c| (*c, KeyState::Released));
        let all: Vec<InputEvent> = down
            .chain(up)
            .map(|(code, state)| event(InputEventKind::Key { code, state }))
            .collect();
        self.run(move |comp| comp.inject(&all));
    }

    /// The person clicks at (`x`, `y`) of the screen.
    pub fn click(&self, x: f64, y: f64) {
        self.run(move |comp| {
            let (dx, dy) = (x - comp.state.pointer.x, y - comp.state.pointer.y);
            let (dx, dy) = (dx as f32, dy as f32);
            comp.inject(&[event(InputEventKind::PointerMotion { dx, dy })]);
            for pressed in [true, false] {
                let button = PointerButton::Primary;
                let kind = InputEventKind::PointerButton { button, pressed };
                comp.inject(&[event(kind)]);
            }
        });
    }

    /// Where the pointer is, and the window it is over.
    pub fn pointer(&self) -> (f64, f64, String) {
        self.run(|comp| {
            let p = &comp.state.pointer;
            let over = p.focus.and_then(|f| comp.state.surface(f.key));
            (p.x, p.y, over.map(|s| s.title.clone()).unwrap_or_default())
        })
    }

    /// What is on the screen.
    pub fn frame(&self) -> Picture {
        self.run(|comp| {
            comp.render_now();
            picture(comp.frame(OutputId(0)).unwrap())
        })
    }

    /// The id of the window titled `title`.
    pub fn window(&self, title: &str) -> Option<u32> {
        let title = title.to_owned();
        self.run(move |comp| {
            let state = &comp.state;
            let titled = |w: &&Window| {
                w.mapped && state.surface(w.key).is_some_and(|s| s.title == title)
            };
            state.windows.iter().find(titled).map(|w| w.id)
        })
    }

    /// What the app of window `id` drew last.
    pub fn content(&self, id: u32) -> Option<Picture> {
        self.run(move |comp| {
            let window = comp.state.windows.iter().find(|w| w.id == id)?;
            let surface = comp.state.surface(window.key)?;
            surface.image.as_ref().map(picture)
        })
    }

    /// A question of the system stands on the screen and has the keyboard.
    pub fn is_asked(&self) -> bool {
        self.run(|comp| {
            let focus = comp.state.focus;
            let front = |w: &&Window| Some(w.key) == focus;
            let window = comp.state.windows.iter().find(front);
            window.is_some_and(|w| w.secure && w.mapped)
        })
    }

    /// What another device sees of this one.
    pub fn shown(&self) -> Option<Shown> {
        self.run(|comp| comp.state.shown())
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
