//! `ultar-disks [--compositor PATH] [--bus PATH] [--lang ar|en|de] [--light]`: the drives
//! window on the compositor. Without a bus it says that the drive service is not there.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use ultar_disks::app::DisksApp;
use ultar_disks::port::{BusDrives, Drives, Fake};
use ultar_i18n::Lang;
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

const APP_ID: &str = "org.ultar.disks";
/// How often the drive list is looked at.
const POLL: Duration = Duration::from_millis(400);
/// The same while the service has not answered yet.
const SOON: Duration = Duration::from_millis(50);
/// How long the window waits for the first answer before it says that it is looking.
const FIRST: Duration = Duration::from_millis(700);
/// How often the service is asked how full the drives are.
const REFRESH: Duration = Duration::from_secs(10);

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

fn port(bus: Option<PathBuf>) -> Box<dyn Drives> {
    let options = ultar_bus::ClientOptions::named(APP_ID);
    match bus.and_then(|path| ultar_bus::Client::connect(&path, options).ok()) {
        Some(client) => Box::new(BusDrives::new(client)),
        None => Box::new(Fake::default()),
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
    let tr = ultar_disks::i18n::translator;
    let ui = || {
        Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr(o.lang)).map_err(|e| e.to_string())
    };
    let title = tr(o.lang).t("app.disks.name").into_owned();
    let client = Client::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
    let mut window =
        UiWindow::new(client, &WindowConfig::toplevel(&title), ui()?).map_err(|e| e.to_string())?;
    let tree = std::mem::replace(window.ui_mut(), ui()?);
    let mut app = DisksApp::new(tree, port(o.bus)).map_err(|e| format!("{e:?}"))?;
    app.first_look(FIRST).map_err(|e| format!("{e:?}"))?;
    std::mem::swap(window.ui_mut(), &mut app.ui);
    let (mut size, mut asked) = (Size::new(0.0, 0.0), Instant::now());
    loop {
        let wait = if app.waits() { SOON } else { POLL };
        let actions = window.dispatch(Some(wait)).map_err(|e| e.to_string())?;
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
            if asked.elapsed() >= REFRESH {
                asked = Instant::now();
                app.refresh()?;
            }
            app.poll().map(|_| ())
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
                eprintln!("ultar-disks: {e}");
                ExitCode::FAILURE
            }
        },
        None => {
            eprintln!(
                "usage: ultar-disks [--compositor PATH] [--bus PATH] [--lang ar|en|de] [--light]"
            );
            ExitCode::from(2)
        }
    }
}
