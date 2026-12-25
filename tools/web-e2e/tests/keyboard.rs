//! The browser window, a real compositor and an input method together. A device without keys
//! (a TV box with its remote control, a phone) types in the browser only through the
//! compositor's on-screen keyboard, and that shows only for a text field the window names
//! (`Request::TextInput`). Until 11.12.2026 the browser's window named none: no keyboard came
//! for the address field. Here the real window loop (`ultar_web::window::run`, over the test
//! engine) runs in a real compositor (headless, in a thread), and the test is the input method:
//! it is told about the search field of the start page, types an address and Enter into it,
//! is told about the text field the loaded page focuses, and types into the page.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_surface::client::{Client, Window, WindowConfig};
use ultar_surface::proto::{Event, ImeKey, Request, Rights, Role};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Lang, Size};
use ultar_web::app::{Browser, Handoff, HandoffError};
use ultar_web::engine::test_engine::{Recorded, TestEngine};

/// Kind codes of the input method (`ultar-ime`).
const TEXT: u8 = 0;
const SEARCH: u8 = 8;

struct NoFiles;
impl Handoff for NoFiles {
    fn show_in_folder(&mut self, _file: &Path) -> Result<(), HandoffError> {
        Err(HandoffError::Missing)
    }
}

/// The compositor with both clients, until `stop`; then it goes and its clients end.
fn compositor(streams: Vec<UnixStream>, stop: Arc<AtomicBool>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut rights = RightsTable::default();
        let uid = ultar_compositor::server::peer_of(&streams[0]).uid;
        rights.grant(uid, Rights::INPUT_METHOD);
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
        for stream in streams {
            comp.add_stream(stream);
        }
        while !stop.load(Ordering::SeqCst) {
            comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    })
}

/// What the browser was left with: the shown address and the characters its page got.
type Left = (String, Vec<(u32, bool)>);

/// The browser's own window loop until the compositor goes.
fn browser(stream: UnixStream, remote: bool) -> thread::JoinHandle<Left> {
    thread::spawn(move || {
        let tr = ultar_web::catalog::translator(Lang::En).unwrap();
        let env = PaintEnv::new(Lang::En, ThemeKind::Light);
        let ui = Ui::new(env, InputMode::Pointer, Size::new(992.0, 584.0), tr).unwrap();
        let mut b = Browser::new(TestEngine::new(), ui, None, Box::new(NoFiles))
            .unwrap()
            .with_remote(remote);
        let client = Client::with_stream(stream, ultar_web::window::APP_ID).unwrap();
        let _ = ultar_web::window::run(&mut b, client, None);
        let typed = b
            .engine()
            .recorded()
            .iter()
            .filter_map(|r| match r {
                Recorded::Key(_, k) if k.character != 0 => Some((k.character, k.pressed)),
                _ => None,
            })
            .collect();
        (b.state().tabs.active().unwrap().url.clone(), typed)
    })
}

/// The input method: hears which field is typed in and types into it, as `ultar-osk` does.
struct Keyboard {
    client: Client,
    panel: Option<Window>,
    shown: bool,
    heard: Vec<(bool, u8)>,
}

impl Keyboard {
    fn new(stream: UnixStream) -> Keyboard {
        Keyboard {
            client: Client::with_stream(stream, "org.ultar.osk").unwrap(),
            panel: None,
            shown: false,
            heard: Vec::new(),
        }
    }

    /// Reads what the compositor says until the last thing heard is `state`; opens and shows
    /// its panel with the first field.
    fn until(&mut self, what: &str, state: (bool, u8)) {
        let start = Instant::now();
        while self.heard.last() != Some(&state) || (state.0 && !self.shown) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "timed out waiting for: {what} (heard {:?})",
                self.heard
            );
            let wait = Some(Duration::from_millis(10));
            while let Some(event) = self.client.next_event(wait).unwrap() {
                if let Event::ImeState { active, purpose } = event {
                    self.heard.push((active, purpose));
                }
                if let Some(panel) = self.panel.as_mut() {
                    panel.handle(&event);
                }
            }
            self.show();
        }
    }

    fn show(&mut self) {
        if self.panel.is_none() && self.heard.last().is_some_and(|s| s.0) {
            let config = WindowConfig::with_role(Role::InputPanel, "keyboard", false);
            self.panel = Some(Window::create(&mut self.client, &config).unwrap());
        }
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        let Some(c) = panel
            .configure()
            .filter(|_| panel.can_draw() && !self.shown)
        else {
            return;
        };
        let (w, h) = (
            c.width * c.scale_milli / 1000,
            c.height * c.scale_milli / 1000,
        );
        let pixels = vec![0x33u8; w as usize * h as usize * 4];
        panel
            .present(&mut self.client, &pixels, (w, h), &[])
            .unwrap();
        self.shown = true;
    }

    fn types(&mut self, text: &str) {
        let text = text.to_owned();
        self.client.send(&Request::ImeCommit { text }).unwrap();
    }

    fn enter(&mut self) {
        let key = ImeKey::Enter;
        self.client.send(&Request::ImeKey { key }).unwrap();
    }
}

struct World {
    keyboard: Keyboard,
    stop: Arc<AtomicBool>,
    compositor: thread::JoinHandle<()>,
    browser: thread::JoinHandle<Left>,
}

impl World {
    fn new(remote: bool) -> World {
        let (app, app_end) = UnixStream::pair().unwrap();
        let (osk, osk_end) = UnixStream::pair().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let compositor = compositor(vec![app_end, osk_end], stop.clone());
        World {
            keyboard: Keyboard::new(osk),
            stop,
            compositor,
            browser: browser(app, remote),
        }
    }

    /// Ends the compositor, after the time to pass on what was typed last, and with it the
    /// browser's window; what the browser was left with.
    fn end(self) -> Left {
        thread::sleep(Duration::from_millis(300));
        self.stop.store(true, Ordering::SeqCst);
        self.compositor.join().unwrap();
        drop(self.keyboard);
        self.browser.join().unwrap()
    }
}

#[test]
fn the_on_screen_keyboard_types_an_address_and_into_the_page() {
    let mut w = World::new(false);
    // the browser opens on the start page with the focus in its search field
    w.keyboard
        .until("the search field of the start page", (true, TEXT));
    w.keyboard.types("a.example/field/8");
    w.keyboard.enter();
    // the page loaded and has the keyboard; it focused a search field of its own
    w.keyboard.until("the page's search field", (true, SEARCH));
    assert!(
        w.keyboard.heard.contains(&(false, 0)),
        "between the two fields nothing was typed in: {:?}",
        w.keyboard.heard
    );
    w.keyboard.types("q");
    let (url, typed) = w.end();
    assert_eq!(url, "https://a.example/field/8");
    assert_eq!(typed, [('q' as u32, true), ('q' as u32, false)]);
}

#[test]
fn a_remote_control_gets_the_keyboard_for_the_start_page_but_not_for_a_field_the_page_chose() {
    let mut w = World::new(true);
    w.keyboard
        .until("the search field of the start page", (true, TEXT));
    w.keyboard.types("b.example/field/8");
    w.keyboard.enter();
    // the page focused its field itself: a remote control types only after OK
    w.keyboard.until("no field is typed in", (false, 0));
    thread::sleep(Duration::from_millis(300));
    w.keyboard.until("still no field is typed in", (false, 0));
    let heard = w.keyboard.heard.clone();
    let (url, typed) = w.end();
    assert_eq!(url, "https://b.example/field/8");
    assert_eq!(heard.last(), Some(&(false, 0)));
    assert!(!heard.contains(&(true, SEARCH)), "{heard:?}");
    assert!(typed.is_empty());
}
