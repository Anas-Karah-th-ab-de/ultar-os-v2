//! `ultar-manual [--compositor PATH] [--bus PATH] [--lang ar|en|de] [--light]`: the handbook
//! window on the compositor, in the handbook of the session's language. Without a bus "Ask the
//! helper about this" says that the helper cannot be reached.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use ultar_i18n::Lang;
use ultar_manual::app::ManualApp;
use ultar_manual::port::{Ask, BusAsk, Fake};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

const APP_ID: &str = "org.ultar.manual";
/// How long the window waits for input before it looks again.
const POLL: Duration = Duration::from_millis(400);

struct Options {
    compositor: Option<PathBuf>,
    bus: Option<PathBuf>,
    lang: Lang,
    light: bool,
}

fn parse(args: impl Iterator<Item = String>) -> Option<Options> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut o = Options {
        compositor: env("ULTAR_COMPOSITOR"),
        bus: env("ULTAR_BUS_SOCKET"),
        lang: Lang::from_env(),
        light: false,
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--bus" => o.bus = Some(args.next()?.into()),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            _ => return None,
        }
    }
    Some(o)
}

fn port(bus: Option<PathBuf>) -> Box<dyn Ask> {
    let options = ultar_bus::ClientOptions::named(APP_ID);
    match bus.and_then(|path| ultar_bus::Client::connect(&path, options).ok()) {
        Some(client) => Box::new(BusAsk(client)),
        None => Box::new(Fake {
            without_shell: true,
            ..Fake::default()
        }),
    }
}

fn run(o: Options) -> Result<(), String> {
    let socket = o.compositor.ok_or("compositor")?;
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let env = PaintEnv::new(o.lang, theme).with_session(o.light);
    let tr = ultar_manual::i18n::translator;
    let ui = || {
        Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr(o.lang)).map_err(|e| e.to_string())
    };
    let title = tr(o.lang).t("app.manual.name").into_owned();
    let client = Client::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
    let mut window =
        UiWindow::new(client, &WindowConfig::toplevel(&title), ui()?).map_err(|e| e.to_string())?;
    let tree = std::mem::replace(window.ui_mut(), ui()?);
    let code = o.lang.code();
    let mut app = ManualApp::new(tree, port(o.bus), code).map_err(|e| format!("{e:?}"))?;
    std::mem::swap(window.ui_mut(), &mut app.ui);
    let mut size = Size::new(0.0, 0.0);
    loop {
        let actions = window.dispatch(Some(POLL)).map_err(|e| e.to_string())?;
        if window.window().close_requested() {
            return Ok(());
        }
        std::mem::swap(window.ui_mut(), &mut app.ui);
        let result = (|| {
            // what was pressed belongs to the window as it was drawn: before it is built anew
            app.actions(actions)?;
            if app.ui.size() != size {
                size = app.ui.size();
                app.rebuild()?;
            }
            Ok(())
        })();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        result.map_err(|e: ultar_ui::ui::UiError| format!("{e:?}"))?;
        window.draw().map_err(|e| e.to_string())?;
    }
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)) {
        Some(o) => match run(o) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("ultar-manual: {e}");
                ExitCode::FAILURE
            }
        },
        None => {
            eprintln!(
                "usage: ultar-manual [--compositor PATH] [--bus PATH] [--lang ar|en|de] [--light]"
            );
            ExitCode::from(2)
        }
    }
}
