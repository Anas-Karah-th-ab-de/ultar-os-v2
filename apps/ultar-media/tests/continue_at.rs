//! "Continue on another device" with the media player (OFFEN-PLAN 6.4): an address that names a
//! second starts there, and what plays is told to the device mesh – the file offered, the second
//! it is at, and not a word more often than something changed. Launcher and mesh are stand-ins
//! on a real broker.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{FileOffer, Offer};
use ultar_bus::messages::mesh::{Activity, Done, SetActivity};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_i18n::Lang;
use ultar_media::app::{Command, MediaApp};
use ultar_media::continued::Spot;
use ultar_pick::{Continued, Picker};
use ultar_playback::fixtures::wav;
use ultar_playback::player::Status;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.mesh"
register = ["mesh"]

[[rule]]
identity = "app.media"
call     = ["launcher.file_offer", "mesh.set_activity"]
pass_fd  = ["launcher.file_offer"]
"#;

/// The person's music, a launcher that takes every offer and a mesh that listens.
struct World {
    dir: PathBuf,
    offered: Arc<Mutex<Vec<Option<String>>>>,
    told: Arc<Mutex<Vec<Option<Activity>>>>,
    _services: [Client; 2],
    broker: Option<Broker>,
}

impl World {
    fn new(tag: &str) -> World {
        let name = format!("ultar-media-on-{tag}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let music = dir.join("areas/media-music");
        std::fs::create_dir_all(&music).unwrap();
        for name in ["a b.wav", "c.wav"] {
            std::fs::write(music.join(name), wav(8_000, 120.0)).unwrap();
        }
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
            .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
            .listen(&dir.join("mesh.sock"), fixed("system.mesh"))
            .listen(&dir.join("media.sock"), fixed("app.media"))
            .start()
            .unwrap();
        let service = |name: &str| {
            let socket = dir.join(format!("{name}.sock"));
            Client::connect(&socket, ClientOptions::named(name)).unwrap()
        };
        let (launcher, mesh) = (service("launcher"), service("mesh"));
        let (offers, tells) = (
            launcher.register("launcher").unwrap(),
            mesh.register("mesh").unwrap(),
        );
        let (offered, told) = (Arc::default(), Arc::default());
        let seen: Arc<Mutex<Vec<Option<String>>>> = Arc::clone(&offered);
        std::thread::spawn(move || {
            offers.run(|request| {
                let call = request.decode::<FileOffer>().unwrap();
                let mut seen = seen.lock().unwrap();
                seen.push(call.place);
                let (offer, name) = (format!("offer{}", seen.len()), String::new());
                let _ = request.reply(&Offer { offer, name });
            })
        });
        let heard: Arc<Mutex<Vec<Option<Activity>>>> = Arc::clone(&told);
        std::thread::spawn(move || {
            tells.run(|request| {
                let call = request.decode::<SetActivity>().unwrap();
                heard.lock().unwrap().push(call.activity);
                let _ = request.reply(&Done { ok: true });
            })
        });
        World {
            dir,
            offered,
            told,
            _services: [launcher, mesh],
            broker: Some(broker),
        }
    }

    fn window(&self, uri: &str) -> MediaApp {
        let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
        let tr = ultar_media::i18n::translator(Lang::En);
        let ui = Ui::new(env, InputMode::Pointer, Size::new(900.0, 600.0), tr).unwrap();
        let areas = self.dir.join("areas");
        let mut app = MediaApp::with(ui, areas, Some(uri), "/nonexistent").unwrap();
        let socket = self.dir.join("media.sock");
        let picker = Picker::connect(Some(&socket), "org.ultar.media");
        app.set_picker(picker).unwrap();
        app
    }

    fn told(&self) -> Vec<Option<Activity>> {
        self.told.lock().unwrap().clone()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Lets the window run, as its program does, until `done`.
fn until(
    app: &mut MediaApp,
    (shared, started): (&mut Continued, Instant),
    what: &str,
    done: impl Fn(&MediaApp) -> bool,
) {
    let start = Instant::now();
    loop {
        app.poll().unwrap();
        app.tell(shared, started.elapsed());
        if done(app) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn second(app: &MediaApp) -> u64 {
    app.time().map_or(0, |(at, _)| at.as_secs())
}

#[test]
fn what_plays_goes_on_at_the_same_second_and_is_told_when_it_changed() {
    let w = World::new("told");
    let mut app = w.window("files://media-music/a%20b.wav#t=83");
    let (mut shared, started) = (Continued::new("org.ultar.media"), Instant::now());
    let mut turn = |app: &mut MediaApp, what: &str, done: &dyn Fn(&MediaApp) -> bool| {
        until(app, (&mut shared, started), what, done);
    };
    turn(&mut app, "at its place", &|a| second(a) >= 83);
    assert!((83..90).contains(&second(&app)), "{}", second(&app));
    turn(&mut app, "told", &|_| !w.told().is_empty());
    // it plays on: nothing new to say
    let rest = Instant::now();
    let over = |_: &MediaApp| rest.elapsed() > Duration::from_secs(2);
    turn(&mut app, "plays on", &over);
    let told = w.told();
    let first = told[0].clone().unwrap();
    let address = "files://media-music/a%20b.wav";
    assert_eq!(first.app, "org.ultar.media");
    assert_eq!(first.title, "a b.wav");
    assert_eq!(first.file.as_deref(), Some("offer1"));
    assert!(first
        .uri
        .as_ref()
        .unwrap()
        .starts_with(&format!("{address}#t=")));
    assert!(told.len() <= 2, "{told:?}");
    let last = told.last().unwrap().clone().unwrap();
    let spot = Spot::of(last.uri.as_deref().unwrap()).unwrap();
    let plays = spot.since.is_some() && (83..90).contains(&spot.second);
    assert!(plays, "{spot:?}");
    // paused it stands
    app.command(Command::Toggle).unwrap();
    let stands = |activity: &Option<Activity>| {
        let uri = activity.as_ref().and_then(|a| a.uri.as_deref());
        uri.and_then(Spot::of).is_some_and(|s| s.since.is_none())
    };
    turn(&mut app, "paused", &|_| w.told().last().is_some_and(stands));
    assert_eq!(app.status(), Some(Status::Paused));
    // the next song of the folder: another file, offered by where it lies
    app.command(Command::Next).unwrap();
    let next = |activity: &Option<Activity>| {
        let file = activity.as_ref().and_then(|a| a.file.as_deref());
        file == Some("offer2") && activity.as_ref().is_some_and(|a| a.title == "c.wav")
    };
    let said = |_: &MediaApp| w.told().last().is_some_and(next);
    turn(&mut app, "the next one", &said);
    let offered = w.offered.lock().unwrap().clone();
    let places = [address, "files://media-music/c.wav"].map(|p| Some(p.to_owned()));
    assert_eq!(offered, places);
}
