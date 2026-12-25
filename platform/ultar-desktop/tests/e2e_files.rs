//! End to end: the files source of the search in the running shell. The real compositor
//! (headless), the real shell program on its own thread with `--areas` pointing at areas on
//! disk, a stand-in launcher on a real bus. Super opens the start surface, the name is typed
//! on the keyboard; the shell walks the areas on its worker while the surface is open, the
//! file appears among the results, and a real click on it asks the launcher which app opens
//! its URI and starts that app on it. A file an app opened (`launcher.file_used`) is in the
//! start's "Recent" and kept beside the shell.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{
    FileUsed, InstanceState, List, ListReply, Resolve, ResolveReply, Start, StartReply,
    SERVICE as LAUNCHER,
};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::keymap::Layout;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::Options;
use ultar_desktop::model::file_search::FoundFile;
use ultar_desktop::model::history::Record;
use ultar_desktop::model::search::Hit;
use ultar_desktop::model::Open;
use ultar_desktop::view::Target;
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState, PointerButton};
use ultar_surface::proto::{Rights, Role};
use ultar_ui::geom::Rect;

const W: u32 = 1280;
const H: u32 = 800;
const SUPER: u16 = 125;
/// b e r i c h t on the English layout.
const BERICHT: [u16; 7] = [48, 18, 19, 23, 46, 35, 20];

fn my_uid() -> u32 {
    let (a, _b) = UnixStream::pair().unwrap();
    ultar_compositor::server::peer_of(&a).uid
}

/// What the stand-in launcher was asked.
#[derive(Default)]
struct Asked {
    resolved: Vec<String>,
    starts: Vec<(String, Option<String>)>,
}

/// What the shell shows, after each turn of its loop.
#[derive(Default)]
struct Seen {
    open: Open,
    query: String,
    hit: Option<(bool, Rect)>,
    recent: Vec<Record>,
}

struct World {
    dir: PathBuf,
    comp: Compositor,
    asked: Arc<Mutex<Asked>>,
    seen: Arc<Mutex<Seen>>,
    stop: Arc<AtomicBool>,
    shell: Option<std::thread::JoinHandle<()>>,
}

/// The person's areas: a report in the documents, an old one in the trash.
fn areas(dir: &Path) -> PathBuf {
    let root = dir.join("areas");
    for area in ["documents", "downloads", "trash"] {
        std::fs::create_dir_all(root.join(area)).unwrap();
    }
    std::fs::write(root.join("documents/Bericht 2026.pdf"), b"%PDF").unwrap();
    std::fs::write(root.join("trash/Bericht alt.pdf"), b"%PDF").unwrap();
    root
}

fn report() -> Target {
    Target::Result(Hit::File(FoundFile {
        area: "documents",
        folders: Vec::new(),
        name: "Bericht 2026.pdf".into(),
    }))
}

impl World {
    fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("udesk-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut rights = RightsTable::default();
        rights.grant(my_uid(), Rights::ALL);
        let config = Config {
            rights,
            inline_only: true,
            cursor: false,
            layouts: vec![Layout::English],
            lang: ultar_ui::Lang::En,
            ..Config::default()
        };
        let mut comp = Compositor::new(
            config,
            Box::new(Headless::new(&[(W, H)])),
            Box::new(MonotonicClock::default()),
        );
        let socket = dir.join("c.sock");
        comp.set_listener(UnixListener::bind(&socket).unwrap())
            .unwrap();
        let bus = dir.join("bus.sock");
        let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&bus, identity)
            .start()
            .unwrap();
        std::mem::forget(broker);
        let stop = Arc::new(AtomicBool::new(false));
        let asked = Arc::new(Mutex::new(Asked::default()));
        launcher(&bus, &stop, &asked);
        let options = Options {
            compositor: socket,
            bus: Some(bus),
            lang: ultar_i18n::Lang::En,
            light: false,
            bar: None,
            state: Some(dir.join("state")),
            desk_folder: None,
            areas: Some(areas(&dir)),
        };
        let seen = Arc::new(Mutex::new(Seen::default()));
        let shell = run_shell(options, stop.clone(), seen.clone());
        World {
            dir,
            comp,
            asked,
            seen,
            stop,
            shell: Some(shell),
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
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "timed out waiting for: {what}"
            );
            self.comp.dispatch(Some(Duration::from_millis(10))).unwrap();
        }
        self.pump(80);
    }

    /// The bar stands there: from now on the shell takes keys.
    fn bar(&self) -> bool {
        let state = &self.comp.state;
        let mut layers = state.layers.iter().filter_map(|k| state.surface(*k));
        layers.any(|s| matches!(s.role, Role::Panel { .. }) && s.image.is_some())
    }

    /// The screen place of the popup (the start surface).
    fn popup(&self) -> Option<Rect> {
        let c = &self.comp;
        let key = *c.state.layers.iter().find(|k| {
            let role = c.state.surface(**k).map(|s| s.role);
            matches!(role, Some(Role::Popup { .. }))
        })?;
        let r = c.state.layer_rect(key)?;
        Some(Rect::new(r.x as f32, r.y as f32, r.w as f32, r.h as f32))
    }

    fn input(&mut self, kind: InputEventKind) {
        self.comp.inject(&[InputEvent {
            device: InputDeviceId(0),
            time_us: 0,
            kind,
        }]);
    }

    fn key(&mut self, code: u16) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.input(InputEventKind::Key { code, state });
        }
        self.pump(40);
    }

    fn click_at(&mut self, x: f32, y: f32) {
        let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0).clamp(0.0, 65535.0) as u16;
        let (x, y) = (abs(x, W), abs(y, H));
        self.input(InputEventKind::PointerAbsolute { x, y });
        self.pump(60);
        for pressed in [true, false] {
            self.input(InputEventKind::PointerButton {
                button: PointerButton::Primary,
                pressed,
            });
            self.pump(60);
        }
    }

    fn asked(&self) -> std::sync::MutexGuard<'_, Asked> {
        self.asked.lock().unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(shell) = self.shell.take() {
            let start = Instant::now();
            while !shell.is_finished() && start.elapsed() < Duration::from_secs(5) {
                let _ = self.comp.dispatch(Some(Duration::from_millis(10)));
            }
            let _ = shell.join();
        }
    }
}

/// The shell program, turn after turn, telling what it shows.
fn run_shell(
    options: Options,
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut app = ultar_desktop::app::desktop::DesktopApp::start(
            &options,
            "anas",
            Arc::new(ultar_desktop::model::time::SystemClock::default()),
        )
        .unwrap();
        while !stop.load(Ordering::SeqCst) {
            if app.turn().is_err() {
                break;
            }
            let mut s = seen.lock().unwrap();
            s.open = app.shell().d.open;
            s.query = app.shell().d.overview.query.clone();
            s.hit = app.locate(&report());
            s.recent = app.shell().d.overview.history.entries.clone();
        }
    })
}

/// The stand-in launcher: no apps listed, a PDF opens with `pdf`, starts are recorded.
fn launcher(bus: &Path, stop: &Arc<AtomicBool>, asked: &Arc<Mutex<Asked>>) {
    let (bus, stop, asked) = (bus.to_owned(), stop.clone(), asked.clone());
    std::thread::spawn(move || {
        let client = Client::connect(&bus, ClientOptions::named("launcher")).unwrap();
        let endpoint = client.register(LAUNCHER).unwrap();
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            if request.decode::<List>().is_ok() {
                let _ = request.reply(&ListReply::default());
            } else if let Ok(r) = request.decode::<Resolve>() {
                let pdf = r.uri.ends_with(".pdf").then(|| "pdf".to_owned());
                asked.lock().unwrap().resolved.push(r.uri);
                let _ = request.reply(&ResolveReply { app: pdf });
            } else if let Ok(s) = request.decode::<Start>() {
                let opened = s.uri.is_some();
                asked.lock().unwrap().starts.push((s.app, s.uri));
                let _ = request.reply(&StartReply {
                    state: InstanceState::Running,
                    pid: 4242,
                    already: false,
                    opened,
                });
            }
        }
    });
}

#[test]
fn a_file_typed_in_the_search_appears_and_a_click_opens_it_with_its_app() {
    let mut w = World::new("files");
    w.until("the bar", World::bar);
    w.key(SUPER);
    w.until("the start surface", |w| {
        matches!(w.seen.lock().unwrap().open, Open::Start(_))
    });
    for code in BERICHT {
        w.key(code);
    }
    w.until("the typed name", |w| {
        w.seen.lock().unwrap().query == "bericht"
    });
    w.until("the file among the results", |w| {
        w.seen.lock().unwrap().hit.is_some()
    });
    let (in_popup, r) = w.seen.lock().unwrap().hit.unwrap();
    assert!(in_popup, "the result is on the start surface");
    let at = w.popup().unwrap();
    w.click_at(at.x + r.x + r.w / 2.0, at.y + r.y + r.h / 2.0);
    let uri = "files://documents/Bericht%202026.pdf";
    w.until("the launcher starts the PDF app on the file", |w| {
        w.asked()
            .starts
            .iter()
            .any(|(app, u)| app == "pdf" && u.as_deref() == Some(uri))
    });
    assert_eq!(
        w.asked().resolved,
        [uri],
        "only the clicked file, never the trash"
    );
    w.until("the surface closed", |w| {
        w.seen.lock().unwrap().open == Open::None
    });
}

/// OFFEN-PLAN 11.24 (c): what the launcher says an app opened is in "Recent" (one entry, however
/// its address was written) and kept in the person's file; a new file that went again is not.
#[test]
fn a_file_an_app_opened_is_remembered_and_kept() {
    let mut w = World::new("used");
    w.pump(300);
    let launcher = Client::connect(&w.dir.join("bus.sock"), ClientOptions::named("used")).unwrap();
    let used = |uri: &str, name: &str, gone: bool| {
        let (app, uri, name) = ("editor".into(), uri.to_owned(), name.to_owned());
        let used = FileUsed {
            app,
            uri,
            name,
            gone,
        };
        launcher.publish(&used).unwrap();
    };
    let kept = w.dir.join("state/anas/history.json");
    let file = |name: &str| Record::File(format!("files://documents/{name}"), name.to_owned());
    let is = |w: &World, wanted: &[Record]| {
        let text = std::fs::read_to_string(&kept).unwrap_or_default();
        let on_disk: Vec<Record> = serde_json::from_str(&text).unwrap_or_default();
        w.seen.lock().unwrap().recent == wanted && on_disk == wanted
    };
    used("files://documents/%C3%BCben.txt", "üben.txt", false);
    used("files://documents/plan.txt", "plan.txt", false);
    used("files://documents/üben.txt", "üben.txt", false);
    let both = [file("üben.txt"), file("plan.txt")];
    w.until("both files, each once", |w| is(w, &both));
    used("files://documents/plan.txt", "plan.txt", true);
    w.until("the new file that went again", |w| is(w, &both[..1]));
    used("https://example.org/a", "a", false);
    w.pump(300);
    assert!(is(&w, &both[..1]), "only a file of the areas");
}
