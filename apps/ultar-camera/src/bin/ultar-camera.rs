//! `ultar-camera` - the camera window as a compositor client.
//!
//! ```text
//! ultar-camera [--compositor PATH] [--bus PATH] [--node PATH] [--lang ar|en|de] [--light]
//! ```
//! `--compositor` defaults to `$ULTAR_COMPOSITOR`, `--node` (the camera service's socket) to
//! `$ULTAR_CAMERA` (the launcher names it there). With `--bus` the app asks the camera
//! service to be there (`camera.prepare`) before it connects.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ultar_camera::app::{CameraApp, Opener, Wish};
use ultar_camera::source::{ServiceCamera, Source, NODE_ENV};
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_surface::client::{Client, WindowConfig};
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
    let mut o = Options {
        compositor: std::env::var_os("ULTAR_COMPOSITOR").map(PathBuf::from),
        bus: None,
        node: std::env::var_os(NODE_ENV).map(PathBuf::from),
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
fn prepare(bus: Option<&std::path::Path>) {
    use ultar_bus::messages::camera::Prepare;
    use ultar_bus::{Client, ClientOptions};
    let Some(bus) = bus else { return };
    if let Ok(client) = Client::connect(bus, ClientOptions::named(APP_ID)) {
        let wait = ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS + 1_000;
        let _ = client.call(&Prepare {}, Duration::from_millis(wait));
        client.close();
    }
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
    let opener: Opener = Box::new(move || {
        prepare(bus.as_deref());
        ServiceCamera::open_named(node.as_deref()).map(|c| Box::new(c) as Box<dyn Source>)
    });
    let mut app = CameraApp::new(tree, opener, Places::from_env()).map_err(|e| format!("{e:?}"))?;
    std::mem::swap(window.ui_mut(), &mut app.ui);
    Ok((window, app))
}

fn run(o: Options) -> Result<(), String> {
    let (mut window, mut app) = open(&o)?;
    let mut size = Size::new(0.0, 0.0);
    loop {
        let actions = window.dispatch(Some(POLL)).map_err(|e| e.to_string())?;
        std::mem::swap(window.ui_mut(), &mut app.ui);
        if window.window().close_requested() {
            // a running recording is completed; leaving closes the node, the camera is free
            let _ = app.stop_recording(Instant::now());
            return Ok(());
        }
        let keys = window.take_unhandled_keys();
        let pointer = window.take_pointer_events();
        let result = (|| {
            let at = Instant::now();
            if app.ui.size() != size {
                size = app.ui.size();
                app.rebuild()?;
            }
            app.poll(at)?;
            app.actions(actions, now(), at)?;
            pointer.into_iter().try_for_each(|e| app.pointer(e))?;
            keys.into_iter().try_for_each(|k| app.key(k, now(), at))
        })();
        let wish = app.take_wish();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        result.map_err(|e: ultar_ui::ui::UiError| format!("{e:?}"))?;
        if let Some(Wish::Copy(text)) = wish {
            window.offer_text(text).map_err(|e| e.to_string())?;
        }
        window.draw().map_err(|e| e.to_string())?;
    }
}

fn main() -> ExitCode {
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
                "usage: ultar-camera [--compositor PATH] [--node PATH] [--lang ar|en|de] [--light]"
            );
            ExitCode::from(2)
        }
    }
}
