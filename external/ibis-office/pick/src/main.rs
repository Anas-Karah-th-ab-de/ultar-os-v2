//! `ultar-office-pick open|save …` – the file dialog of Ultar Office (see the library:
//! `args` for the command line, `output` for the answer and the exit codes).
//!
//! Environment: `ULTAR_COMPOSITOR` (or `ULTAR_COMPOSITOR_SOCKET`) – the compositor's
//! socket; `ULTAR_APP_ID` – the app id of the office cell; `ULTAR_AREAS` – where the granted
//! areas are (default `/areas`); `ULTAR_BUS_SOCKET` – the bus with the launcher, for the
//! system's own choice of a file; `HOME` – the app's own data; `ULTAR_LANG`,
//! `ULTAR_THEME`, `ULTAR_ACCENT`, `ULTAR_FONT_SIZE` – language and look of the session.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use ultar_bus::messages::volumes::VolumesState;
use ultar_i18n::Lang;
use ultar_office_pick::args::{self, Request};
use ultar_office_pick::bridge::{self, Launcher};
use ultar_office_pick::output::{Answer, EXIT_CANCELLED, EXIT_ERROR};
use ultar_office_pick::place::{Roots, DEFAULT_AREAS};
use ultar_office_pick::state::DRIVES;
use ultar_office_pick::{shown, App};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// The app id when the launcher did not hand one over.
const APP_ID: &str = "office-suite";

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// The system's own choice of a file; `None`: not for this request or not here.
fn system_choice(request: &Request) -> Option<Result<Answer, String>> {
    let app_id = var("ULTAR_APP_ID").unwrap_or_else(|| APP_ID.to_owned());
    let areas = var("ULTAR_AREAS").unwrap_or_else(|| DEFAULT_AREAS.to_owned());
    let copies = PathBuf::from(var("HOME")?).join("picked");
    let launcher = Launcher::connect(&PathBuf::from(var("ULTAR_BUS_SOCKET")?), &app_id)?;
    let roots = Roots::open(&PathBuf::from(areas));
    let answer = bridge::answer(request, &roots, &copies, &launcher)?;
    Some(answer.map_err(|e| e.key().to_owned()))
}

/// What the drives are called, for the window over `roots`: the drive service told it already, or
/// says it within a second; the window comes without it as well.
fn drives(roots: &Roots, app_id: &str) -> VolumesState {
    let any = roots.all().iter().any(|r| r.name == DRIVES);
    let told = var("ULTAR_BUS_SOCKET").filter(|_| any).and_then(|socket| {
        let options = ultar_bus::ClientOptions {
            reconnect: false,
            connect_retry_for: Duration::from_millis(300),
            ..ultar_bus::ClientOptions::named(app_id)
        };
        let bus = ultar_bus::Client::connect(&PathBuf::from(socket), options).ok()?;
        let states = bus.subscribe::<VolumesState>().ok()?;
        states.recv_timeout(Duration::from_secs(1)).ok()
    });
    told.unwrap_or_default()
}

/// The document that was opened or named to save is what the office shows from now on: said to the
/// device mesh for "continue on another device" (`shown`), best effort and short.
fn say_shown(request: &Request, answer: &Answer) {
    let areas = var("ULTAR_AREAS").unwrap_or_else(|| DEFAULT_AREAS.to_owned());
    let roots = Roots::open(&PathBuf::from(areas));
    let document = shown::document(request, &roots, answer);
    let Some((document, socket)) = document.zip(var("ULTAR_BUS_SOCKET")) else {
        return;
    };
    let app_id = var("ULTAR_APP_ID").unwrap_or_else(|| APP_ID.to_owned());
    let options = ultar_bus::ClientOptions {
        reconnect: false,
        connect_retry_for: Duration::from_millis(300),
        ..ultar_bus::ClientOptions::named(&app_id)
    };
    if let Ok(bus) = ultar_bus::Client::connect(&PathBuf::from(socket), options) {
        shown::tell(&bus, &app_id, &document);
    }
}

/// Shows the dialog until it ends; the answer is not printed here.
fn run(request: Request) -> Result<Answer, String> {
    let socket = var("ULTAR_COMPOSITOR")
        .or_else(|| var("ULTAR_COMPOSITOR_SOCKET"))
        .ok_or("no compositor")?;
    let app_id = var("ULTAR_APP_ID").unwrap_or_else(|| APP_ID.to_owned());
    let areas = var("ULTAR_AREAS").unwrap_or_else(|| DEFAULT_AREAS.to_owned());
    let lang = Lang::from_env();
    // the person's theme, accent and text size, handed over by the app launcher
    let env = PaintEnv::new(lang, ThemeKind::Dark).with_session(false);
    let tr = ultar_office_pick::i18n::translator(lang);
    let mut ui =
        Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr).map_err(|e| e.to_string())?;
    let roots = Roots::open(&PathBuf::from(areas));
    let drives = drives(&roots, &app_id);
    let mut app = App::with_drives(&mut ui, roots, request, drives).map_err(|e| e.to_string())?;
    let title = ui
        .translator()
        .t(ultar_office_pick::update::title_key(&app.state))
        .into_owned();
    let client = Client::connect(&PathBuf::from(socket), &app_id).map_err(|e| e.to_string())?;
    let mut window =
        UiWindow::new(client, &WindowConfig::toplevel(&title), ui).map_err(|e| e.to_string())?;
    window.set_shortcuts(Some(ultar_office_pick::app::is_shortcut));
    loop {
        let actions = window.dispatch(None).map_err(|e| e.to_string())?;
        if window.window().close_requested() {
            app.closed();
        }
        let keys = window.take_unhandled_keys();
        let ui = window.ui_mut();
        let turn = (|| {
            app.resized(ui)?;
            app.actions(ui, actions)?;
            app.keys(ui, keys)
        })();
        turn.map_err(|e| e.to_string())?;
        if let Some(answer) = app.answer() {
            return answer.map_err(|e| e.key().to_owned());
        }
        window.draw().map_err(|e| e.to_string())?;
    }
}

fn main() -> ExitCode {
    let request = match args::parse(std::env::args().skip(1)) {
        Ok(request) => request,
        Err(usage) => {
            eprintln!("ultar-office-pick: {usage}\n{}", args::SYNOPSIS);
            return ExitCode::from(args::EXIT_USAGE);
        }
    };
    match system_choice(&request).unwrap_or_else(|| run(request.clone())) {
        Ok(answer) => {
            let mut out = std::io::stdout().lock();
            let written = out
                .write_all(answer.stdout.as_bytes())
                .and_then(|()| out.flush());
            match written {
                Ok(()) => {
                    say_shown(&request, &answer);
                    ExitCode::from(answer.code)
                }
                // the caller reads nothing: for it the dialog was not answered
                Err(_) if answer.code == EXIT_CANCELLED => ExitCode::from(EXIT_CANCELLED),
                Err(e) => {
                    eprintln!("ultar-office-pick: {e}");
                    ExitCode::from(EXIT_ERROR)
                }
            }
        }
        Err(e) => {
            eprintln!("ultar-office-pick: {e}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}
