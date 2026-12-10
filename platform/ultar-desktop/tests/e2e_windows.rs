//! End to end: the shell tells the launcher which apps show a window (`shell.windows`, for
//! the light sleep of apps). The real compositor (headless), the bus broker, the desktop
//! shell and two apps as clients over real sockets: the report follows open, minimise, show
//! again and close, names the launcher's ids, and is not sent again for a change that leaves
//! the set as it is (the focus).

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::shell::ShellWindows;
use ultar_bus::{
    Broker, Client, ClientOptions, FixedIdentity, Identity, Policy, TypedSubscription,
};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::Options;
use ultar_surface::client::{Client as Surface, Window, WindowConfig};
use ultar_surface::proto::{Event, Request, Rights, WindowAction};

const CHAT: &str = "foreign.apk-chat";
const LIMIT: Duration = Duration::from_secs(20);

struct World {
    comp: Compositor,
    socket: PathBuf,
    bus: PathBuf,
    _broker: Broker,
}

fn world(tag: &str) -> World {
    let dir = std::env::temp_dir().join(format!("udesk-win-{tag}-{}", std::process::id()));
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
    let mut comp = Compositor::new(
        config,
        Box::new(Headless::new(&[(1280, 800)])),
        Box::new(MonotonicClock::default()),
    );
    let socket = dir.join("c.sock");
    comp.set_listener(UnixListener::bind(&socket).unwrap())
        .unwrap();
    let bus = dir.join("bus.sock");
    let identity = Arc::new(FixedIdentity::new(Identity::new("system.shell").unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&bus, identity)
        .start()
        .unwrap();
    World {
        comp,
        socket,
        bus,
        _broker: broker,
    }
}

impl World {
    fn pump(&mut self, ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    /// The next report, while the compositor serves its clients.
    fn next(&mut self, reports: &TypedSubscription<ShellWindows>) -> Vec<String> {
        let start = Instant::now();
        loop {
            if let Some(report) = reports.try_recv().unwrap() {
                assert!(report.is_valid());
                return report.apps;
            }
            assert!(start.elapsed() < LIMIT, "no report");
            self.pump(10);
        }
    }

    /// The id of the window of the app `app_id`, once the compositor lists it.
    fn window_of(&mut self, app_id: &str) -> u32 {
        let start = Instant::now();
        loop {
            let list = self.comp.state.shell_windows();
            if let Some(w) = list.iter().find(|w| w.app_id == app_id) {
                return w.id;
            }
            assert!(start.elapsed() < LIMIT, "no window of {app_id}");
            self.pump(10);
        }
    }

    fn join<T>(&mut self, thread: std::thread::JoinHandle<T>) -> T {
        let start = Instant::now();
        while !thread.is_finished() {
            assert!(start.elapsed() < LIMIT, "a client thread does not end");
            self.pump(10);
        }
        thread.join().unwrap()
    }
}

/// An app with one window that draws what it is asked to, until `stop`.
fn spawn_app(
    w: &World,
    app_id: &'static str,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    let socket = w.socket.clone();
    std::thread::spawn(move || {
        let mut c = Surface::connect(&socket, app_id).unwrap();
        let mut win = Window::create(&mut c, &WindowConfig::toplevel("app")).unwrap();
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

/// A client with the shell right that does to windows what it is told (what a click on the
/// bar does), until the sender is dropped.
fn spawn_hand(w: &World) -> (Sender<(u32, WindowAction)>, std::thread::JoinHandle<()>) {
    let socket = w.socket.clone();
    let (tx, rx) = channel::<(u32, WindowAction)>();
    let hand = std::thread::spawn(move || {
        let mut c = Surface::connect(&socket, "org.test.hand").unwrap();
        while let Ok((window, action)) = rx.recv() {
            c.send(&Request::WindowAction { window, action }).unwrap();
        }
    });
    (tx, hand)
}

/// The desktop shell on a thread of its own, until `stop`.
fn spawn_shell(w: &World, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    let options = Options {
        compositor: w.socket.clone(),
        bus: Some(w.bus.clone()),
        lang: ultar_i18n::Lang::En,
        light: false,
        bar: None,
        state: None,
        desk_folder: None,
        areas: None,
    };
    std::thread::spawn(move || {
        let mut app = ultar_desktop::app::desktop::DesktopApp::start(
            &options,
            "anas",
            Arc::new(ultar_desktop::model::time::SystemClock::default()),
        )
        .unwrap();
        let _ = app.run(&|| stop.load(Ordering::SeqCst));
    })
}

#[test]
fn the_shell_reports_the_apps_that_show_a_window_only_when_the_set_changes() {
    let mut w = world("report");
    let watcher = Client::connect(&w.bus, ClientOptions::named("watcher")).unwrap();
    let reports = watcher.subscribe::<ShellWindows>().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let shell = spawn_shell(&w, stop.clone());
    // the first list of the compositor: no window, said once so the launcher knows
    assert!(w.next(&reports).is_empty());
    // opened
    let stop_chat = Arc::new(AtomicBool::new(false));
    let chat = spawn_app(&w, CHAT, stop_chat.clone());
    assert_eq!(w.next(&reports), [CHAT]);
    let files = spawn_app(&w, "org.ultar.files", stop.clone());
    assert_eq!(w.next(&reports), ["files", CHAT]);
    // the focus goes back to the first window: the list changes, the set does not
    let (chat_window, _) = (w.window_of(CHAT), w.window_of("org.ultar.files"));
    let (hand, hand_thread) = spawn_hand(&w);
    hand.send((chat_window, WindowAction::Activate)).unwrap();
    let start = Instant::now();
    let focused = |c: &Compositor| {
        let list = c.state.shell_windows();
        list.iter().any(|w| w.id == chat_window && w.focused)
    };
    while !focused(&w.comp) {
        assert!(start.elapsed() < LIMIT, "the window never got the focus");
        w.pump(10);
    }
    w.pump(600);
    assert!(
        reports.try_recv().unwrap().is_none(),
        "sent without a change"
    );
    // minimised, shown again, closed
    hand.send((chat_window, WindowAction::Minimize)).unwrap();
    assert_eq!(w.next(&reports), ["files"]);
    hand.send((chat_window, WindowAction::Activate)).unwrap();
    assert_eq!(w.next(&reports), ["files", CHAT]);
    stop_chat.store(true, Ordering::SeqCst);
    w.join(chat);
    assert_eq!(w.next(&reports), ["files"]);
    w.pump(600);
    assert!(reports.try_recv().unwrap().is_none(), "sent twice");
    drop(hand);
    stop.store(true, Ordering::SeqCst);
    w.join(hand_thread);
    w.join(files);
    w.join(shell);
}
