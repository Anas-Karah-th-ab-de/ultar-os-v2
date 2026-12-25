//! The real `ultar-reader` with the real compositor (headless, in this process) and the real
//! bus: a window of the toolkit is read aloud, the reader's keys walk through it, typing is
//! echoed, a password is not, Super+Alt+S switches it off and on. The speech output is a
//! stand-in that notes voice and text and writes a short WAV; the sound server a stand-in that
//! takes the sound (OFFEN-PLAN 1.5, 1.9).

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_audio_stream::{Class, Hello, Status, HELLO_LEN};
use ultar_bus::messages::reader::ReaderState;
use ultar_bus::messages::settings::{
    Accessibility, AccessibilityReply, Changed, Get, GetReply, SetAccessibility, SetReply,
    SettingValue,
};
use ultar_bus::{Call, Client};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_hal::{InputDeviceId, InputEvent, InputEventKind, KeyState};
use ultar_surface::client::{self, WindowConfig};
use ultar_surface::proto::Rights;
use ultar_surface::ui::UiWindow;
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};
use ultar_ui::widgets::{Button, Label, TextField};

const POLICY: &str = r#"
[[rule]]
identity = "system.reader"
register = ["reader"]
publish = ["reader.state"]
subscribe = ["settings.changed"]
call = ["settings.get", "settings.accessibility", "settings.set_accessibility"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]

[[rule]]
identity = "app.settings"
subscribe = ["reader.state"]
"#;

const CTRL: u16 = 29;
const ALT: u16 = 56;
const SUPER: u16 = 125;
const DOWN: u16 = 108;
const TAB: u16 = 15;

/// The compositor on a thread of its own; keys go in through the channel.
fn compositor(path: PathBuf, stop: Arc<AtomicBool>) -> Sender<(u16, bool)> {
    let (tx, rx) = channel::<(u16, bool)>();
    std::thread::spawn(move || {
        let mut rights = RightsTable::default();
        rights.grant(ultar_service::effective_uid(), Rights::SCREEN_READER);
        let config = Config {
            rights,
            cursor: false,
            ..Config::default()
        };
        let mut comp = Compositor::new(
            config,
            Box::new(Headless::new(&[(800, 600)])),
            Box::new(MonotonicClock::default()),
        );
        comp.set_listener(UnixListener::bind(&path).unwrap())
            .unwrap();
        while !stop.load(Ordering::SeqCst) {
            while let Ok((code, pressed)) = rx.try_recv() {
                let state = match pressed {
                    true => KeyState::Pressed,
                    false => KeyState::Released,
                };
                comp.inject(&[InputEvent {
                    time_us: 0,
                    device: InputDeviceId(1),
                    kind: InputEventKind::Key { code, state },
                }]);
            }
            let _ = comp.dispatch(Some(Duration::from_millis(5)));
        }
    });
    tx
}

/// A window with two fields and a button that counts its presses.
fn form(socket: PathBuf, pressed: Arc<AtomicUsize>) {
    std::thread::spawn(move || {
        let env = ultar_ui::paint::PaintEnv::new(ultar_ui::Lang::En, Default::default());
        let tr = ultar_i18n::Translator::empty(ultar_ui::Lang::En);
        let mode = ultar_ui::tokens::InputMode::Pointer;
        let size = ultar_ui::Size::new(400.0, 300.0);
        let mut ui = ultar_ui::ui::Ui::new(env, mode, size, tr).unwrap();
        let root = ui.root();
        let name = ui.add(root, TextField::new(Label::data("Name"))).unwrap();
        let secret = TextField::password(Label::data("Secret")).text("geheim-4711");
        ui.add(root, secret).unwrap();
        let save = ui.add(root, Button::new(Label::data("Save"))).unwrap();
        ui.focus(name).unwrap();
        let client = client::Client::connect(&socket, "org.ultar.form").unwrap();
        let mut win = UiWindow::new(client, &WindowConfig::toplevel("Form"), ui).unwrap();
        while let Ok(actions) = win.dispatch(Some(Duration::from_millis(20))) {
            let of = |a: &&ultar_ui::event::Action| a.node == save;
            pressed.fetch_add(actions.iter().filter(of).count(), Ordering::SeqCst);
        }
    });
}

/// The speech output: notes `<voice>|<speed>|<text>` and writes 20 ms of sound.
fn voice(dir: &Path) -> (PathBuf, PathBuf) {
    let (program, log) = (dir.join("espeak-ng"), dir.join("said"));
    let script = format!(
        "#!/bin/sh\nv=$2; s=$4; t=$(cat)\n\
         printf 'RIFF\\377\\377\\377\\177WAVEfmt \\020\\0\\0\\0\\001\\0\\001\\0\\042\\126\\0\\0\\104\\254\\0\\0\\002\\0\\020\\0data\\377\\377\\377\\177'\n\
         head -c 882 /dev/zero\n\
         echo \"$v|$s|$t\" >> {}\n",
        log.display()
    );
    std::fs::write(&program, script).unwrap();
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&program, mode).unwrap();
    (program, log)
}

/// The sound server: takes every stream; the bytes it was given, and the classes.
fn sound(path: &Path) -> Arc<Mutex<Vec<(Class, usize)>>> {
    let listener = UnixListener::bind(path).unwrap();
    let heard: Arc<Mutex<Vec<(Class, usize)>>> = Arc::default();
    let all = heard.clone();
    std::thread::spawn(move || {
        for sock in listener.incoming() {
            let Ok(mut sock) = sock else { return };
            let all = all.clone();
            std::thread::spawn(move || {
                let mut raw = [0u8; HELLO_LEN];
                sock.read_exact(&mut raw).unwrap();
                let class = Hello::decode(&raw).unwrap().class;
                sock.write_all(&Status::Ok.encode()).unwrap();
                let mut bytes = Vec::new();
                let _ = sock.read_to_end(&mut bytes);
                all.lock().unwrap().push((class, bytes.len()));
            });
        }
    });
    heard
}

/// The settings service: the reader's settings, changed by its calls and by the test.
struct Settings {
    values: Arc<Mutex<(bool, i64)>>,
    client: Client,
}

impl Settings {
    fn start(world: &World) -> Settings {
        let values = Arc::new(Mutex::new((false, 100)));
        let (own, slot) = (values.clone(), Arc::new(Mutex::new(None::<Client>)));
        let teller = slot.clone();
        world.serve(
            "system.settingsd",
            "settings",
            move |request| match request.method() {
                m if m == Accessibility::METHOD => {
                    let (on, rate) = *own.lock().unwrap();
                    let values = vec![
                        ("accessibility.screen_reader".into(), SettingValue::Flag(on)),
                        (
                            "accessibility.reader_rate".into(),
                            SettingValue::Integer(rate),
                        ),
                    ];
                    let _ = request.reply(&AccessibilityReply { values });
                }
                m if m == Get::METHOD => {
                    let value = Some(SettingValue::Text("en".into()));
                    let _ = request.reply(&GetReply { value });
                }
                _ => {
                    let set = request.decode::<SetAccessibility>().unwrap();
                    match &set.value {
                        SettingValue::Flag(on) => own.lock().unwrap().0 = *on,
                        SettingValue::Integer(rate) => own.lock().unwrap().1 = *rate,
                        other => panic!("{other:?}"),
                    }
                    let _ = request.reply(&SetReply { changed: true });
                    if let Some(c) = teller.lock().unwrap().as_ref() {
                        let _ = c.publish(&Changed {
                            key: set.key,
                            value: set.value,
                        });
                    }
                }
            },
        );
        let client = world.client("system.settingsd");
        *slot.lock().unwrap() = Some(world.client("system.settingsd"));
        Settings { values, client }
    }

    fn switch(&self, on: bool) {
        self.values.lock().unwrap().0 = on;
        let changed = Changed {
            key: "accessibility.screen_reader".into(),
            value: SettingValue::Flag(on),
        };
        self.client.publish(&changed).unwrap();
    }
}

struct Bench {
    keys: Sender<(u16, bool)>,
    log: PathBuf,
    settings: Settings,
    heard: Arc<Mutex<Vec<(Class, usize)>>>,
    pressed: Arc<AtomicUsize>,
    socket: PathBuf,
    states: ultar_bus::TypedSubscription<ReaderState>,
    _app: Client,
    stop: Arc<AtomicBool>,
    _daemon: Daemon,
    _world: World,
}

impl Bench {
    fn start(tag: &str) -> Bench {
        let who = ["system.reader", "system.settingsd", "app.settings"];
        let world = World::new(tag, POLICY, &who);
        let dir = world.subdir("run");
        let (socket, speaker) = (dir.join("compositor.sock"), dir.join("sound.sock"));
        let stop = Arc::new(AtomicBool::new(false));
        let keys = compositor(socket.clone(), stop.clone());
        assert!(wait_until(WAIT, || socket.exists()));
        let (program, log) = voice(&dir);
        let heard = sound(&speaker);
        let settings = Settings::start(&world);
        let app = world.client("app.settings");
        let states = app.subscribe().unwrap();
        let args = [
            ("--compositor", &socket),
            ("--sound", &speaker),
            ("--voice", &program),
        ];
        let mut argv = Vec::new();
        for (key, path) in &args {
            argv.extend([*key, path.to_str().unwrap()]);
        }
        let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-reader"), "system.reader", &argv);
        Bench {
            keys,
            log,
            settings,
            heard,
            pressed: Arc::default(),
            socket,
            states,
            _app: app,
            stop,
            _daemon: daemon,
            _world: world,
        }
    }

    fn said(&self) -> Vec<String> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// Waits until `line` was said after the first `from` lines.
    fn hears(&self, from: usize, line: &str) -> usize {
        let there = || self.said().iter().skip(from).any(|l| l.contains(line));
        assert!(wait_until(WAIT, there), "{line:?} not in {:?}", self.said());
        self.said().len()
    }

    /// Super+Alt+S until the reader is there and takes it. (The compositor gives the key to the
    /// first client with the right; here every client has it, so the reader connects first.)
    fn switch_on_by_key(&self) {
        let on = || {
            self.chord(&[SUPER, ALT, 31]);
            wait_until(Duration::from_secs(1), || !self.said().is_empty())
        };
        assert!(wait_until(WAIT, on), "the key switches it on");
    }

    /// Presses `keys` together, the last one last.
    fn chord(&self, keys: &[u16]) {
        for k in keys {
            self.keys.send((*k, true)).unwrap();
        }
        for k in keys.iter().rev() {
            self.keys.send((*k, false)).unwrap();
        }
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

#[test]
fn a_window_is_read_its_keys_walk_and_the_switch_always_works() {
    let b = Bench::start("reader");
    let first = b.states.recv_timeout(WAIT).unwrap();
    assert_eq!((first.on, first.voice), (false, true));
    std::thread::sleep(Duration::from_millis(300));
    assert!(b.said().is_empty(), "switched off it says nothing");

    b.switch_on_by_key();
    b.hears(0, "Screen reader on");
    let on = || b.settings.values.lock().unwrap().0;
    assert!(wait_until(WAIT, on), "the setting follows the key");
    form(b.socket.clone(), b.pressed.clone());
    let n = b.hears(0, "Name, text field, empty");
    let said = b.said();
    assert!(
        said.iter().any(|l| l == "en-us|175|Form, window"),
        "{said:?}"
    );
    assert!(b.states.recv_timeout(WAIT).unwrap().on);

    // typing (the compositor starts with the Arabic layout): the letter, in its own voice; the
    // password: that it is one, and no letter of it
    b.chord(&[35]);
    let n = b.hears(n - 1, "ar|175|ا");
    b.chord(&[TAB]);
    let n = b.hears(n - 1, "Secret, password field");
    b.chord(&[35]);
    // the reader's own key goes on: the eye of the password field, then the button, the focus
    // with it
    b.chord(&[CTRL, ALT, DOWN]);
    let n = b.hears(n - 1, "show password, button");
    b.chord(&[CTRL, ALT, DOWN]);
    let n = b.hears(n - 1, "Save, button");
    b.chord(&[CTRL, ALT, 28]);
    let pressed = || b.pressed.load(Ordering::SeqCst) == 1;
    assert!(wait_until(WAIT, pressed), "the button was operated");
    // faster: said, stored and used
    b.chord(&[CTRL, ALT, 104]);
    let n = b.hears(n - 1, "Speed 110 percent");
    let stored = || b.settings.values.lock().unwrap().1 == 110;
    assert!(wait_until(WAIT, stored));

    // off by the setting, and nothing is said of what happens then
    b.settings.switch(false);
    let n = b.hears(n - 1, "Screen reader off");
    b.chord(&[TAB]);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(b.said().len(), n, "{:?}", b.said());
    b.chord(&[SUPER, ALT, 31]);
    b.hears(n, "Screen reader on");

    assert!(!b.said().join("\n").contains("geheim"));
    let heard = b.heard.lock().unwrap().clone();
    assert!(!heard.is_empty() && heard.iter().all(|h| h.0 == Class::Prompt));
    assert!(
        heard.iter().any(|h| h.1 == 882),
        "the whole sound: {heard:?}"
    );
}
