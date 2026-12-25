//! Around the app: a compositor in a thread that does what it is told, and a launcher on a real bus
//! that hands over files as the person chose them.
#![allow(dead_code)] // each test uses its part

use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use ultar_bus::messages::camera::{Prepare, PrepareReply};
use ultar_bus::messages::filepick::Purpose;
use ultar_bus::messages::launcher::{
    Pick, PickReply, SaveBegin, SaveBeginReply, SaveEnd, SaveEndReply,
};
use ultar_bus::{
    Broker, Call, Client, ClientOptions, FixedIdentity, Identity, IncomingRequest, Policy,
};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, PointerButton};

type Order = Box<dyn FnOnce(&mut Compositor) + Send>;

/// A folder of the test's own.
pub fn dir(name: &str) -> PathBuf {
    let name = format!("ultar-werkstatt-e2e-{name}-{}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A compositor in a thread.
pub struct Screen {
    orders: Sender<Order>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Screen {
    pub fn new() -> Screen {
        let (orders, told): (Sender<Order>, Receiver<Order>) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let end = stop.clone();
        let thread = std::thread::spawn(move || {
            let config = Config {
                inline_only: true,
                cursor: false,
                ..Config::default()
            };
            let screen = Box::new(Headless::new(&[(1280, 900)]));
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

    pub fn client(&self) -> UnixStream {
        let (ours, theirs) = UnixStream::pair().unwrap();
        self.ask(move |comp| {
            comp.add_stream(theirs);
        });
        ours
    }

    /// Lets programs connect at `socket`, as the device's compositor does.
    pub fn listen(&self, socket: &Path) {
        let listener = UnixListener::bind(socket).unwrap();
        self.ask(move |comp| comp.set_listener(listener).unwrap());
    }

    /// Asks the window to close, as its close button does.
    pub fn close(&self) {
        self.ask(|comp| {
            let key = comp.state.windows.iter().find(|w| w.mapped).unwrap().key;
            comp.state.request_close(key);
        });
    }

    /// How many colours the window shows: a window with text has many, an empty one hardly any.
    pub fn colours(&self) -> usize {
        self.ask(|comp| {
            let screen = comp.state.layout.primary().unwrap().id;
            let picture = comp.render_reference(screen).unwrap();
            let pixels = picture.data().iter().copied();
            pixels.collect::<std::collections::HashSet<u32>>().len()
        })
    }

    /// Whether the app's window is on the screen.
    pub fn shown(&self) -> bool {
        self.ask(|comp| comp.state.windows.iter().any(|w| w.mapped))
    }

    /// The corner of the window's content.
    pub fn window(&self) -> (f64, f64) {
        self.ask(|comp| {
            let mut windows = comp.state.windows.iter();
            let at = windows.find(|w| w.mapped).unwrap().content();
            (f64::from(at.x), f64::from(at.y))
        })
    }

    fn input(&self, kind: InputEventKind) {
        let event = InputEvent {
            device: InputDeviceId(0),
            time_us: 0,
            kind,
        };
        self.ask(move |comp| comp.inject(&[event]));
    }

    pub fn point(&self, x: f64, y: f64) {
        let (px, py) = self.ask(|comp| (comp.state.pointer.x, comp.state.pointer.y));
        let (dx, dy) = ((x - px) as f32, (y - py) as f32);
        self.input(InputEventKind::PointerMotion { dx, dy });
    }

    pub fn press(&self, pressed: bool) {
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

/// What an app made on this device may do on the bus, as the shipped policy has it.
const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
pass_fd  = ["launcher.pick", "launcher.save_begin"]

[[rule]]
identity = "system.camerad"
register = ["camera"]

[[rule]]
identity = "app.*"
call     = ["launcher.pick", "launcher.save_begin", "launcher.save_end", "launcher.file_discard"]
pass_fd  = ["launcher.save_begin", "launcher.file_discard"]

[[rule]]
identity = "app.local.*"
call     = ["camera.prepare"]
"#;

/// The launcher: the person always chooses the same file, and saves into the folder "gewählt".
pub struct Launcher {
    dir: PathBuf,
    asked: Arc<AtomicUsize>,
    woken: Arc<AtomicBool>,
    _clients: Vec<Client>,
    _broker: Broker,
}

fn new_file(path: &Path) -> std::fs::File {
    let mut how = std::fs::OpenOptions::new();
    how.read(true).write(true).create_new(true);
    how.open(path).unwrap()
}

/// Answers the app's `camera.prepare`, and notes that it came.
fn stand_by(camerad: &Client) -> Arc<AtomicBool> {
    let woken = Arc::new(AtomicBool::new(false));
    let endpoint = camerad.register("camera").unwrap();
    let wake = woken.clone();
    std::thread::spawn(move || {
        endpoint.run(|request| {
            let _ = request.decode::<Prepare>().unwrap();
            wake.store(true, Ordering::SeqCst);
            let _ = request.reply(&PrepareReply { present: true });
        })
    });
    woken
}

/// Answers what the app asks of the launcher: `chosen` is what the person chooses to read, `to`
/// the folder they save in. Counts the questions.
fn hand_over(launcher: &Client, chosen: Option<PathBuf>, to: PathBuf) -> Arc<AtomicUsize> {
    let asked = Arc::new(AtomicUsize::new(0));
    let endpoint = launcher.register("launcher").unwrap();
    let count = asked.clone();
    std::fs::create_dir_all(&to).unwrap();
    std::thread::spawn(move || {
        endpoint.run(|request| match request.method() {
            Pick::METHOD => {
                pick(request, chosen.as_deref(), &to);
                count.fetch_add(1, Ordering::SeqCst);
            }
            SaveBegin::METHOD => {
                let copy = new_file(&to.join(".copy"));
                let reply = SaveBeginReply { ticket: 1 };
                let _ = request.reply_with_fds(&reply, &[copy.as_fd()]);
            }
            _ => {
                assert!(request.decode::<SaveEnd>().unwrap().keep);
                std::fs::rename(to.join(".copy"), to.join("Lager.xlsx")).unwrap();
                let _ = request.reply(&SaveEndReply { saved: true });
            }
        })
    });
    asked
}

fn pick(request: IncomingRequest, chosen: Option<&Path>, to: &Path) {
    let reply = |name: Option<String>| PickReply { name, path: None };
    let (name, file) = match (chosen, request.decode::<Pick>().unwrap().purpose) {
        (_, Purpose::Save) => ("Lager.xlsx".into(), new_file(&to.join("Lager.xlsx"))),
        (Some(path), Purpose::File) => {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::File::open(path).unwrap())
        }
        _ => {
            let _ = request.reply(&reply(None));
            return;
        }
    };
    let _ = request.reply_with_fds(&reply(Some(name)), &[file.as_fd()]);
}

impl Launcher {
    /// `chosen`: what the person chooses to read (`None`: they close the window again).
    pub fn new(dir: &Path, chosen: Option<PathBuf>) -> Launcher {
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
            .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
            .listen(&dir.join("camerad.sock"), fixed("system.camerad"))
            .listen(&dir.join("app.sock"), fixed("app.local.lager"))
            .start()
            .unwrap();
        let client = |name: &str| {
            let socket = dir.join(format!("{name}.sock"));
            Client::connect(&socket, ClientOptions::named(name)).unwrap()
        };
        let (launcher, camerad) = (client("launcher"), client("camerad"));
        Launcher {
            asked: hand_over(&launcher, chosen, dir.join("gewählt")),
            woken: stand_by(&camerad),
            dir: dir.to_owned(),
            _clients: vec![launcher, camerad],
            _broker: broker,
        }
    }

    /// The bus as the app has it.
    pub fn socket(&self) -> PathBuf {
        self.dir.join("app.sock")
    }

    /// How often the person was asked for a file.
    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    /// Whether the camera service was woken.
    pub fn woken(&self) -> bool {
        self.woken.load(Ordering::SeqCst)
    }

    /// The file the app wrote at the chosen place.
    pub fn saved(&self) -> PathBuf {
        self.dir.join("gewählt/Lager.xlsx")
    }
}
