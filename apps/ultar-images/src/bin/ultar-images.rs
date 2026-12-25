//! `ultar-images` – the picture viewer as a compositor client.
//!
//! ```text
//! ultar-images [--compositor PATH] [--bus PATH] [--areas DIR] [--lang ar|en|de] [--light] [URI]
//! ```
//! `--compositor` defaults to `$ULTAR_COMPOSITOR`, `--areas` to `$ULTAR_AREAS` or `/areas`
//! (where the cell binds the granted places), the URI to `$ULTAR_OPEN_URI` (set by the
//! launcher when Files opens a picture), `--bus` to `$ULTAR_BUS_SOCKET` (the text recognition
//! service; without it the picture's text cannot be read).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use ultar_i18n::Lang;
use ultar_images::app::ImagesApp;
use ultar_printing::{BusPrinter, PrintPort};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// App id towards the compositor.
const APP_ID: &str = "org.ultar.images";
/// How often a picture being read is looked for while no event comes.
const POLL: Duration = Duration::from_millis(50);

struct Options {
    compositor: Option<PathBuf>,
    bus: Option<PathBuf>,
    areas: PathBuf,
    lang: Lang,
    light: bool,
    uri: Option<String>,
}

fn parse(args: impl Iterator<Item = String>) -> Option<Options> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut o = Options {
        compositor: env("ULTAR_COMPOSITOR"),
        bus: env("ULTAR_BUS_SOCKET"),
        areas: env("ULTAR_AREAS").unwrap_or_else(|| PathBuf::from("/areas")),
        lang: Lang::from_env(),
        light: false,
        uri: std::env::var("ULTAR_OPEN_URI").ok(),
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--areas" => o.areas = args.next()?.into(),
            "--bus" => o.bus = Some(args.next()?.into()),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            a if !a.starts_with('-') => o.uri = Some(a.to_owned()),
            _ => return None,
        }
    }
    Some(o)
}

/// How long the text recognition may take (its models are loaded at the first request).
const READ_TIMEOUT: Duration = Duration::from_secs(55);

/// Reads the text of a picture through the text recognition service (`ocr.read`). Each
/// reading opens its own connection: it runs on the reading's thread and is rare.
fn bus_reader(bus: PathBuf) -> std::sync::Arc<ultar_images::text::Reader> {
    use ultar_bus::messages::ocr::{Coding, Read, ReadOutcome};
    use ultar_images::text::TextError;
    std::sync::Arc::new(move |data: Vec<u8>| {
        let options = ultar_bus::ClientOptions::named(APP_ID);
        let client = ultar_bus::Client::connect(&bus, options).map_err(|_| TextError::NoService)?;
        let ask = Read {
            coding: Coding::Jpeg,
            data,
        };
        let reply = client.call(&ask, READ_TIMEOUT).map_err(|e| match e {
            ultar_bus::BusError::Remote(_) => TextError::NoService,
            _ => TextError::Failed,
        })?;
        match reply.outcome {
            ReadOutcome::Lines(lines) => Ok(lines),
            ReadOutcome::NoModels => Err(TextError::NoModels),
            ReadOutcome::Busy => Err(TextError::Busy),
            ReadOutcome::BadPicture | ReadOutcome::TooLarge => Err(TextError::Failed),
        }
    })
}

/// What the window can ask over the bus: the text in the picture, and the printers.
fn services(app: &mut ImagesApp, bus: PathBuf) -> Result<(), ultar_ui::ui::UiError> {
    let options = ultar_bus::ClientOptions::named(APP_ID);
    let printer = ultar_bus::Client::connect(&bus, options).ok();
    app.set_reader(bus_reader(bus))?;
    app.set_printer(printer.map(|b| Arc::new(BusPrinter(b)) as Arc<dyn PrintPort>))
}

fn run(o: Options) -> Result<(), String> {
    let socket = o.compositor.ok_or("compositor")?;
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let env = PaintEnv::new(o.lang, theme).with_session(o.light);
    let tr = ultar_images::i18n::translator;
    let ui = || {
        Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr(o.lang)).map_err(|e| e.to_string())
    };
    let title = tr(o.lang).t("app.images.name").into_owned();
    let client = Client::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
    let mut window =
        UiWindow::new(client, &WindowConfig::toplevel(&title), ui()?).map_err(|e| e.to_string())?;
    let tree = std::mem::replace(window.ui_mut(), ui()?);
    let mut app = ImagesApp::new(tree, o.areas, o.uri.as_deref()).map_err(|e| format!("{e:?}"))?;
    if let Some(bus) = o.bus {
        services(&mut app, bus).map_err(|e| format!("{e:?}"))?;
    }
    std::mem::swap(window.ui_mut(), &mut app.ui);
    let mut size = Size::new(0.0, 0.0);
    loop {
        let actions = window
            .dispatch(Some(app.wait(POLL)))
            .map_err(|e| e.to_string())?;
        let closing = window.window().close_requested();
        let keys = window.take_unhandled_keys();
        let pointer = window.take_pointer_events();
        let touches = window.take_touch_events();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        let result = (|| {
            if app.ui.size() != size {
                size = app.ui.size();
                app.rebuild()?;
            }
            app.poll()?;
            app.actions(actions)?;
            pointer.into_iter().try_for_each(|e| app.pointer(e))?;
            touches.into_iter().try_for_each(|e| app.touch(e))?;
            keys.into_iter().try_for_each(|k| app.key(k))?;
            Ok(closing && app.may_close()?)
        })();
        let copy = app.take_copy();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        if result.map_err(|e: ultar_ui::ui::UiError| format!("{e:?}"))? {
            return Ok(());
        }
        if closing {
            window.keep_open();
        }
        if let Some(text) = copy {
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
                eprintln!("ultar-images: {e}");
                ExitCode::FAILURE
            }
        },
        None => {
            eprintln!(
                "usage: ultar-images [--compositor PATH] [--bus PATH] [--areas DIR] [--lang ar|en|de] [--light] [URI]"
            );
            ExitCode::from(2)
        }
    }
}
