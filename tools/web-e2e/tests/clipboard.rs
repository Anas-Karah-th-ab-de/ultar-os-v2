//! What the browser puts on the system's clipboard (OFFEN-PLAN 2.10b): the real window loop
//! (`ultar_web::window::run`, over the test engine, whose page copies on Ctrl+C as WebKit does)
//! in a real compositor (headless, in a thread). A key press reaches the window through the
//! compositor's input, the window offers the copied text tied to that press, and a second client
//! with the clipboard bridge's right (as the mesh service) is told of the copy and reads the
//! text. Without a press the window offers nothing – the compositor would end it.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState};
use ultar_surface::client::Client;
use ultar_surface::proto::{Event, Request, Rights};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Lang, Size};
use ultar_web::app::{Browser, Handoff, HandoffError};
use ultar_web::engine::test_engine::TestEngine;

const TEXT: &str = "text/plain;charset=utf-8";
/// The page the browser shows; its text field has the keyboard.
const PAGE: &str = "https://a.example/field/0";

struct NoFiles;
impl Handoff for NoFiles {
    fn show_in_folder(&mut self, _file: &Path) -> Result<(), HandoffError> {
        Err(HandoffError::Missing)
    }
}

/// The compositor with both clients until `stop`, fed with the input of `input`.
fn compositor(
    streams: Vec<UnixStream>,
    input: Receiver<Vec<InputEvent>>,
    stop: Arc<AtomicBool>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut rights = RightsTable::default();
        let uid = ultar_compositor::server::peer_of(&streams[0]).uid;
        rights.grant(uid, Rights::CLIPBOARD_BRIDGE);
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
            for events in input.try_iter() {
                comp.inject(&events);
            }
            comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    })
}

/// The browser's own window loop on `PAGE` until the compositor goes.
fn browser(stream: UnixStream) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let tr = ultar_web::catalog::translator(Lang::En).unwrap();
        let env = PaintEnv::new(Lang::En, ThemeKind::Light);
        let ui = Ui::new(env, InputMode::Pointer, Size::new(992.0, 584.0), tr).unwrap();
        let mut b = Browser::new(TestEngine::new(), ui, None, Box::new(NoFiles)).unwrap();
        b.load(PAGE).unwrap();
        let client = Client::with_stream(stream, ultar_web::window::APP_ID).unwrap();
        let _ = ultar_web::window::run(&mut b, client, None);
    })
}

fn key(code: u16, pressed: bool) -> InputEvent {
    let state = match pressed {
        true => KeyState::Pressed,
        false => KeyState::Released,
    };
    InputEvent {
        device: InputDeviceId(0),
        time_us: 0,
        kind: InputEventKind::Key { code, state },
    }
}

/// The clipboard bridge's side: told of each copy, reads the text.
struct Reader(Client);

impl Reader {
    /// Waits for a copy of text, then reads it; `None` when none came in `wait`.
    fn copied(&mut self, wait: Duration) -> Option<String> {
        let start = Instant::now();
        let mut asked = false;
        let mut text = Vec::new();
        while start.elapsed() < wait {
            let Some(event) = self.0.next_event(Some(Duration::from_millis(10))).unwrap() else {
                continue;
            };
            match event {
                Event::SelectionChange { mimes, .. } if mimes.iter().any(|m| m == TEXT) => {
                    let mime = TEXT.to_owned();
                    self.0.send(&Request::BridgeReadSelection { mime }).unwrap();
                    asked = true;
                }
                Event::Data { data, last, .. } if asked => {
                    text.extend(data);
                    if last {
                        return String::from_utf8(text).ok();
                    }
                }
                _ => {}
            }
        }
        None
    }
}

#[test]
fn ctrl_c_on_a_page_puts_the_copied_text_on_the_systems_clipboard() {
    let (app, app_end) = UnixStream::pair().unwrap();
    let (bridge, bridge_end) = UnixStream::pair().unwrap();
    let (input, inputs): (Sender<Vec<InputEvent>>, _) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let comp = compositor(vec![app_end, bridge_end], inputs, stop.clone());
    let window = browser(app);
    let mut reader = Reader(Client::with_stream(bridge, "org.ultar.mesh").unwrap());
    // the window is up and has the keyboard; before any key nothing is on the clipboard
    assert_eq!(reader.copied(Duration::from_secs(2)), None);
    // Ctrl+C
    input
        .send(vec![
            key(29, true),
            key(46, true),
            key(46, false),
            key(29, false),
        ])
        .unwrap();
    let copied = reader.copied(Duration::from_secs(20));
    stop.store(true, Ordering::SeqCst);
    comp.join().unwrap();
    window.join().unwrap();
    assert_eq!(
        copied.as_deref(),
        Some("copied from https://a.example/field/0")
    );
}
