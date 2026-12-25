//! The desktop over two displays, through the real compositor and a bus (OFFEN-PLAN 11.12): the
//! second one shows the desktop's picture; `bar.displays` gives it a bar of its own, whose sheets
//! open beside it, and takes it away again.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::settings::{Changed, Get, GetReply, SettingValue};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::geom::Rect as Place;
use ultar_compositor::state::SurfaceKey;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::{desktop::DesktopApp, Options};
use ultar_desktop::model::time::SystemClock;
use ultar_desktop::model::Open;
use ultar_desktop::view::Target;
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, PointerButton};
use ultar_surface::proto::{OutputId, Rights, Role};
use ultar_ui::geom::Rect;
use ultar_ui::tokens::size;

const LIMIT: Duration = Duration::from_secs(20);
const MAIN: (u32, u32) = (1280, 800);
const SECOND: (u32, u32) = (1000, 700);
const BAR: i32 = size::BAR_HEIGHT as i32;

/// What the shell has: whether it runs, where the clock of the second display's bar is, and what
/// is open.
#[derive(Debug, Default)]
struct Seen {
    runs: bool,
    clock: Option<Rect>,
    open: Open,
}

struct World {
    comp: Compositor,
    dir: PathBuf,
    client: Client,
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
    second: OutputId,
    _broker: Broker,
}

fn world() -> World {
    let dir = std::env::temp_dir().join(format!("udesk-displays-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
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
    let screens = Box::new(Headless::new(&[MAIN, SECOND]));
    let mut comp = Compositor::new(config, screens, Box::new(MonotonicClock::default()));
    let socket = UnixListener::bind(dir.join("c.sock")).unwrap();
    comp.set_listener(socket).unwrap();
    let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
    let bus = Broker::builder(Policy::allow_all()).listen(&dir.join("bus.sock"), identity);
    let broker = bus.start().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    settings(&dir.join("bus.sock"), &stop);
    let client = Client::connect(&dir.join("bus.sock"), ClientOptions::named("test")).unwrap();
    let second = comp.state.layout.outputs()[1].id;
    World {
        comp,
        dir,
        client,
        stop,
        seen: Arc::default(),
        second,
        _broker: broker,
    }
}

/// A settings service that knows no value of its own.
fn settings(bus: &Path, stop: &Arc<AtomicBool>) {
    let client = Client::connect(bus, ClientOptions::named("settings")).unwrap();
    let endpoint = client.register("settings").unwrap();
    let stop = stop.clone();
    std::thread::spawn(move || {
        let _keep = client;
        while !stop.load(Ordering::SeqCst) {
            if let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) {
                let _ = request.respond::<Get>(|_| Ok(GetReply { value: None }));
            }
        }
    });
}

impl World {
    fn shell(&self) -> std::thread::JoinHandle<()> {
        let options = Options {
            compositor: self.dir.join("c.sock"),
            bus: Some(self.dir.join("bus.sock")),
            lang: ultar_i18n::Lang::En,
            light: false,
            bar: None,
            state: None,
            desk_folder: None,
            areas: None,
        };
        let (stop, seen, second) = (self.stop.clone(), self.seen.clone(), self.second);
        std::thread::spawn(move || {
            let clock = Arc::new(SystemClock::default());
            let mut app = DesktopApp::start(&options, "anas", clock).unwrap();
            while !stop.load(Ordering::SeqCst) {
                app.turn().unwrap();
                let mut now = seen.lock().unwrap();
                now.runs = true;
                now.clock = app.locate_on(second, &Target::Clock);
                now.open = app.shell().d.open;
            }
        })
    }

    fn until(&mut self, what: &str, done: impl Fn(&World) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < LIMIT, "never: {what}: {:?}", self.seen);
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn change(&self, value: &str) {
        let (key, value) = ("bar.displays".into(), SettingValue::Text(value.into()));
        self.client.publish(&Changed { key, value }).unwrap();
    }

    fn screen(&self) -> Place {
        self.comp
            .state
            .layout
            .get(self.second)
            .unwrap()
            .logical_rect()
    }

    /// The part of the second display that is left for windows.
    fn room(&self) -> Place {
        self.comp.state.work_area(self.second)
    }

    /// Where the open sheet is.
    fn sheet(&self) -> Option<Place> {
        let state = &self.comp.state;
        let popup = state.layers.iter().find(|k| {
            let role = state.surface(**k).map(|s| s.role);
            matches!(role, Some(Role::Popup { .. }))
        });
        state.layer_rect(*popup?)
    }

    /// Where the desktop's picture is shown.
    fn pictures(&self) -> Vec<Place> {
        let state = &self.comp.state;
        let of = |k: SurfaceKey| state.surface(k).map(|s| s.role) == Some(Role::Background);
        let shown = state.scene().into_iter().filter(|p| of(p.key));
        shown.map(|p| p.content).collect()
    }

    fn click(&mut self, x: f32, y: f32) {
        let from = &self.comp.state.pointer;
        let (dx, dy) = (x - from.x as f32, y - from.y as f32);
        let at = InputEventKind::PointerMotion { dx, dy };
        let button = |pressed| InputEventKind::PointerButton {
            button: PointerButton::Primary,
            pressed,
        };
        for kind in [at, button(true), button(false)] {
            let device = InputDeviceId(0);
            let time_us = 0;
            self.comp.inject(&[InputEvent {
                device,
                time_us,
                kind,
            }]);
        }
    }
}

#[test]
fn the_second_display_has_the_picture_and_the_bar_the_person_wants() {
    let mut w = world();
    let main = w.comp.state.layout.primary().unwrap().logical_rect();
    let shell = w.shell();
    let both = [main, w.screen()];
    w.until("the picture on both", |w| w.pictures() == both);
    w.until("the shell runs", |w| w.seen.lock().unwrap().runs);
    assert_eq!(w.room(), w.screen(), "one bar, on the main display");

    w.change("all");
    w.until("a bar on the second display", |w| {
        w.room().h == w.screen().h - BAR
    });
    w.until("its clock", |w| w.seen.lock().unwrap().clock.is_some());
    let clock = w.seen.lock().unwrap().clock.unwrap();
    let (x, y) = (clock.x + clock.w / 2.0, clock.y + clock.h / 2.0);
    let screen = w.screen();
    w.click(screen.x as f32 + x, (screen.max_y() - BAR) as f32 + y);
    w.until("the calendar", |w| {
        w.seen.lock().unwrap().open == Open::Calendar
    });
    w.until("its sheet", |w| w.sheet().is_some());
    let sheet = w.sheet().unwrap();
    assert!(
        sheet.x >= screen.x && sheet.max_x() <= screen.max_x(),
        "{sheet:?}"
    );
    assert!(sheet.max_y() <= screen.max_y(), "{sheet:?}");
    w.click(screen.x as f32 + x, (screen.max_y() - BAR) as f32 + y);
    w.until("closed", |w| w.sheet().is_none());

    w.change("primary");
    w.until("the room is free again", |w| w.room() == w.screen());
    assert_eq!(w.pictures(), both, "the picture stays");
    w.stop.store(true, Ordering::SeqCst);
    w.until("the shell ends", |_| shell.is_finished());
    shell.join().unwrap();
    let _ = std::fs::remove_dir_all(&w.dir);
}
