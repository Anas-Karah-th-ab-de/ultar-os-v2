//! A finger in the browser's window: the real loop of the window (`ultar_web::window::run`, over
//! the engine of the tests) in a real compositor with a touch screen. The first tap after a pause
//! counts. Before, the pause counted as if the finger had rested: the tap pressed nothing.

use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
use ultar_compositor::backend::Headless;
use ultar_compositor::geom::Rect;
use ultar_compositor::{Compositor, Config, MonotonicClock};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind};
use ultar_surface::client::Client;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Lang, Point, Size};
use ultar_web::app::{Browser, FilesApp};
use ultar_web::engine::test_engine::TestEngine;

const WIDE: (u32, u32) = (1200, 800);

fn browser(size: Size) -> Browser<TestEngine> {
    let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
    let tr = ultar_web::catalog::translator(Lang::En).unwrap();
    let ui = Ui::new(env, InputMode::Pointer, size, tr).unwrap();
    let program = "/bin/true".into();
    let files = Box::new(FilesApp { program });
    Browser::new(TestEngine::new(), ui, None, files).unwrap()
}

fn run(comp: &mut Compositor, time: Duration, mut done: impl FnMut(&Compositor) -> bool) -> bool {
    let end = Instant::now() + time;
    while Instant::now() < end {
        if done(comp) {
            return true;
        }
        comp.dispatch(Some(Duration::from_millis(4))).unwrap();
    }
    false
}

/// A finger taps `at` in the content `c` of the window, after nothing happened for longer than
/// a finger rests.
fn tap_after_a_pause(comp: &mut Compositor, c: Rect, at: Point) {
    run(comp, Duration::from_millis(900), |_| false);
    let raw = |at: f64, of: u32| ((at + 0.5) * 65536.0 / f64::from(of)) as u16;
    let x = raw(f64::from(c.x) + f64::from(at.x), WIDE.0);
    let y = raw(f64::from(c.y) + f64::from(at.y), WIDE.1);
    let slot = 0;
    for kind in [
        InputEventKind::TouchDown { slot, x, y },
        InputEventKind::TouchUp { slot },
    ] {
        let device = InputDeviceId(0);
        comp.inject(&[InputEvent {
            device,
            time_us: 0,
            kind,
        }]);
        run(comp, Duration::from_millis(60), |_| false);
    }
}

#[test]
fn the_first_tap_after_a_pause_counts() {
    let config = Config {
        inline_only: true,
        cursor: false,
        ..Config::default()
    };
    let clock = Box::new(MonotonicClock::default());
    let mut comp = Compositor::new(config, Box::new(Headless::new(&[WIDE])), clock);
    let (ours, theirs) = UnixStream::pair().unwrap();
    comp.add_stream(theirs);
    let window = std::thread::spawn(move || {
        let mut browser = browser(Size::new(1.0, 1.0));
        let client = Client::with_stream(ours, "org.ultar.browser").unwrap();
        ultar_web::window::run(&mut browser, client, None).unwrap();
        browser.state().tabs.len()
    });
    let mapped = |c: &Compositor| c.state.windows.iter().any(|w| w.mapped);
    assert!(run(&mut comp, Duration::from_secs(60), mapped), "a window");
    let c = comp.state.windows[0].content();
    // the same browser of the same size tells where its controls are
    let mut same = browser(Size::new(c.w as f32, c.h as f32));
    same.ui_mut().layout();
    let new_tab = same.ui().rect(same.chrome().new_tab).unwrap().center();
    tap_after_a_pause(&mut comp, c, new_tab);
    tap_after_a_pause(&mut comp, c, new_tab);
    let shown = comp.state.windows[0].key;
    comp.state.request_close(shown);
    let closed = |_: &Compositor| window.is_finished();
    assert!(run(&mut comp, Duration::from_secs(10), closed), "it closes");
    assert_eq!(window.join().unwrap(), 3, "each tap opened a tab");
}
