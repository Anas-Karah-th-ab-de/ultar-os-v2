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
use ultar_bus::messages::shell_wallpaper::{Wallpaper, WallpaperRoom};
use ultar_i18n::Lang;
use ultar_images::app::ImagesApp;
use ultar_images::app_text::TextState;
use ultar_images::app_wall::WallPort;
use ultar_images::drawing::{self, Painter};
use ultar_pick::Picker;
use ultar_printing::{BusPrinter, PrintPort};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::proto::{Request, WindowState};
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

/// The desktop shell (`shell.wallpaper`): the pixels go over as a file in memory.
struct BusDesktop(ultar_bus::Client);

/// How long the desktop may take to keep a background (some 25 MB).
const KEEP_TIMEOUT: Duration = Duration::from_secs(20);

impl WallPort for BusDesktop {
    fn room(&self) -> Option<(u32, u32)> {
        let reply = self
            .0
            .call(&WallpaperRoom {}, Duration::from_secs(5))
            .ok()?;
        Some((reply.width, reply.height))
    }

    fn set(&self, (width, height): (u32, u32), rgb: &[u8]) -> bool {
        use std::io::Write;
        use std::os::fd::AsFd;
        let flags = rustix::fs::MemfdFlags::CLOEXEC;
        let Ok(memory) = rustix::fs::memfd_create("ultar-wallpaper", flags) else {
            return false;
        };
        let mut file = std::fs::File::from(memory);
        if file.write_all(rgb).is_err() {
            return false;
        }
        let ask = Wallpaper { width, height };
        let reply = self.0.call_with_fds(&ask, &[file.as_fd()], KEEP_TIMEOUT);
        reply.is_ok_and(|(r, _)| r.kept)
    }
}

/// What the window can ask over the bus: the text in the picture, the picker, the desktop, the
/// printers.
fn services(app: &mut ImagesApp, bus: PathBuf) -> Result<(), ultar_ui::ui::UiError> {
    app.set_picker(Some(Picker::connect(Some(&bus), APP_ID)))?;
    let options = ultar_bus::ClientOptions::named(APP_ID);
    let printer = ultar_bus::Client::connect(&bus, options).ok();
    let desktop = printer.clone();
    app.set_desktop(desktop.map(|b| Arc::new(BusDesktop(b)) as Arc<dyn WallPort>));
    app.set_reader(bus_reader(bus))?;
    app.set_printer(printer.map(|b| Arc::new(BusPrinter(b)) as Arc<dyn PrintPort>))
}

/// The slide show fills the screen; the compositor decides.
fn fill_screen(window: &mut UiWindow, full: bool) -> Result<(), String> {
    let state = if full {
        WindowState::Fullscreen
    } else {
        WindowState::Normal
    };
    let surface = window.window().surface();
    let client = window.client_mut();
    let sent = client.send(&Request::SetState { surface, state });
    sent.map_err(|e| e.to_string())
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
    let painter = std::env::current_exe().map(Painter::apart);
    let painter = painter.unwrap_or_default();
    let mut app =
        ImagesApp::new(tree, o.areas, o.uri.as_deref(), painter).map_err(|e| format!("{e:?}"))?;
    if let Some(bus) = o.bus {
        services(&mut app, bus).map_err(|e| format!("{e:?}"))?;
    }
    std::mem::swap(window.ui_mut(), &mut app.ui);
    let mut seen = Seen {
        size: Size::new(0.0, 0.0),
        full: false,
        reading: false,
    };
    while turn(&mut window, &mut app, &mut seen)? {}
    Ok(())
}

/// The window as the app saw it last.
struct Seen {
    size: Size,
    full: bool,
    reading: bool,
}

/// What the log of the device says of a picture whose text was read: how many lines, or why
/// there are none – never the text or the name.
fn tell_text(app: &ImagesApp, seen: &mut Seen) {
    let reading = *app.text() == TextState::Reading;
    if !std::mem::replace(&mut seen.reading, reading) || reading {
        return;
    }
    match app.text() {
        TextState::Lines(lines) => eprintln!("ultar-images: text read: {} lines", lines.len()),
        TextState::Failed(why) => eprintln!("ultar-images: text not read: {why:?}"),
        _ => {}
    }
}

/// One event and what follows from it; `false` when the window closes.
fn turn(window: &mut UiWindow, app: &mut ImagesApp, seen: &mut Seen) -> Result<bool, String> {
    let wait = Some(app.wait(POLL));
    let actions = window.dispatch(wait).map_err(|e| e.to_string())?;
    let closing = window.window().close_requested();
    let keys = window.take_unhandled_keys();
    let pointer = window.take_pointer_events();
    let touches = window.take_touch_events();
    std::mem::swap(window.ui_mut(), &mut app.ui);
    let result = (|| {
        if app.ui.size() != seen.size {
            seen.size = app.ui.size();
            app.rebuild()?;
        }
        app.poll()?;
        app.actions(actions)?;
        pointer.into_iter().try_for_each(|e| app.pointer(e))?;
        touches.into_iter().try_for_each(|e| app.touch(e))?;
        keys.into_iter().try_for_each(|k| app.key(k))?;
        Ok(closing && app.may_close()? || app.done())
    })();
    let copy = app.take_copy();
    std::mem::swap(window.ui_mut(), &mut app.ui);
    if result.map_err(|e: ultar_ui::ui::UiError| format!("{e:?}"))? {
        return Ok(false);
    }
    if closing {
        window.keep_open();
    }
    tell_text(app, seen);
    window
        .keep_awake(app.keeps_lit())
        .map_err(|e| e.to_string())?;
    if app.showing() != seen.full {
        seen.full = app.showing();
        fill_screen(window, seen.full)?;
    }
    if let Some(text) = copy {
        window.offer_text(text).map_err(|e| e.to_string())?;
    }
    window.draw().map_err(|e| e.to_string())?;
    Ok(true)
}

fn main() -> ExitCode {
    // the same program is the helper that paints drawings, without rights
    if std::env::args().nth(1).as_deref() == Some(drawing::FLAG) {
        return drawing::serve();
    }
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
                "usage: ultar-images [--compositor PATH] [--bus PATH] [--areas DIR] \
                 [--lang ar|en|de] [--light] [URI]"
            );
            ExitCode::from(2)
        }
    }
}
