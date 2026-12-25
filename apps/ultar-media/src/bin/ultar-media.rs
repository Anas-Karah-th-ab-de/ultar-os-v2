//! `ultar-media [--compositor PATH] [--areas DIR] [--lang ar|en|de] [--light] [URI]`: the media
//! player's window on the compositor. The launcher starts it for a `files://` URI of a sound
//! or video file (`ULTAR_OPEN_URI`, or the argument).

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_media::app::MediaApp;
use ultar_pick::{Continued, Picker};
use ultar_surface::client::{Client, ClientError, WindowConfig};
use ultar_surface::proto::{Request, WindowState};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

const APP_ID: &str = "org.ultar.media";
/// How often the player is asked where it stands.
const POLL: Duration = Duration::from_millis(100);
/// The same while the pictures of a video come.
const POLL_MOVING: Duration = Duration::from_millis(15);

struct Options {
    compositor: Option<PathBuf>,
    areas: PathBuf,
    lang: Lang,
    light: bool,
    uri: Option<String>,
    bus: Option<PathBuf>,
}

fn parse(args: impl Iterator<Item = String>) -> Option<Options> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut o = Options {
        compositor: env("ULTAR_COMPOSITOR"),
        areas: env("ULTAR_AREAS").unwrap_or_else(|| PathBuf::from("/areas")),
        lang: Lang::from_env(),
        light: false,
        uri: std::env::var("ULTAR_OPEN_URI").ok(),
        bus: env("ULTAR_BUS_SOCKET"),
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--areas" => o.areas = args.next()?.into(),
            // the bus: only for the system's picker ("Open…", "Add a subtitle file…")
            "--bus" => o.bus = Some(args.next()?.into()),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            a if !a.starts_with('-') => o.uri = Some(a.to_owned()),
            _ => return None,
        }
    }
    Some(o)
}

/// Asks the compositor for the whole screen, or for the window again.
fn show_full(window: &mut UiWindow, full: bool) -> Result<(), ClientError> {
    let state = if full {
        WindowState::Fullscreen
    } else {
        WindowState::Normal
    };
    let surface = window.window().surface();
    window
        .client_mut()
        .send(&Request::SetState { surface, state })
}

/// The window and the player in it.
fn open(o: Options) -> Result<(UiWindow, MediaApp), String> {
    let socket = o.compositor.ok_or("compositor")?;
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let env = PaintEnv::new(o.lang, theme).with_session(o.light);
    let tr = ultar_media::i18n::translator;
    let ui = || {
        Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr(o.lang)).map_err(|e| e.to_string())
    };
    let title = tr(o.lang).t("app.media.name").into_owned();
    let client = Client::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
    let mut window =
        UiWindow::new(client, &WindowConfig::toplevel(&title), ui()?).map_err(|e| e.to_string())?;
    let tree = std::mem::replace(window.ui_mut(), ui()?);
    let mut app = MediaApp::new(tree, o.areas, o.uri.as_deref()).map_err(|e| format!("{e:?}"))?;
    app.set_picker(Picker::connect(o.bus.as_deref(), APP_ID))
        .map_err(|e| format!("{e:?}"))?;
    if std::env::var("ULTAR_CAPTIONS").is_ok_and(|word| word == "off") {
        app.hide_captions().map_err(|e| format!("{e:?}"))?;
    }
    std::mem::swap(window.ui_mut(), &mut app.ui);
    Ok((window, app))
}

fn run(o: Options) -> Result<(), String> {
    let (mut window, mut app) = open(o)?;
    let mut size = Size::new(0.0, 0.0);
    let mut full = false;
    let (mut shared, started) = (Continued::new(APP_ID), Instant::now());
    loop {
        let wait = if app.moving() { POLL_MOVING } else { POLL };
        let actions = window.dispatch(Some(wait)).map_err(|e| e.to_string())?;
        if window.window().close_requested() {
            return Ok(());
        }
        let keys = window.take_unhandled_keys();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        let result = (|| {
            // what was pressed belongs to the window as it was drawn: before it is built anew
            app.actions(actions)?;
            if app.ui.size() != size {
                size = app.ui.size();
                app.rebuild()?;
            }
            app.poll()?;
            keys.into_iter().try_for_each(|k| app.key(k))
        })();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        result.map_err(|e: ultar_ui::ui::UiError| format!("{e:?}"))?;
        if let Some(played) = app.take_played() {
            eprintln!("ultar-media: {played}");
        }
        // a film is watched without touching anything
        window.keep_awake(app.moving()).map_err(|e| e.to_string())?;
        // "Full screen" (board MediaVideo): the compositor decides
        if app.fullscreen() != full {
            full = app.fullscreen();
            show_full(&mut window, full).map_err(|e| e.to_string())?;
        }
        app.tell(&mut shared, started.elapsed());
        window.draw().map_err(|e| e.to_string())?;
    }
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)) {
        Some(o) => match run(o) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("ultar-media: {e}");
                ExitCode::FAILURE
            }
        },
        None => {
            eprintln!(
                "usage: ultar-media [--compositor PATH] [--areas DIR] [--lang ar|en|de] \
                 [--light] [URI]"
            );
            ExitCode::from(2)
        }
    }
}
