//! The programs of the shell on the real compositor (headless) and a real bus while the look of
//! the settings changes: what a surface says and the side it is read from belong together, also
//! when the compositor has not heard of the new language yet (found 24.12.2026 in QEMU: an
//! English question laid out from right to left), and the lock screen shows the colours of the
//! theme pack in use.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{DeviceKind, Stage};
use ultar_bus::messages::mesh_dialog::AskHandoff;
use ultar_bus::messages::settings::{Changed, Get, GetReply, SettingValue};
use ultar_bus::messages::sysdialog::{ActionSubject, AskPermission, Authenticate, Permission};
use ultar_bus::messages::volumes::{DriveKind, Mounted, VolumesState};
use ultar_bus::{Broker, BusError, Call, Client, ClientOptions, ErrorCode};
use ultar_bus::{FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::{lock::LockApp, sysdialog::DialogApp, Options};
use ultar_desktop::model::time::SystemClock;
use ultar_desktop::view::Target;
use ultar_i18n::{Direction, Lang};
use ultar_surface::proto::Rights;

const WAIT: Duration = Duration::from_secs(20);

/// The compositor (it keeps speaking Arabic: nobody tells it the language, as when the display
/// service comes later), the bus and a settings service with `values`.
struct World {
    comp: Compositor,
    dir: PathBuf,
    client: Client,
    stop: Arc<AtomicBool>,
}

impl World {
    fn new(tag: &str, values: &[(&'static str, &'static str)]) -> World {
        let dir = std::env::temp_dir().join(format!("udesk-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, _b) = UnixStream::pair().unwrap();
        let mut rights = RightsTable::default();
        rights.grant(ultar_compositor::server::peer_of(&a).uid, Rights::ALL);
        let config = Config {
            rights,
            inline_only: true,
            cursor: false,
            ..Config::default()
        };
        assert_eq!(config.lang, Lang::Ar, "the compositor's start language");
        let mut comp = Compositor::new(
            config,
            Box::new(Headless::new(&[(1280, 800)])),
            Box::new(MonotonicClock::default()),
        );
        comp.set_listener(UnixListener::bind(dir.join("c.sock")).unwrap())
            .unwrap();
        let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
        let broker = Broker::builder(Policy::allow_all())
            .listen(&dir.join("bus.sock"), identity)
            .start()
            .unwrap();
        std::mem::forget(broker);
        let stop = Arc::new(AtomicBool::new(false));
        settings(&dir.join("bus.sock"), &stop, values.to_vec());
        let client = connect(&dir.join("bus.sock"));
        World {
            comp,
            dir,
            client,
            stop,
        }
    }

    fn options(&self) -> Options {
        Options {
            compositor: self.dir.join("c.sock"),
            bus: Some(self.dir.join("bus.sock")),
            lang: Lang::Ar,
            light: false,
            bar: None,
            state: None,
            desk_folder: None,
            areas: None,
        }
    }

    /// A setting changes, as the settings service tells it.
    fn change(&self, key: &str, value: &str) {
        let (key, value) = (key.into(), SettingValue::Text(value.into()));
        self.client.publish(&Changed { key, value }).unwrap();
    }

    fn until(&mut self, what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < WAIT, "timed out waiting for: {what}");
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    /// How high the question on the screen is, as the compositor shows it.
    fn dialog_height(&self) -> Option<f32> {
        let dialog = self.comp.state.windows.iter().find(|w| w.secure)?;
        Some(dialog.content().h as f32)
    }

    /// The program ends with the test.
    fn end(mut self, program: std::thread::JoinHandle<()>) {
        self.stop.store(true, Ordering::SeqCst);
        self.until("the end", || program.is_finished());
        program.join().unwrap();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn connect(bus: &Path) -> Client {
    Client::connect(bus, ClientOptions::named("test")).unwrap()
}

/// The stand-in settings service: it knows `values` and answers nothing for other keys.
fn settings(bus: &Path, stop: &Arc<AtomicBool>, values: Vec<(&'static str, &'static str)>) {
    let client = connect(bus);
    let endpoint = client.register("settings").unwrap();
    let stop = stop.clone();
    std::thread::spawn(move || {
        let _keep = client;
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            let _ = request.respond::<Get>(|get| {
                let value = values.iter().find(|(k, _)| *k == get.key);
                Ok(GetReply {
                    value: value.map(|(_, v)| SettingValue::Text((*v).into())),
                })
            });
        }
    });
}

/// Asks until the dialog service is on the bus; the answer never comes.
fn ask<C: Call + Send + 'static>(bus: PathBuf, question: C) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let client = connect(&bus);
        let start = Instant::now();
        while start.elapsed() < WAIT {
            let asked = client.call(&question, Duration::from_secs(8));
            let missing = BusError::Remote(ErrorCode::UnknownService).to_string();
            if asked.err().map(|e| e.to_string()) != Some(missing) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    })
}

/// The dialog speaks English because the settings say so after its start: it is read from the
/// left, though the compositor's configure still says "right to left".
#[test]
fn a_question_is_read_from_the_side_of_its_language() {
    let mut w = World::new("ldir", &[]);
    let seen: Arc<Mutex<Option<(Lang, Direction)>>> = Arc::default();
    let (options, stop, out) = (w.options(), w.stop.clone(), seen.clone());
    let program = std::thread::spawn(move || {
        let mut app = DialogApp::start(&options, Arc::new(SystemClock::default())).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            let env = app
                .shown_view()
                .map(|v| (v.ui.env().lang, v.ui.env().direction));
            *out.lock().unwrap() = env;
        }
    });
    let question = AskPermission {
        app_id: "camera".into(),
        app_name: "app.camera".into(),
        permission: Permission::Camera,
        reason: None,
    };
    let ask = ask(w.dir.join("bus.sock"), question);
    let now = seen.clone();
    w.until("the question in Arabic", move || {
        *now.lock().unwrap() == Some((Lang::Ar, Direction::Rtl))
    });
    w.change("region.language", "en");
    let now = seen.clone();
    w.until("the question in English, from the left", move || {
        *now.lock().unwrap() == Some((Lang::En, Direction::Ltr))
    });
    w.end(program);
    let _ = ask.join();
}

/// Another device wants to see this screen, on 1280 × 800: the answers stand in the dialog, whole
/// (the compositor gave every question half a window, and both buttons were cut off).
#[test]
fn a_long_question_shows_its_answers_on_a_small_screen() {
    let mut w = World::new("llong", &[]);
    let seen: Arc<Mutex<Option<(f32, f32)>>> = Arc::default();
    let (options, stop, out) = (w.options(), w.stop.clone(), seen.clone());
    let program = std::thread::spawn(move || {
        let mut app = DialogApp::start(&options, Arc::new(SystemClock::default())).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            *out.lock().unwrap() = app.shown_view().and_then(|v| {
                let of = |t| v.node(t).and_then(|n| v.ui.rect(n));
                let (yes, no) = (of(&Target::AllowOnce)?, of(&Target::Deny)?);
                Some(((yes.y + yes.h).max(no.y + no.h), v.ui.size().h))
            });
        }
    });
    let question = AskHandoff {
        from_name: "Laptop".into(),
        from_kind: DeviceKind::Desktop,
        title: String::new(),
        app: String::new(),
        size: None,
        stage: Stage::RemoteView,
        draft: false,
    };
    let ask = ask(w.dir.join("bus.sock"), question);
    let now = seen.clone();
    w.until("both answers inside the dialog", move || {
        let last = *now.lock().unwrap();
        last.is_some_and(|(end, height)| end > 300.0 && end + 20.0 <= height)
    });
    let height = seen.lock().unwrap().map(|(_, h)| h);
    assert_eq!(w.dialog_height(), height, "as large on the screen");
    w.end(program);
    let _ = ask.join();
}

/// A question stands on the screen while the language changes: its window follows the longer or
/// shorter text, and the answers stay inside (two installed devices, 1600 × 900 points,
/// 25.12.2026: a file from the other device could not be accepted without a keyboard).
#[test]
fn a_question_keeps_its_answers_in_sight_in_every_language() {
    let mut w = World::new("lgrow", &[("region.language", "ar")]);
    let seen: Arc<Mutex<Option<(Lang, f32, f32)>>> = Arc::default();
    let (options, stop, out) = (w.options(), w.stop.clone(), seen.clone());
    let program = std::thread::spawn(move || {
        let mut app = DialogApp::start(&options, Arc::new(SystemClock::default())).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            *out.lock().unwrap() = app.shown_view().and_then(|v| {
                let yes = v.ui.rect(v.node(&Target::AllowOnce)?)?;
                Some((v.ui.env().lang, v.ui.size().h, yes.y + yes.h))
            });
        }
    });
    let question = AskHandoff {
        from_name: "ultar-pc".into(),
        from_kind: DeviceKind::Desktop,
        title: "Gruss.txt".into(),
        app: String::new(),
        size: Some(12),
        stage: Stage::File,
        draft: false,
    };
    let ask = ask(w.dir.join("bus.sock"), question);
    let mut heights = Vec::new();
    for (lang, name) in [(Lang::Ar, "ar"), (Lang::De, "de"), (Lang::En, "en")] {
        w.change("region.language", name);
        let now = seen.clone();
        w.until("the question in the language", move || {
            now.lock().unwrap().is_some_and(|(l, ..)| l == lang)
        });
        let start = Instant::now();
        loop {
            let (_, needs, answer) = seen.lock().unwrap().unwrap();
            let window = w.dialog_height();
            if window == Some(needs.ceil()) && answer + 20.0 <= needs {
                heights.push(needs as u32);
                break;
            }
            let late = start.elapsed() >= WAIT;
            assert!(
                !late,
                "{lang:?}: {window:?} for {needs}, answers end at {answer}"
            );
            w.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }
    assert!(
        heights[0] < heights[1],
        "the German text is longer: {heights:?}"
    );
    w.end(program);
    let _ = ask.join();
}

/// A question names a file on a stick, and the drive service has not spoken yet: the question is
/// there all the same and says "USB drive". When the service tells of the stick, the words on the
/// screen have its name; the kernel's (`usb0-2048`) never stands there.
#[test]
fn a_question_does_not_wait_for_the_name_of_a_drive() {
    let mut w = World::new("ldrive", &[("region.language", "en")]);
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let (options, stop, out) = (w.options(), w.stop.clone(), seen.clone());
    let program = std::thread::spawn(move || {
        let mut app = DialogApp::start(&options, Arc::new(SystemClock::default())).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            let Some(view) = app.shown_view() else {
                continue;
            };
            let tree = view.ui.a11y_tree();
            let words = tree.iter().map(|n| n.describe(view.ui.translator()));
            let words = words.collect::<Vec<_>>().join("\n");
            let mut seen = out.lock().unwrap();
            if seen.last() != Some(&words) {
                seen.push(words);
            }
        }
    });
    let place = "files://removable/usb0-2048/Fotos/a.pdf";
    let subject = ActionSubject::new("file_open", &[("place", place), ("page", "")]);
    let question = Authenticate {
        app_id: "helper".into(),
        app_name: "helper".into(),
        action: subject.text(),
        subject: Some(subject),
    };
    let ask = ask(w.dir.join("bus.sock"), question);
    let says = |what: &'static str| {
        let seen = seen.clone();
        move || {
            let seen = seen.lock().unwrap();
            seen.last().is_some_and(|words| words.contains(what))
        }
    };
    w.until("the question", says("USB drive › Fotos › a.pdf"));
    let stick = Mounted {
        id: "kern:usb0-2048".into(),
        uri: "file:///media/usb0-2048".into(),
        kind: DriveKind::Usb,
        label: "URLAUB".into(),
        ..Mounted::default()
    };
    let told = VolumesState {
        mounted: vec![stick],
        ..VolumesState::default()
    };
    w.client.publish(&told).unwrap();
    w.until("the name of the stick", says("URLAUB › Fotos › a.pdf"));
    let seen = seen.lock().unwrap().join("\n");
    assert!(!seen.contains("usb0"), "{seen}");
    w.end(program);
    let _ = ask.join();
}

/// The bar turns around with the language: its first button moves from the right end of the
/// screen to the left one.
#[test]
fn the_bar_turns_around_with_the_language() {
    let mut w = World::new("lbar", &[]);
    let at: Arc<Mutex<Option<f32>>> = Arc::default();
    let (options, stop, out) = (w.options(), w.stop.clone(), at.clone());
    let program = std::thread::spawn(move || {
        let clock = Arc::new(SystemClock::default());
        let mut app =
            ultar_desktop::app::desktop::DesktopApp::start(&options, "anas", clock).unwrap();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            *out.lock().unwrap() = app.locate(&Target::Clock).map(|(_, r)| r.x + r.w / 2.0);
        }
    });
    let now = at.clone();
    w.until("the clock at the left end (Arabic)", move || {
        now.lock().unwrap().is_some_and(|x| x < 320.0)
    });
    w.change("region.language", "en");
    let now = at.clone();
    w.until("the clock at the right end (English)", move || {
        now.lock().unwrap().is_some_and(|x| x > 960.0)
    });
    w.end(program);
}

/// `appearance.theme_pack`: the lock screen shows the pack's colours at once and the system's own
/// again when the pack is no longer chosen.
#[test]
fn the_lock_screen_shows_the_theme_pack_in_use() {
    let mut w = World::new("lpack", &[]);
    let packs = w.dir.join("themes");
    std::fs::create_dir_all(packs.join("meer")).unwrap();
    let hash = '#';
    let pack = format!(
        "id = \"meer\"\nversion = \"1\"\nname.en = \"Sea\"\n\n[dark]\nground = \"{hash}0A1420\"\n"
    );
    std::fs::write(packs.join("meer/theme.toml"), pack).unwrap();
    let ground = |theme| {
        let env = ultar_ui::paint::PaintEnv::new(Lang::Ar, theme);
        env.color(ultar_ui::tokens::ColorRole::Ground)
    };
    let own = ground(ultar_ui::tokens::ThemeKind::Dark);
    let shown = Arc::new(Mutex::new(None));
    let (options, stop, out) = (w.options(), w.stop.clone(), shown.clone());
    let program = std::thread::spawn(move || {
        let clock = Arc::new(SystemClock::default());
        let mut app = LockApp::start(&options, Some("anas".into()), clock).unwrap();
        app.set_pack_dirs(&[packs.to_str().unwrap()]);
        app.state.locked();
        while !stop.load(Ordering::SeqCst) && app.turn().is_ok() {
            *out.lock().unwrap() = Some(ground(ultar_ui::tokens::ThemeKind::Dark));
        }
    });
    let now = shown.clone();
    w.until("the system's own ground", move || {
        *now.lock().unwrap() == Some(own)
    });
    w.change("appearance.theme_pack", "meer");
    let now = shown.clone();
    w.until("the pack's ground", move || {
        *now.lock().unwrap() != Some(own)
    });
    w.change("appearance.theme_pack", "ultar");
    let now = shown.clone();
    w.until("the system's own again", move || {
        *now.lock().unwrap() == Some(own)
    });
    w.end(program);
}
