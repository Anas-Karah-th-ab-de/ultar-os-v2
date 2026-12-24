//! Regression (G1, 24.12.2026): the clock of the lock screen stood still – the screen was built
//! again only on input, so it showed the minute of the last one. The real compositor (headless
//! output) and the real lock screen on a clock the test moves; nobody touches anything.

use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::{lock::LockApp, Options};
use ultar_surface::proto::Rights;

struct StepClock(AtomicU64);
impl ultar_desktop::model::time::Clock for StepClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

fn until(comp: &mut Compositor, what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "timed out waiting for: {what}"
        );
        comp.dispatch(Some(Duration::from_millis(10))).unwrap();
    }
}

#[test]
fn the_clock_goes_on_without_any_input() {
    let dir = std::env::temp_dir().join(format!("udesk-lc-{}", std::process::id()));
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
    let mut comp = Compositor::new(
        config,
        Box::new(Headless::new(&[(1280, 800)])),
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
    // Minute shown, `u16::MAX` before the first frame.
    let shown = Arc::new(AtomicU16::new(u16::MAX));
    let (stop2, shown2, clock2) = (stop.clone(), shown.clone(), clock.clone());
    let screen = std::thread::spawn(move || {
        let mut app = LockApp::start(&options, Some("anas".into()), clock2).unwrap();
        app.state.locked();
        while !stop2.load(Ordering::SeqCst) && app.turn().is_ok() {
            shown2.store(app.clock_shown, Ordering::SeqCst);
        }
    });
    until(&mut comp, "the first frame", || {
        !matches!(shown.load(Ordering::SeqCst), 0 | u16::MAX)
    });
    // The first configures build the screen again too: only afterwards it is quiet.
    let quiet = Instant::now();
    until(&mut comp, "quiet", || {
        quiet.elapsed() > Duration::from_secs(2)
    });
    let before = shown.load(Ordering::SeqCst);
    clock.0.fetch_add(20_000, Ordering::SeqCst);
    until(&mut comp, "the next minute", || {
        shown.load(Ordering::SeqCst) == (before + 1) % 1440
    });
    stop.store(true, Ordering::SeqCst);
    until(&mut comp, "the end", || screen.is_finished());
}
