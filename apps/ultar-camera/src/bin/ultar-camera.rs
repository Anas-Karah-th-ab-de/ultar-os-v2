//! `ultar-camera` - the camera window as a compositor client.
//!
//! ```text
//! ultar-camera [--compositor PATH] [--bus PATH] [--node PATH] [--lang ar|en|de] [--light]
//! ```
//! `--compositor` defaults to `$ULTAR_COMPOSITOR`, `--node` (the camera service's socket) to
//! `$ULTAR_CAMERA` (the launcher names it there), `--bus` to `$ULTAR_BUS_SOCKET`. With a bus the
//! app asks the camera service to be there (`camera.prepare`) before it connects, the gallery
//! opens a shot in Images or Media (`launcher.start`), and a web address of a code opens in the
//! person's browser (`launcher.resolve`, then `launcher.start`); the text on paper is read by the
//! text recognition service (`ocr.read`).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ultar_camera::app::{CameraApp, Opener, Wish};
use ultar_camera::gallery;
use ultar_camera::source::{ServiceCamera, Source, NODE_ENV};
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_surface::client::{Client, ClientError, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// App id towards the compositor.
const APP_ID: &str = "org.ultar.camera";
/// How often the camera is looked at while no event comes (about 30 pictures a second).
const POLL: Duration = Duration::from_millis(33);

struct Options {
    compositor: Option<PathBuf>,
    bus: Option<PathBuf>,
    node: Option<PathBuf>,
    lang: Lang,
    light: bool,
}

fn parse(args: impl Iterator<Item = String>) -> Option<Options> {
    parse_with(args, |k| std::env::var_os(k))
}

/// [`parse`] with the environment as `env` (tests).
fn parse_with(
    args: impl Iterator<Item = String>,
    env: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<Options> {
    let mut o = Options {
        compositor: env("ULTAR_COMPOSITOR").map(PathBuf::from),
        // the launcher names the bus only here
        bus: env("ULTAR_BUS_SOCKET").map(PathBuf::from),
        node: env(NODE_ENV).map(PathBuf::from),
        lang: Lang::from_env(),
        light: false,
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--node" => o.node = Some(args.next()?.into()),
            "--bus" => o.bus = Some(args.next()?.into()),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            _ => return None,
        }
    }
    Some(o)
}

/// Seconds since 1970.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Asks the camera service to be there (it runs only while it is needed); the first time it
/// asks the person in the system dialog whether this app may use the camera, so the answer
/// may take as long as the dialog waits. Without a bus, or when the call fails, the socket's
/// answer tells what is wrong.
fn prepare(bus: Option<&Path>) {
    use ultar_bus::messages::camera::Prepare;
    use ultar_bus::{Client, ClientOptions};
    let Some(bus) = bus else { return };
    if let Ok(client) = Client::connect(bus, ClientOptions::named(APP_ID)) {
        let wait = ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS + 1_000;
        let _ = client.call(&Prepare {}, Duration::from_millis(wait));
        client.close();
    }
}

/// The camera app's socket at the sound server (`rootfs/etc/ultar/services/audiod.toml`,
/// `app.camera:launcher`).
const SOUND_SOCKET: &str = "/run/ultar/audio/app.camera.sock";

/// How the window asks for the microphone before a recording (OFFEN-PLAN 4.1c): the sound server
/// asks the person in the system dialog the first time (`audio.prepare_mic`, waits as long as
/// the dialog); with the yes the recording stream at the app's socket. Without a bus: no sound.
fn mic_ask(bus: Option<PathBuf>) -> Option<ultar_camera::mic::MicAsk> {
    let bus = bus?;
    Some(std::sync::Arc::new(move || {
        use ultar_bus::messages::audio::PrepareMic;
        use ultar_bus::{Client, ClientOptions};
        let client = Client::connect(&bus, ClientOptions::named(APP_ID)).ok()?;
        let wait = ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS + 1_000;
        let allowed = client
            .call(&PrepareMic {}, Duration::from_millis(wait))
            .is_ok_and(|r| r.allowed);
        client.close();
        if !allowed {
            return None;
        }
        ultar_camera::mic::open_stream(Path::new(SOUND_SOCKET))
    }))
}

/// What the launcher is asked to open: an address, in this app or in the one the person chose for
/// web addresses.
struct Opening {
    app: Option<&'static str>,
    uri: String,
    /// Of the person's click: with it the app comes up with the keyboard; without one Pictures,
    /// the browser and Settings opened inactive, the keys stayed with the camera.
    activation_token: Option<u64>,
}

/// Whether the launcher started an app for `opening`.
fn started(bus: &Path, opening: Opening) -> bool {
    use ultar_bus::messages::launcher::{Resolve, Role, Start};
    use ultar_bus::{Client, ClientOptions};
    let Ok(client) = Client::connect(bus, ClientOptions::named(APP_ID)) else {
        return false;
    };
    let uri = opening.uri;
    let app = opening.app.map(str::to_owned).or_else(|| {
        let ask = Resolve { uri: uri.clone() };
        client.call(&ask, Duration::from_secs(5)).ok()?.app
    });
    let started = app.is_some_and(|app| {
        let start = Start {
            app,
            role: Role::Ui,
            activation_token: opening.activation_token,
            uri: Some(uri),
            new_window: false,
        };
        client.call(&start, Duration::from_secs(20)).is_ok()
    });
    client.close();
    started
}

/// Asks the launcher on a thread of its own: it answers when the app is ready, the camera keeps
/// showing its picture meanwhile. `failed` hears of an address no app opened.
fn open_elsewhere(bus: Option<&Path>, opening: Opening, failed: &mpsc::Sender<()>) {
    let failed = failed.clone();
    let Some(bus) = bus.map(Path::to_path_buf) else {
        let _ = failed.send(());
        return;
    };
    let _ = std::thread::Builder::new()
        .name("camera-open".into())
        .spawn(move || {
            let web = opening.app.is_none();
            if !started(&bus, opening) && web {
                let _ = failed.send(());
            }
        });
}

/// What the app asked for: text for the clipboard, something to be opened elsewhere.
fn carry_out(
    wish: Wish,
    window: &mut UiWindow,
    bus: Option<&Path>,
    failed: &mpsc::Sender<()>,
) -> Result<(), ClientError> {
    let (app, uri) = match wish {
        Wish::Copy(text) => return window.offer_text(text),
        Wish::Web(uri) => (None, uri),
        Wish::Open { app, uri } => (Some(app), uri),
    };
    let opening = Opening {
        app,
        uri,
        activation_token: window.activation_token()?,
    };
    open_elsewhere(bus, opening, failed);
    Ok(())
}

/// The window and the app in it (their trees are swapped in and out around every turn).
fn open(o: &Options) -> Result<(UiWindow, CameraApp), String> {
    let socket = o.compositor.clone().ok_or("compositor")?;
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let env = PaintEnv::new(o.lang, theme);
    let tr = ultar_camera::i18n::translator;
    let ui = || {
        Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr(o.lang)).map_err(|e| e.to_string())
    };
    let title = tr(o.lang).t("app.camera.name").into_owned();
    let client = Client::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
    let mut window =
        UiWindow::new(client, &WindowConfig::toplevel(&title), ui()?).map_err(|e| e.to_string())?;
    let tree = std::mem::replace(window.ui_mut(), ui()?);
    let (node, bus) = (o.node.clone(), o.bus.clone());
    let opener: Opener = Box::new(move |number| {
        prepare(bus.as_deref());
        let opened = ServiceCamera::open_named(node.as_deref(), number);
        if let Err(fault) = &opened {
            // one line for the log (the launcher passes the app's output on): which step
            // failed, so "no camera" on the screen can be told from a missing socket
            let seen = node
                .as_deref()
                .map(|n| (n.display().to_string(), n.exists()));
            eprintln!("camera.open_failed fault={fault:?} camera={number} socket={seen:?}");
        }
        opened.map(|c| Box::new(c) as Box<dyn Source>)
    });
    let mut app = CameraApp::new(tree, opener, Places::from_env()).map_err(|e| format!("{e:?}"))?;
    if let Some(ask) = mic_ask(o.bus.clone()) {
        app = app.with_mic(ask);
    }
    if let Some(bus) = o.bus.clone() {
        app = app.with_text(ultar_textscan::bus_reader(bus, APP_ID));
    }
    std::mem::swap(window.ui_mut(), &mut app.ui);
    Ok((window, app))
}

fn run(o: Options) -> Result<(), String> {
    let (mut window, mut app) = open(&o)?;
    let (failed, failures) = mpsc::channel();
    let mut size = Size::new(0.0, 0.0);
    loop {
        let actions = window.dispatch(Some(POLL)).map_err(|e| e.to_string())?;
        std::mem::swap(window.ui_mut(), &mut app.ui);
        if window.window().close_requested() {
            // a running recording is completed, a document that was to be saved is written;
            // leaving closes the node, the camera is free
            let _ = app.leave(Instant::now());
            return Ok(());
        }
        let keys = window.take_unhandled_keys();
        let pointer = window.take_pointer_events();
        let fingers = window.take_touch_events();
        let result = (|| {
            let at = Instant::now();
            // what was pressed belongs to the window as it was drawn: before it is built anew
            app.actions(actions, now(), at)?;
            if app.ui.size() != size {
                size = app.ui.size();
                app.rebuild()?;
            }
            app.poll(at)?;
            if failures.try_recv().is_ok() {
                app.not_opened()?;
            }
            pointer.into_iter().try_for_each(|e| app.pointer(e))?;
            fingers.into_iter().try_for_each(|e| app.touch(e))?;
            keys.into_iter().try_for_each(|k| app.key(k, now(), at))
        })();
        let wish = app.take_wish();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        result.map_err(|e: ultar_ui::ui::UiError| format!("{e:?}"))?;
        if let Some(wish) = wish {
            carry_out(wish, &mut window, o.bus.as_deref(), &failed).map_err(|e| e.to_string())?;
        }
        // a recording and the self-timer go on without anybody touching anything; a picture
        // alone does not keep a forgotten device open
        window
            .keep_awake(app.recording() || app.counting())
            .map_err(|e| e.to_string())?;
        window.draw().map_err(|e| e.to_string())?;
    }
}

fn main() -> ExitCode {
    // the same program is the helper that reads the gallery's files, without rights
    if gallery::HELPER.is_helper() {
        return gallery::serve();
    }
    gallery::HELPER.here();
    match parse(std::env::args().skip(1)) {
        Some(o) => match run(o) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("ultar-camera: {e}");
                ExitCode::FAILURE
            }
        },
        None => {
            eprintln!(
                "usage: ultar-camera [--compositor PATH] [--bus PATH] [--node PATH] [--lang ar|en|de] [--light]"
            );
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The launcher hands an app its bus only in `ULTAR_BUS_SOCKET` (never as `--bus`): the
    /// camera must take it from there, or it never asks the camera service to start
    /// (`camera.prepare`) and the person is never asked – the window says "no camera".
    #[test]
    fn the_bus_comes_from_the_launchers_environment() {
        let env = |k: &str| match k {
            "ULTAR_BUS_SOCKET" => Some("/run/bus/app.sock".into()),
            "ULTAR_CAMERA" => Some("/.ultar-camera/camera.sock".into()),
            _ => None,
        };
        let o = parse_with(std::iter::empty(), env);
        let o = o.as_ref();
        assert_eq!(
            o.and_then(|o| o.bus.clone()),
            Some(PathBuf::from("/run/bus/app.sock"))
        );
        assert_eq!(
            o.and_then(|o| o.node.clone()),
            Some(PathBuf::from("/.ultar-camera/camera.sock"))
        );
        // the command line still wins
        let args = ["--bus", "/tmp/other.sock"].map(String::from).into_iter();
        let o = parse_with(args, env);
        assert_eq!(
            o.and_then(|o| o.bus),
            Some(PathBuf::from("/tmp/other.sock"))
        );
        assert!(parse_with(std::iter::once("--wrong".to_owned()), env).is_none());
    }
}
