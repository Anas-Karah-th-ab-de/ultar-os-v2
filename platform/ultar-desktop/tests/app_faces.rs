//! End to end: an app that shows a window before the launcher listed it (the first start: the
//! system's own apps are still registering) gets its name and symbol as soon as the launcher
//! knows it, and a program from another system the picture it brought. The real compositor
//! (headless), the bus broker with stand-ins for the launcher and the foreign service, and the
//! desktop shell over real sockets.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::foreign::{self, Choices, ForeignApp, Source};
use ultar_bus::messages::foreign_symbol;
use ultar_bus::messages::launcher::{AppStatus, List, ListReply};
use ultar_bus::{Broker, Call, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::desktop::DesktopApp;
use ultar_desktop::app::Options;
use ultar_surface::client::{Client as Surface, Window, WindowConfig};
use ultar_surface::proto::{Event, Rights};
use ultar_ui::icon::IconId;

const PAINT: &str = "foreign.exe-paint";
const LIMIT: Duration = Duration::from_secs(20);

fn status(app: &str) -> AppStatus {
    AppStatus {
        app: app.into(),
        uid: 0,
        profile: "app.standard".into(),
        version: "1".into(),
        instances: Vec::new(),
        size_bytes: None,
    }
}

/// The launcher: its first answer lacks what is still registering.
fn launcher(bus: &Path, asked: Arc<AtomicUsize>, stop: Arc<AtomicBool>) {
    let client = Client::connect(bus, ClientOptions::named("launcher")).unwrap();
    let end = client.register("launcher").unwrap();
    std::thread::spawn(move || {
        let _connection = client;
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = end.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            if request.method() != List::METHOD {
                let _ = request.fail(ErrorCode::UnknownMethod);
                continue;
            }
            let first = asked.fetch_add(1, Ordering::SeqCst) == 0;
            let _ = request.respond::<List>(|_| {
                let mut apps = vec![status("files")];
                if !first {
                    apps.extend([status("camera"), status(PAINT)]);
                }
                Ok(ListReply { apps })
            });
        }
    });
}

/// The service of the programs from other systems, with one Windows program.
fn foreign_service(bus: &Path, icon: PathBuf, stop: Arc<AtomicBool>) {
    let client = Client::connect(bus, ClientOptions::named("foreign")).unwrap();
    let end = client.register("foreign").unwrap();
    std::thread::spawn(move || {
        let _connection = client;
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = end.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            let _ = request.respond::<foreign::List>(|_| {
                Ok(foreign::ListReply {
                    apps: vec![ForeignApp {
                        id: PAINT.into(),
                        name: "Paint Classic".into(),
                        names: Vec::new(),
                        source: Source::Exe,
                        package: "paint".into(),
                        version: "1".into(),
                        icon: icon.to_string_lossy().into_owned(),
                        choices: Choices::default(),
                        android: Vec::new(),
                    }],
                })
            });
        }
    });
}

/// A window of the app `id`, until `stop`.
fn window(socket: PathBuf, id: &'static str, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut c = Surface::connect(&socket, id).unwrap();
        let mut win = Window::create(&mut c, &WindowConfig::toplevel("Title")).unwrap();
        while !stop.load(Ordering::SeqCst) {
            let Ok(event) = c.next_event(Some(Duration::from_millis(20))) else {
                break;
            };
            let Some(e) = event else { continue };
            if let (true, Event::Configure(cf), true) = (win.handle(&e), &e, win.can_draw()) {
                let px = vec![0x80u8; (cf.width * cf.height * 4) as usize];
                let _ = win.present(&mut c, &px, (cf.width, cf.height), &[]);
            }
        }
    })
}

/// Id, name and symbol of every tile of the bar.
type Tiles = Vec<(String, String, IconId)>;

fn shell(
    options: Options,
    tiles: Arc<Mutex<Tiles>>,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let clock = Arc::new(ultar_desktop::model::time::SystemClock::default());
        let mut app = DesktopApp::start(&options, "anas", clock).unwrap();
        let tr = ultar_desktop::i18n::translator(ultar_i18n::Lang::En).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            let now = app.shell().d.bar_apps();
            let tile = |t: &ultar_desktop::model::apps::BarApp| {
                (t.app.id.clone(), t.app.display_name(&tr), t.app.icon)
            };
            *tiles.lock().unwrap() = now.iter().map(tile).collect();
        }
    })
}

fn compositor(socket: &Path) -> Compositor {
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
    let screen = Box::new(Headless::new(&[(1280, 800)]));
    let mut comp = Compositor::new(config, screen, Box::new(MonotonicClock::default()));
    comp.set_listener(UnixListener::bind(socket).unwrap())
        .unwrap();
    comp
}

struct World {
    dir: PathBuf,
    comp: Compositor,
    _broker: Broker,
    tiles: Arc<Mutex<Tiles>>,
    /// How often the launcher was asked for its list.
    asked: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl World {
    fn new() -> World {
        let dir = std::env::temp_dir().join(format!("udesk-faces-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (socket, bus) = (dir.join("c.sock"), dir.join("bus.sock"));
        let comp = compositor(&socket);
        let identity = Arc::new(FixedIdentity::new(Identity::new("system.shell").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&bus, identity)
            .start()
            .unwrap();
        let icon = dir.join("paint.png");
        let raw = foreign_symbol::encode(1, 1, &[200, 0, 0, 255]).unwrap();
        std::fs::write(icon.with_extension(foreign_symbol::EXTENSION), raw).unwrap();
        let mut world = World {
            dir,
            comp,
            _broker: broker,
            tiles: Arc::default(),
            asked: Arc::default(),
            stop: Arc::default(),
            threads: Vec::new(),
        };
        launcher(&bus, world.asked.clone(), world.stop.clone());
        foreign_service(&bus, icon, world.stop.clone());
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
        let shell = shell(options, world.tiles.clone(), world.stop.clone());
        world.threads.push(shell);
        world
    }

    fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Tiles) -> bool) {
        let start = Instant::now();
        loop {
            let tiles = self.tiles.lock().unwrap().clone();
            if done(&tiles) {
                return;
            }
            assert!(start.elapsed() < LIMIT, "{what}: {tiles:?}");
            self.pump(10);
        }
    }

    fn sign(&self, id: &str) -> Option<IconId> {
        let tiles = self.tiles.lock().unwrap();
        tiles.iter().find(|(i, ..)| i == id).map(|(.., icon)| *icon)
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    fn end(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let start = Instant::now();
        while self.threads.iter().any(|t| !t.is_finished()) {
            assert!(start.elapsed() < LIMIT, "a thread hangs");
            self.pump(10);
        }
        self.threads.into_iter().for_each(|t| t.join().unwrap());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_running_app_gets_its_name_and_symbol_once_the_launcher_knows_it() {
    let mut w = World::new();
    w.until("the bar", |t| !t.is_empty());
    assert_eq!(w.asked(), 1);
    for id in ["org.ultar.camera", PAINT, "acme.unlisted"] {
        let (socket, stop) = (w.dir.join("c.sock"), w.stop.clone());
        w.threads.push(window(socket, id, stop));
    }
    let named = |t: &Tiles, id: &str, name: &str| t.iter().any(|(i, n, _)| i == id && n == name);
    w.until("the camera", |t| named(t, "org.ultar.camera", "Camera"));
    w.until("the program", |t| named(t, PAINT, "Paint Classic"));
    w.until("the third", |t| {
        t.iter().any(|(i, ..)| i == "acme.unlisted")
    });
    assert_eq!(w.sign("org.ultar.camera"), Some(IconId::Video));
    let own = w.sign(PAINT);
    assert!(matches!(own, Some(IconId::Own(_))), "{own:?}");
    // an app the launcher never lists is not asked for again and again
    let settled = w.asked();
    assert!(settled <= 4, "{settled}");
    w.pump(600);
    assert_eq!(w.asked(), settled);
    w.end();
}
