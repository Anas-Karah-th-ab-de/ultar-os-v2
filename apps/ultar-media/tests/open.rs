//! "Open…" in the media player (finding on the device, 24.12.2026: the empty window had no way
//! on): the button of the empty window and Ctrl+O ask the launcher's picker – here a stand-in
//! on a real broker –, the chosen file plays, and when it lies among the app's own places the
//! other files of its folder and the subtitles beside it follow.
#![allow(clippy::unwrap_used)]

use std::fs::File;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Pick, PickReply};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_i18n::Lang;
use ultar_media::app::{Command, MediaApp};
use ultar_pick::{Picker, Purpose};
use ultar_playback::fixtures::{mp4_file, wav};
use ultar_playback::player::Status;
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::Label;
use ultar_ui::{Point, Size};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
pass_fd  = ["launcher.pick"]

[[rule]]
identity = "app.media"
call     = ["launcher.pick"]
"#;

/// The person's files, and a launcher whose picker hands over what the test chose.
struct World {
    dir: PathBuf,
    chosen: Arc<Mutex<Option<PathBuf>>>,
    asked: Arc<Mutex<Vec<(Purpose, String)>>>,
    _launcher: Client,
    broker: Option<Broker>,
}

impl World {
    fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("ultar-media-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let music = dir.join("areas/media-music/Album");
        std::fs::create_dir_all(&music).unwrap();
        std::fs::create_dir_all(dir.join("areas/media-videos")).unwrap();
        std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
        for name in ["a.wav", "b.wav", "c.wav"] {
            std::fs::write(music.join(name), wav(48_000, 30.0)).unwrap();
        }
        std::fs::write(dir.join("areas/media-videos/v.mp4"), mp4_file(50)).unwrap();
        let srt = "1\n00:00:00,000 --> 00:00:50,000\nbeside it\n";
        std::fs::write(dir.join("areas/media-videos/v.srt"), srt).unwrap();
        std::fs::write(dir.join("elsewhere/far.wav"), wav(48_000, 30.0)).unwrap();
        std::fs::write(dir.join("areas/media-music/text.txt"), b"no sound").unwrap();
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
            .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
            .listen(&dir.join("media.sock"), fixed("app.media"))
            .start()
            .unwrap();
        let options = ClientOptions::named("launcher");
        let launcher = Client::connect(&dir.join("launcher.sock"), options).unwrap();
        let endpoint = launcher.register("launcher").unwrap();
        let chosen = Arc::new(Mutex::new(None::<PathBuf>));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (choice, calls) = (chosen.clone(), asked.clone());
        std::thread::spawn(move || {
            endpoint.run(|request| {
                let call = request.decode::<Pick>().unwrap();
                calls.lock().unwrap().push((call.purpose, call.start));
                let path = choice.lock().unwrap().clone();
                let Some(path) = path else {
                    let none = PickReply {
                        name: None,
                        path: None,
                    };
                    let _ = request.reply(&none);
                    return;
                };
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                let file = File::open(&path).unwrap();
                let reply = PickReply {
                    name: Some(name),
                    path: None,
                };
                let _ = request.reply_with_fds(&reply, &[file.as_fd()]);
            })
        });
        World {
            dir,
            chosen,
            asked,
            _launcher: launcher,
            broker: Some(broker),
        }
    }

    fn choose(&self, path: Option<&str>) {
        *self.chosen.lock().unwrap() = path.map(|p| self.dir.join(p));
    }

    fn asked(&self) -> Vec<(Purpose, String)> {
        self.asked.lock().unwrap().clone()
    }

    /// A window on `uri` (or an empty one) with the picker, unless `bus` is `false`.
    fn window(&self, uri: Option<&str>, bus: bool, size: Size, lang: Lang) -> MediaApp {
        let env = PaintEnv::new(lang, ThemeKind::Dark);
        let tr = ultar_media::i18n::translator(lang);
        let ui = Ui::new(env, InputMode::Pointer, size, tr).unwrap();
        let areas = self.dir.join("areas");
        let mut app = MediaApp::with(ui, areas, uri, "/nonexistent").unwrap();
        let socket = self.dir.join("media.sock");
        let socket = bus.then_some(socket.as_path());
        app.set_picker(Picker::connect(socket, "org.ultar.media"))
            .unwrap();
        app
    }

    fn wide(&self, uri: Option<&str>) -> MediaApp {
        self.window(uri, true, Size::new(900.0, 600.0), Lang::En)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        drop(self.broker.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn until(app: &mut MediaApp, what: &str, done: impl Fn(&MediaApp) -> bool) {
    let start = Instant::now();
    loop {
        app.poll().unwrap();
        if done(app) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(3));
    }
}

/// Presses the button of `command` with the pointer, where it is on the screen.
fn click(app: &mut MediaApp, command: Command) {
    let node = app.button(command).unwrap_or_else(|| panic!("{command:?}"));
    app.ui.layout();
    let r = app.ui.rect(node).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = PointerButton::Primary;
    for event in [
        Event::PointerMove { pos },
        Event::PointerDown { pos, button },
        Event::PointerUp { pos, button },
    ] {
        let response = app.ui.handle(event);
        app.actions(response.actions).unwrap();
    }
}

fn ctrl_o(app: &mut MediaApp) {
    let modifiers = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let key = Key::Char('o');
    app.key(Event::Key { key, modifiers }).unwrap();
}

fn says(app: &mut MediaApp, key: &str) -> bool {
    let tr = app.ui.translator();
    let text = Label::key(key).resolve(tr).into_owned();
    let tree = app.ui.a11y_tree();
    tree.iter()
        .any(|n| format!("{n:?}").contains(key) || format!("{n:?}").contains(&text))
}

fn name(app: &MediaApp) -> &str {
    app.position().map_or("", |p| p.0)
}

#[test]
fn the_empty_window_opens_a_file_and_goes_on_with_its_folder() {
    let w = World::new("open");
    let mut app = w.wide(None);
    assert!(says(&mut app, "media.empty.choose"));
    // cancelled: the window stays as it is
    click(&mut app, Command::Open);
    let start = Instant::now();
    while w.asked().is_empty() && start.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(3));
    }
    app.poll().unwrap();
    assert_eq!(w.asked(), [(Purpose::File, String::new())]);
    assert!(app.status().is_none() && app.button(Command::Open).is_some());
    w.choose(Some("areas/media-music/Album/b.wav"));
    click(&mut app, Command::Open);
    until(&mut app, "it plays", |a| {
        a.status() == Some(Status::Playing)
    });
    until(&mut app, "its folder", |a| a.enabled(Command::Next));
    assert_eq!(app.position(), Some(("b.wav", 2, 3)));
    assert!(
        app.button(Command::Open).is_none(),
        "the player has its bar"
    );
    assert!(
        app.enabled(Command::Save),
        "a list can be saved in this folder"
    );
    app.command(Command::Next).unwrap();
    assert_eq!(name(&app), "c.wav");
}

#[test]
fn ctrl_o_opens_another_file_from_where_the_person_is() {
    let w = World::new("key");
    let mut app = w.wide(Some("files://media-music/Album/a.wav"));
    until(&mut app, "it plays", |a| {
        a.status() == Some(Status::Playing)
    });
    app.command(Command::Repeat).unwrap();
    let repeat = app.play_list().repeat;
    w.choose(Some("areas/media-videos/v.mp4"));
    ctrl_o(&mut app);
    until(&mut app, "the video", |a| {
        name(a) == "v.mp4" && a.track() == Some(0)
    });
    assert_eq!(w.asked()[0].1, "files://media-music/Album/");
    // the subtitle file beside it is there as if it had been opened in Files
    assert_eq!(app.tracks(), [(None, Some("v.srt"))]);
    assert_eq!(app.subtitle(), Some("beside it"));
    assert_eq!(app.position(), Some(("v.mp4", 1, 1)));
    assert_ne!(repeat, ultar_media::playlist::Repeat::default());
    assert_eq!(app.play_list().repeat, repeat, "stays as chosen");
}

#[test]
fn a_file_from_elsewhere_plays_alone_and_one_without_sound_says_why() {
    let w = World::new("far");
    let mut app = w.wide(None);
    w.choose(Some("elsewhere/far.wav"));
    click(&mut app, Command::Open);
    until(&mut app, "it plays", |a| {
        a.status() == Some(Status::Playing)
    });
    std::thread::sleep(Duration::from_millis(300));
    app.poll().unwrap();
    assert_eq!(app.position(), Some(("far.wav", 1, 1)));
    for command in [Command::Next, Command::Prev, Command::Save] {
        assert!(!app.enabled(command), "{command:?}");
    }
    w.choose(Some("areas/media-music/text.txt"));
    ctrl_o(&mut app);
    until(&mut app, "the reason", |a| {
        matches!(a.status(), Some(Status::Unsupported(_)))
    });
    app.poll().unwrap();
    assert!(says(&mut app, "media.error.title"));
    // and there is a way on
    w.choose(Some("areas/media-music/Album/a.wav"));
    click(&mut app, Command::Open);
    until(&mut app, "it plays", |a| {
        a.status() == Some(Status::Playing)
    });
}

#[test]
fn without_a_launcher_the_window_says_where_files_come_from() {
    let w = World::new("none");
    let mut app = w.window(None, false, Size::new(900.0, 600.0), Lang::En);
    assert!(app.button(Command::Open).is_none());
    assert!(says(&mut app, "media.empty.message"));
    ctrl_o(&mut app);
    app.poll().unwrap();
    assert!(app.status().is_none() && app.failed().is_none());
}

#[test]
fn the_button_lies_in_the_window_in_every_language() {
    let w = World::new("sizes");
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for size in [Size::new(900.0, 600.0), Size::new(360.0, 640.0)] {
            let mut app = w.window(None, true, size, lang);
            app.ui.layout();
            let r = app.ui.rect(app.button(Command::Open).unwrap()).unwrap();
            let inside = r.x >= 0.0 && r.x + r.w <= size.w && r.y + r.h <= size.h;
            assert!(inside, "{lang:?} {r:?}");
            if let Some(dir) = std::env::var_os("ULTAR_SHOTS") {
                let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
                let png = ultar_ui::snapshot::Image::from_canvas(&canvas);
                let file = format!("medien-leer-{}-{}.png", lang.code(), size.w as u32);
                let path = std::path::Path::new(&dir).join(file);
                std::fs::write(path, png.encode_png().unwrap()).unwrap();
            }
        }
    }
}
