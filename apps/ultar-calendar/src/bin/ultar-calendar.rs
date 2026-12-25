//! `ultar-calendar` – the calendar as a compositor client.
//!
//! ```text
//! ultar-calendar [--compositor PATH] [--bus PATH] [--areas DIR] [--lang ar|en|de] [--light] [URI]
//! ```
//! `--compositor` defaults to `$ULTAR_COMPOSITOR`, `--bus` to `$ULTAR_BUS_SOCKET` (the calendar
//! service; without it the window says that it is not there), `--areas` to `$ULTAR_AREAS` or
//! `/areas` (where the cell binds the granted places), the URI to `$ULTAR_OPEN_URI`: an event of
//! the shell's sheet (`calendar://event/<id>`) or an invitation from Files.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_calendar::files::Files;
use ultar_calendar::port::BusPort;
use ultar_calendar::{i18n, CalendarApp, Now};
use ultar_i18n::Lang;
use ultar_ical::zone::Zone;
use ultar_pick::{Openings, Picker};
use ultar_surface::client::{Client, ClientError, WindowConfig};
use ultar_surface::proto::Request;
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{Ui, UiError};
use ultar_ui::Size;

/// App id towards compositor and bus.
const APP_ID: &str = "org.ultar.calendar";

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
            "--bus" => o.bus = Some(args.next()?.into()),
            "--areas" => o.areas = args.next()?.into(),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            a if !a.starts_with('-') => o.uri = Some(a.to_owned()),
            _ => return None,
        }
    }
    Some(o)
}

/// Where the person is: the zone of the settings, as the app launcher hands it over.
fn here() -> Zone {
    let named = std::env::var(ultar_i18n::tz::SESSION_ZONE).ok();
    let named = named.and_then(|name| Zone::named(&name));
    let zone = named.or_else(|| Zone::named(ultar_i18n::tz::DEFAULT));
    zone.unwrap_or(Zone::UTC)
}

fn now(here: Zone) -> Now {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    Now::at(since.map_or(0, |d| d.as_secs() as i64), here)
}

/// The address asked for while the window is open; it comes to the front with the token of
/// that action.
fn asked(
    window: &mut UiWindow,
    openings: &mut Option<Openings>,
) -> Result<Option<String>, ClientError> {
    let Some(asked) = openings.as_mut().and_then(Openings::take) else {
        return Ok(None);
    };
    if let Some(token) = asked.activation_token.filter(|token| *token != 0) {
        let surface = window.window().surface();
        let front = Request::Activate { surface, token };
        window.client_mut().send(&front)?;
    }
    Ok(asked.uri)
}

fn run(o: Options) -> Result<(), String> {
    let socket = o.compositor.ok_or("compositor")?;
    let words = |e: UiError| format!("{e:?}");
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let env = PaintEnv::new(o.lang, theme).with_session(o.light);
    let one = Size::new(1.0, 1.0);
    let ui = || Ui::new(env, InputMode::Pointer, one, i18n::translator(o.lang)).map_err(words);
    let title = i18n::translator(o.lang).t("app.calendar.name").into_owned();
    let client = Client::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
    let mut window =
        UiWindow::new(client, &WindowConfig::toplevel(&title), ui()?).map_err(|e| e.to_string())?;
    let tree = std::mem::replace(window.ui_mut(), ui()?);
    let port = BusPort::new(o.bus.clone().unwrap_or_default(), APP_ID);
    let here = here();
    let mut app = CalendarApp::new(tree, Box::new(port), here, now(here)).map_err(words)?;
    let picker = Picker::connect(o.bus.as_deref(), APP_ID);
    let bus = picker.bus().cloned();
    let mut openings = bus.and_then(|bus| Openings::follow(bus, APP_ID));
    let mut files = Files::new(o.areas, picker);
    if let Some(uri) = &o.uri {
        files.open(&mut app, uri).map_err(words)?;
    }
    std::mem::swap(window.ui_mut(), &mut app.ui);
    let mut size = Size::new(0.0, 0.0);
    loop {
        let actions = window
            .dispatch(Some(app.wait()))
            .map_err(|e| e.to_string())?;
        let closing = window.window().close_requested();
        let uri = asked(&mut window, &mut openings).map_err(|e| e.to_string())?;
        std::mem::swap(window.ui_mut(), &mut app.ui);
        let ends = (|| {
            // what was pressed belongs to the window as it was drawn: before it is built anew
            app.actions(actions)?;
            if app.ui.size() != size {
                size = app.ui.size();
                app.rebuild()?;
            }
            app.tick(now(here))?;
            if let Some(uri) = &uri {
                files.open(&mut app, uri)?;
            }
            app.poll()?;
            let ends = files.work(&mut app)?;
            Ok(ends || closing && app.may_close()?)
        })();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        if ends.map_err(words)? {
            return Ok(());
        }
        if closing {
            window.keep_open();
        }
        window.draw().map_err(|e| e.to_string())?;
    }
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)) {
        Some(o) => match run(o) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("ultar-calendar: {e}");
                ExitCode::FAILURE
            }
        },
        None => {
            eprintln!(
                "usage: ultar-calendar [--compositor PATH] [--bus PATH] [--areas DIR] [--lang ar|en|de] [--light] [URI]"
            );
            ExitCode::from(2)
        }
    }
}
