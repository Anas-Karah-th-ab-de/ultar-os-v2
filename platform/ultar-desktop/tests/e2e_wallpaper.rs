//! The person's own background, end to end (OFFEN-PLAN 9.12): what the picture viewer calls
//! with "As background" over a real bus, the desktop shell, and what the real compositor
//! (headless) then shows. It is kept for that person alone and there after the next start; what
//! is no whole picture changes nothing.

use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::settings::{Changed, Get, GetReply, Set, SetReply, SettingValue};
use ultar_bus::messages::shell_wallpaper::{Wallpaper, WallpaperRoom};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_desktop::app::desktop::DesktopApp;
use ultar_desktop::app::Options;
use ultar_desktop::model::time::SystemClock;
use ultar_surface::proto::{OutputId, Rights};

const LIMIT: Duration = Duration::from_secs(30);
const SCREEN: (u32, u32) = (1280, 800);
const MODE: &str = "appearance.wallpaper.mode";
const GREEN: [u8; 3] = [10, 200, 30];

struct World {
    comp: Compositor,
    dir: PathBuf,
    /// The value of [`MODE`] as the settings service has it.
    mode: Arc<Mutex<String>>,
    over: Arc<AtomicBool>,
    _broker: Broker,
}

fn world(tag: &str) -> World {
    let dir = std::env::temp_dir().join(format!("udesk-wall-{tag}-{}", std::process::id()));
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
    let output = Box::new(Headless::new(&[SCREEN]));
    let mut comp = Compositor::new(config, output, Box::new(MonotonicClock::default()));
    comp.set_listener(UnixListener::bind(dir.join("c.sock")).unwrap())
        .unwrap();
    let identity = Arc::new(FixedIdentity::new(Identity::new("ui.test").unwrap()));
    let bus = dir.join("bus.sock");
    let broker = Broker::builder(Policy::allow_all())
        .listen(&bus, identity)
        .start()
        .unwrap();
    let w = World {
        comp,
        dir,
        mode: Arc::new(Mutex::new("picture".into())),
        over: Arc::default(),
        _broker: broker,
    };
    w.settings();
    w
}

impl World {
    /// The settings service: it knows the kind of background and says when it changes.
    fn settings(&self) {
        let client = Client::connect(&self.dir.join("bus.sock"), ClientOptions::named("s"));
        let client = client.unwrap();
        let endpoint = client.register("settings").unwrap();
        let (mode, over) = (self.mode.clone(), self.over.clone());
        std::thread::spawn(move || {
            while !over.load(Ordering::SeqCst) {
                let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                    continue;
                };
                if let Ok(Set { key, value }) = request.decode::<Set>() {
                    if let (MODE, SettingValue::Text(t)) = (key.as_str(), &value) {
                        mode.lock().unwrap().clone_from(t);
                        client.publish(&Changed { key, value }).unwrap();
                    }
                    let _ = request.reply(&SetReply { changed: true });
                } else {
                    let _ = request.respond::<Get>(|get| {
                        let mode = SettingValue::Text(mode.lock().unwrap().clone());
                        let value = (get.key == MODE).then_some(mode);
                        Ok(GetReply { value })
                    });
                }
            }
        });
    }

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

    /// The desktop of `user`, until the flag is set.
    fn desktop(&self, user: &'static str) -> (Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let options = Options {
            compositor: self.dir.join("c.sock"),
            bus: Some(self.dir.join("bus.sock")),
            lang: ultar_i18n::Lang::En,
            light: false,
            bar: None,
            state: Some(self.dir.join("state")),
            desk_folder: None,
            areas: None,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let ends = stop.clone();
        let shell = std::thread::spawn(move || {
            let clock = Arc::new(SystemClock::default());
            let mut app = DesktopApp::start(&options, user, clock).unwrap();
            let _ = app.run(&|| ends.load(Ordering::SeqCst));
        });
        (stop, shell)
    }

    fn end(&mut self, desktop: (Arc<AtomicBool>, std::thread::JoinHandle<()>)) {
        desktop.0.store(true, Ordering::SeqCst);
        self.join(desktop.1);
    }

    /// Asks the shell for the size and hands `picture` over, as the picture viewer does.
    /// Returns the size and whether it was kept.
    fn hand(&mut self, picture: impl FnOnce(u32, u32) -> OwnedFd + Send + 'static) -> bool {
        let bus = self.dir.join("bus.sock");
        let viewer = std::thread::spawn(move || {
            let client = Client::connect(&bus, ClientOptions::named("images")).unwrap();
            let start = Instant::now();
            let room = loop {
                match client.call(&WallpaperRoom {}, Duration::from_secs(5)) {
                    Ok(room) => break room,
                    Err(error) => assert!(start.elapsed() < LIMIT, "{error}"),
                }
                std::thread::sleep(Duration::from_millis(50));
            };
            assert_eq!((room.width, room.height), SCREEN);
            let ask = Wallpaper {
                width: room.width,
                height: room.height,
            };
            let pixels = picture(room.width, room.height);
            let reply = client.call_with_fds(&ask, &[pixels.as_fd()], Duration::from_secs(10));
            reply.unwrap().0.kept
        });
        self.join(viewer)
    }

    /// The colour in the middle of the screen: nothing but the background is there.
    fn middle(comp: &Compositor) -> Option<[u8; 3]> {
        let (x, y) = (SCREEN.0 as i32 / 2, SCREEN.1 as i32 / 2);
        let pixel = comp.frame(OutputId(0))?.pixel(x, y)?;
        Some([(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8])
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A file without a name that holds `bytes`.
fn file(bytes: &[u8]) -> OwnedFd {
    let name = format!(
        "udesk-wall-{:?}-{}",
        std::thread::current().id(),
        bytes.len()
    );
    let path = std::env::temp_dir().join(name);
    let made = std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path);
    let mut made = made.unwrap();
    std::fs::remove_file(&path).unwrap();
    made.write_all(bytes).unwrap();
    made.into()
}

fn green(w: u32, h: u32) -> OwnedFd {
    file(&GREEN.repeat((w * h) as usize))
}

#[test]
fn the_persons_picture_becomes_their_background_and_stays_it() {
    let mut w = world("keep");
    let desktop = w.desktop("anas");
    w.until("the desktop", |c| {
        World::middle(c).is_some_and(|p| p != [0; 3])
    });
    let system = World::middle(&w.comp).unwrap();
    assert_ne!(system, GREEN);
    // what is no whole picture is not taken: too short, and a pipe on which one could wait
    assert!(!w.hand(|_, _| file(b"short")));
    assert!(!w.hand(|_, _| std::io::pipe().unwrap().0.into()));
    assert_eq!(*w.mode.lock().unwrap(), "picture");
    assert!(w.hand(green));
    w.until("it is shown", |c| World::middle(c) == Some(GREEN));
    assert_eq!(*w.mode.lock().unwrap(), "custom", "the settings say so");
    w.end(desktop);
    // there again after the next start, without the viewer
    let desktop = w.desktop("anas");
    w.until("shown again", |c| World::middle(c) == Some(GREEN));
    // back to the system's picture in the settings, and again to the own one
    let settings = Client::connect(&w.dir.join("bus.sock"), ClientOptions::named("app"));
    let settings = settings.unwrap();
    for (value, colour) in [("picture", system), ("custom", GREEN)] {
        let value = SettingValue::Text(value.into());
        let set = Set {
            key: MODE.into(),
            value,
        };
        settings.call(&set, Duration::from_secs(5)).unwrap();
        w.until("the kind of background", |c| {
            World::middle(c) == Some(colour)
        });
    }
    w.end(desktop);
    // somebody else's desktop shows nothing of it, though it has the same setting
    let desktop = w.desktop("sara");
    w.until("their desktop", |c| World::middle(c) == Some(system));
    w.end(desktop);
}
