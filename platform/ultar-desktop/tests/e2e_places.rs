//! End to end: the shell's own service over the bus, the desktop shell, the real compositor
//! (headless) and apps as clients. What the helper calls with "your usual" – `shell.places` and
//! `shell.arrange` (OFFEN-PLAN 5.3b): the place is told by the launcher's id of the app, and the
//! app's next window opens there; a place that is none changes nothing. And `shell.sign`: a
//! window with the sign comes to the front, one without it opens behind the one in use.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::shell_places::{AppPlace, Arrange, Places, Spot, WHOLE};
use ultar_bus::messages::shell_sign::Sign;
use ultar_bus::{Broker, Call, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::Options;
use ultar_surface::client::{Client as Surface, Window, WindowConfig};
use ultar_surface::proto::{Event, Request, Rights};

const LIMIT: Duration = Duration::from_secs(20);

struct World {
    comp: Compositor,
    socket: PathBuf,
    bus: PathBuf,
    /// The bus as the app Store has it.
    store: PathBuf,
    _broker: Broker,
}

fn world(name: &str) -> World {
    let dir = std::env::temp_dir().join(format!("udesk-{name}-{}", std::process::id()));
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
    let (socket, bus, store) = (
        dir.join("c.sock"),
        dir.join("bus.sock"),
        dir.join("store.sock"),
    );
    comp.set_listener(UnixListener::bind(&socket).unwrap())
        .unwrap();
    let identity = |id: &str| Arc::new(FixedIdentity::new(Identity::new(id).unwrap()));
    let broker = Broker::builder(Policy::allow_all())
        .listen(&bus, identity("system.shell"))
        .listen(&store, identity("app.store"))
        .start()
        .unwrap();
    World {
        comp,
        socket,
        bus,
        store,
        _broker: broker,
    }
}

impl World {
    /// Serves the clients until `done`.
    fn until(&mut self, what: &str, mut done: impl FnMut(&Compositor) -> bool) {
        let start = Instant::now();
        while !done(&self.comp) {
            assert!(start.elapsed() < LIMIT, "never: {what}");
            self.comp.dispatch(Some(Duration::from_millis(5))).unwrap();
        }
    }

    fn join<T>(&mut self, thread: std::thread::JoinHandle<T>) -> T {
        self.until("a thread ends", |_| thread.is_finished());
        thread.join().unwrap()
    }

    /// Calls the shell as the helper does, while the compositor serves its clients.
    fn call<C: Call + Clone + Send + 'static>(&mut self, call: C) -> C::Reply
    where
        C::Reply: Send + 'static,
    {
        self.call_from(self.bus.clone(), call)
    }

    fn call_from<C: Call + Clone + Send + 'static>(&mut self, bus: PathBuf, call: C) -> C::Reply
    where
        C::Reply: Send + 'static,
    {
        let helper = std::thread::spawn(move || {
            let client = Client::connect(&bus, ClientOptions::named("helper")).unwrap();
            let start = Instant::now();
            loop {
                match client.call(&call, Duration::from_secs(5)) {
                    Ok(reply) => return reply,
                    Err(error) => assert!(start.elapsed() < LIMIT, "{error}"),
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        self.join(helper)
    }
}

type Running = (Arc<AtomicBool>, std::thread::JoinHandle<()>);

/// An app with one window that draws what it is asked to, until its flag is set.
fn spawn_app(w: &World, app_id: &'static str) -> Running {
    spawn_with(w, app_id, None)
}

/// The same, started with a sign.
fn spawn_with(w: &World, app_id: &'static str, token: Option<u64>) -> Running {
    let (socket, stop) = (w.socket.clone(), Arc::new(AtomicBool::new(false)));
    let ends = stop.clone();
    let app = std::thread::spawn(move || {
        let mut c = Surface::connect(&socket, app_id).unwrap();
        let mut win = Window::create(&mut c, &WindowConfig::toplevel("app")).unwrap();
        if let Some(token) = token {
            let surface = win.surface();
            c.send(&Request::Activate { surface, token }).unwrap();
        }
        while !ends.load(Ordering::SeqCst) {
            let Ok(event) = c.next_event(Some(Duration::from_millis(20))) else {
                break;
            };
            let Some(e) = event else { continue };
            if let (true, Event::Configure(cf), true) = (win.handle(&e), &e, win.can_draw()) {
                let px = vec![0x80u8; (cf.width * cf.height * 4) as usize];
                let _ = win.present(&mut c, &px, (cf.width, cf.height), &[]);
            }
        }
    });
    (stop, app)
}

/// The desktop shell on a thread of its own, until its flag is set.
fn spawn_shell(w: &World) -> Running {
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
    let stop = Arc::new(AtomicBool::new(false));
    let ends = stop.clone();
    let shell = std::thread::spawn(move || {
        let mut app = ultar_desktop::app::desktop::DesktopApp::start(
            &options,
            "anas",
            Arc::new(ultar_desktop::model::time::SystemClock::default()),
        )
        .unwrap();
        let _ = app.run(&|| ends.load(Ordering::SeqCst));
    });
    (stop, shell)
}

fn place(app: &str, spot: Spot) -> AppPlace {
    AppPlace {
        app: app.into(),
        spot,
        display: 0,
        workspace: 0,
    }
}

#[test]
fn the_helper_learns_where_a_window_stands_and_has_it_there_again() {
    let mut w = world("places");
    let shell = spawn_shell(&w);
    let files = spawn_app(&w, "org.ultar.files");
    w.until("the window", |c| !c.state.shell_windows().is_empty());
    let told = w.call(Places {}).windows;
    assert_eq!(told.len(), 1, "the bar and the desktop are no windows");
    assert_eq!((told[0].app.as_str(), told[0].display), ("files", 0));
    assert!(matches!(told[0].spot, Spot::Free { .. }), "{told:?}");
    // the window that is open goes there at once
    let right = place("files", Spot::Right); // physical
    let windows = vec![right.clone()];
    assert!(w.call(Arrange { windows }).ok);
    let half = |c: &Compositor| {
        let frame = c.state.windows.last().map(|w| w.frame);
        frame.is_some_and(|f| (f.x, f.w) == (640, 640))
    };
    w.until("it stands on the right half", half);
    assert_eq!(w.call(Places {}).windows, std::slice::from_ref(&right));
    // closed, and opened again: it opens there
    files.0.store(true, Ordering::SeqCst);
    w.join(files.1);
    w.until("it is closed", |c| c.state.shell_windows().is_empty());
    let mut windows = vec![right];
    assert!(
        w.call(Arrange {
            windows: windows.clone()
        })
        .ok
    );
    let files = spawn_app(&w, "org.ultar.files");
    w.until("the window again", |c| !c.state.shell_windows().is_empty());
    assert!(half(&w.comp), "it opened there");
    // a place that is none: nothing is done, also not with the good one beside it
    windows[0].spot = Spot::Full;
    let broken = Spot::Free {
        x: 0,
        y: 0,
        w: 0,
        h: WHOLE,
    };
    windows.push(place("editor", broken));
    assert!(!w.call(Arrange { windows }).ok);
    let told = w.call(Places {}).windows;
    assert_eq!(told[0].spot, Spot::Right); // physical
    for (stop, thread) in [files, shell] {
        stop.store(true, Ordering::SeqCst);
        w.join(thread);
    }
}

/// The app of the window with the keyboard, and those whose windows wait behind it.
fn in_use(c: &Compositor) -> (Option<String>, Vec<String>) {
    let windows = c.state.shell_windows();
    let used = windows.iter().find(|w| w.focused).map(|w| w.app_id.clone());
    let waiting = windows.into_iter().filter(|w| w.waiting);
    (used, waiting.map(|w| w.app_id).collect())
}

#[test]
fn a_window_opened_for_the_person_comes_to_the_front_and_any_other_waits_behind() {
    const FILES: &str = "org.ultar.files";
    let mut w = world("sign");
    let shell = spawn_shell(&w);
    let files = spawn_app(&w, FILES);
    let shown = |n: usize| move |c: &Compositor| c.state.shell_windows().len() == n;
    w.until("the window", shown(1));
    let chat = spawn_app(&w, "org.example.chat");
    w.until("a window nobody asked for", shown(2));
    let behind = vec!["org.example.chat".to_owned()];
    assert_eq!(in_use(&w.comp), (Some(FILES.to_owned()), behind.clone()));
    // the helper opens what the person asked it for
    let token = w.call(Sign {}).token;
    assert!(token.is_some_and(|token| token != 0), "{token:?}");
    let editor = spawn_with(&w, "org.ultar.editor", token);
    w.until("the editor", shown(3));
    assert_eq!(
        in_use(&w.comp),
        (Some("org.ultar.editor".to_owned()), behind)
    );
    // an app gets no sign for itself: nobody pressed a button of its notification
    let store = w.store.clone();
    assert_eq!(w.call_from(store, Sign {}).token, None);
    for (stop, thread) in [files, chat, editor, shell] {
        stop.store(true, Ordering::SeqCst);
        w.join(thread);
    }
}
