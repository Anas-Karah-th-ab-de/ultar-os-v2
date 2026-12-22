//! Regression (VMware gate, variant ps2, 07.12.): the browser on the bar did not start – the
//! click fell on the turn of the minute, the bar was built again for its clock between the
//! press and the release, and the press lived only in the old tree. REAL-INPUT: the real
//! compositor (headless output), the real shell program on its own thread on a clock the
//! test moves; the press, then a new minute (the bar is built again), then the release – the
//! start button must open the start surface like any other click.

use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::Options;
use ultar_desktop::model::Open;
use ultar_desktop::view::Target;
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, PointerButton};
use ultar_surface::proto::{Rights, Role};
use ultar_ui::geom::Rect;

const W: u32 = 1280;
const H: u32 = 800;

struct StepClock(AtomicU64);
impl ultar_desktop::model::time::Clock for StepClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// What the shell shows after each turn: what is open, which minute its bar shows, where
/// the start button is (on the bar).
#[derive(Default)]
struct Seen {
    open: Open,
    minute: u64,
    start: Option<Rect>,
}

fn my_uid() -> u32 {
    let (a, _b) = UnixStream::pair().unwrap();
    ultar_compositor::server::peer_of(&a).uid
}

struct World {
    comp: Compositor,
    seen: Arc<Mutex<Seen>>,
    stop: Arc<AtomicBool>,
    clock: Arc<StepClock>,
    shell: Option<std::thread::JoinHandle<()>>,
}

impl World {
    fn new() -> World {
        let dir = std::env::temp_dir().join(format!("udesk-rb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut rights = RightsTable::default();
        rights.grant(my_uid(), Rights::ALL);
        let config = Config {
            rights,
            inline_only: true,
            cursor: false,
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
        let options = Options {
            compositor: socket,
            bus: None,
            lang: ultar_i18n::Lang::Ar,
            light: false,
            bar: None,
            state: None,
            desk_folder: None,
            areas: None,
        };
        // 10 s before a full minute
        let clock = Arc::new(StepClock(AtomicU64::new(1_795_366_310_000)));
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (stop2, seen2, clock2) = (stop.clone(), seen.clone(), clock.clone());
        let shell = std::thread::spawn(move || {
            let mut app =
                ultar_desktop::app::desktop::DesktopApp::start(&options, "anas", clock2).unwrap();
            while !stop2.load(Ordering::SeqCst) {
                if app.turn().is_err() {
                    break;
                }
                let mut s = seen2.lock().unwrap();
                s.open = app.shell().d.open;
                s.minute = app.shell().clock_shown;
                s.start = app
                    .locate(&Target::Start)
                    .and_then(|(popup, r)| (!popup).then_some(r));
            }
        });
        World {
            comp,
            seen,
            stop,
            clock,
            shell: Some(shell),
        }
    }

    fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&Seen) -> bool) {
        let start = Instant::now();
        while !done(&self.seen.lock().unwrap()) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "timed out waiting for: {what}"
            );
            self.comp.dispatch(Some(Duration::from_millis(10))).unwrap();
        }
    }

    /// The bar as the compositor has it. The shell knows its button before the compositor
    /// has mapped the bar's surface, so this waits for it (flaky under load otherwise).
    fn mapped_bar(&mut self) -> Rect {
        let start = Instant::now();
        loop {
            if let Some(bar) = self.bar().filter(|b| b.h > 0.0) {
                return bar;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "no bar");
            self.comp.dispatch(Some(Duration::from_millis(10))).unwrap();
        }
    }

    fn bar(&self) -> Option<Rect> {
        let c = &self.comp;
        let key = *c.state.layers.iter().find(|k| {
            let role = c.state.surface(**k).map(|s| s.role);
            matches!(role, Some(Role::Panel { .. }))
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

    fn button(&mut self, pressed: bool) {
        self.input(InputEventKind::PointerButton {
            button: PointerButton::Primary,
            pressed,
        });
        self.pump(150);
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

#[test]
fn a_click_across_the_turn_of_the_minute_opens_the_start_surface() {
    let mut w = World::new();
    w.until("the start button", |s| s.start.is_some());
    w.pump(200);
    let r = w.seen.lock().unwrap().start.unwrap();
    let at = w.mapped_bar();
    let (x, y) = (at.x + r.x + r.w / 2.0, at.y + r.y + r.h / 2.0);
    let abs = |v: f32, size: u32| ((v / size as f32) * 65536.0).clamp(0.0, 65535.0) as u16;
    for _ in 0..2 {
        w.input(InputEventKind::PointerAbsolute {
            x: abs(x, W),
            y: abs(y, H),
        });
        w.pump(100);
    }
    let minute = w.seen.lock().unwrap().minute;
    w.button(true);
    assert_eq!(
        w.seen.lock().unwrap().open,
        Open::None,
        "a press opens nothing"
    );
    // the minute turns while the button is held: the bar is built again
    w.clock.0.fetch_add(10_000, Ordering::SeqCst);
    w.until("the bar of the next minute", |s| s.minute > minute);
    w.button(false);
    w.until("the start surface", |s| matches!(s.open, Open::Start(_)));
}
