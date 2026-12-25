//! `ultar-backup [--compositor PATH] [--bus PATH] [--areas DIR] [--data DIR] [--lang ar|en|de]
//! [--light]`: the window. `--service`: the background program ([`ultar_backup::service`]).

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use ultar_backup::app::BackupApp;
use ultar_backup::outside::Outside;
use ultar_backup::places::Places;
use ultar_backup::service::{self, APP_ID};
use ultar_backup::store::Store;
use ultar_i18n::Lang;
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{Ui, UiError};
use ultar_ui::Size;

/// Longest wait for the next event: how often a run's progress moves.
const POLL: Duration = Duration::from_millis(250);

struct Options {
    compositor: Option<PathBuf>,
    bus: Option<PathBuf>,
    store: Store,
    places: Places,
    lang: Lang,
    light: bool,
    service: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Option<Options> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (store, places) = service::at_home();
    let mut o = Options {
        compositor: env("ULTAR_COMPOSITOR"),
        bus: env("ULTAR_BUS_SOCKET"),
        store,
        places,
        lang: Lang::from_env(),
        light: false,
        service: false,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--bus" => o.bus = Some(args.next()?.into()),
            "--areas" => o.places = Places::new(args.next()?),
            "--data" => o.store = Store(args.next()?.into()),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            "--service" => o.service = true,
            _ => return None,
        }
    }
    Some(o)
}

type Failed = Box<dyn std::error::Error>;

fn window(o: Options) -> Result<(), Failed> {
    let socket = o.compositor.ok_or("no compositor")?;
    let theme = match o.light {
        true => ThemeKind::Light,
        false => ThemeKind::Dark,
    };
    let env = PaintEnv::new(o.lang, theme).with_session(o.light);
    let tr = || ultar_backup::i18n::translator(o.lang);
    let ui = || Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr());
    let title = tr().t("app.backup.name").into_owned();
    let client = Client::connect(&socket, APP_ID)?;
    let mut window = UiWindow::new(client, &WindowConfig::toplevel(&title), ui()?)?;
    let options = ultar_bus::ClientOptions::named(APP_ID);
    let bus = o
        .bus
        .and_then(|b| ultar_bus::Client::connect(&b, options).ok());
    let outside = bus.map_or_else(Outside::default, |b| Outside::follow(b, None));
    let tree = std::mem::replace(window.ui_mut(), ui()?);
    let mut app = BackupApp::new(tree, o.store, o.places, outside)?;
    std::mem::swap(window.ui_mut(), &mut app.ui);
    let mut size = Size::new(0.0, 0.0);
    loop {
        let actions = window.dispatch(Some(POLL))?;
        let closing = window.window().close_requested();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        let result = (|| {
            // what was pressed belongs to the window as it was drawn: before it is built anew
            app.actions(actions)?;
            if app.ui.size() != size {
                size = app.ui.size();
                app.build()?;
            }
            let stay = app.poll()?;
            Ok::<bool, UiError>(stay && !(closing && app.close()?))
        })();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        if !result? {
            return Ok(());
        }
        if app.wants_settings() {
            app.open_settings(window.activation_token()?);
        }
        if closing {
            window.keep_open();
        }
        window.draw()?;
    }
}

fn run(o: Options) -> Result<(), Failed> {
    match (o.service, &o.bus) {
        (true, Some(bus)) => service::run(bus),
        (true, None) => Err("no bus".into()),
        (false, _) => window(o),
    }
}

fn main() -> ExitCode {
    let Some(o) = parse(std::env::args().skip(1)) else {
        eprintln!(
            "usage: ultar-backup [--compositor PATH] [--bus PATH] [--areas DIR] [--data DIR] \
             [--lang ar|en|de] [--light] | --service"
        );
        return ExitCode::from(2);
    };
    match run(o) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ultar-backup: {e}");
            ExitCode::FAILURE
        }
    }
}
