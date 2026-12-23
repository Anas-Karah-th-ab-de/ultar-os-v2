//! `ultar-web [ADDRESS] [--socket PATH] [--engine PROGRAM] [--profile DIR] [--downloads DIR]
//! [--filter FILE] [--lang ar|en|de] [--light] [--private] [--dpad] [--direct]`
//!
//! The Ultar Browser: connects to the compositor, starts the engine host (WPE WebKit, the only
//! full engine since 21.12.2026) and shows a window. The host confines itself (no new
//! privileges, system call filter) and reaches the internet only through the browser's gate
//! (through Tor when the browser's setting says so). `--dpad` (the TV image):
//! a remote control operates the window (a text field is typed in after OK), and Up and Down
//! go from link to link of a page in the reader engine. `--direct`
//! (the TV box, the owner's choice there): pages go straight to the internet, without Tor. Where
//! the bundle of the box's full engine (WPE WebKit) is installed, that engine shows them; its
//! host confines itself, because the kernel of the box gives no cell, and reaches the internet
//! only through the browser's gate (docs/integration/wpe-engine.md). Either engine reaches only
//! public addresses, never this device or the local network.
//! Exit codes: 0 closed normally, 1 failed, 2 usage.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use ultar_i18n::Lang;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_web::app::{Browser, FilesApp, Paths};
use ultar_web::engine::offline::{Offline, OfflineEngine};
use ultar_web::engine::reader::fetch::Route;
use ultar_web::engine::reader::ReaderEngine;
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::engine::WebEngine;

/// Where the engine bundle is installed.
const BUNDLE: &str = "/usr/lib/ultar/web";

#[derive(Debug, Default)]
struct Args {
    url: Option<String>,
    socket: Option<PathBuf>,
    engine: Option<PathBuf>,
    profile: Option<PathBuf>,
    downloads: Option<PathBuf>,
    filter: Option<PathBuf>,
    lang: Option<Lang>,
    light: bool,
    private: bool,
    dpad: bool,
    direct: bool,
}

fn parse() -> Option<Args> {
    let mut a = Args {
        // a link another app opened (the launcher hands it over); an argument wins
        url: std::env::var("ULTAR_OPEN_URI")
            .ok()
            .filter(|u| !u.is_empty()),
        ..Args::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--socket" => a.socket = Some(it.next()?.into()),
            "--engine" => a.engine = Some(it.next()?.into()),
            "--profile" => a.profile = Some(it.next()?.into()),
            "--downloads" => a.downloads = Some(it.next()?.into()),
            "--filter" => a.filter = Some(it.next()?.into()),
            "--lang" => a.lang = Some(Lang::parse(&it.next()?)?),
            "--light" => a.light = true,
            "--private" => a.private = true,
            "--dpad" => a.dpad = true,
            "--direct" => a.direct = true,
            s if s.starts_with("--") => return None,
            s => a.url = Some(s.to_string()),
        }
    }
    Some(a)
}

/// Where downloads go without `--downloads`: the person's downloads area when the cell has it
/// (`$ULTAR_AREAS/downloads`, the files app's „Downloads“ – before 18.12.2026 a file stayed in
/// the browser's own `/data/Downloads`, where neither the files app nor the store found it),
/// else `$HOME/Downloads`.
fn default_downloads() -> PathBuf {
    std::env::var_os("ULTAR_AREAS")
        .map(|areas| PathBuf::from(areas).join("downloads"))
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(|| home().join("Downloads"))
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/data/ultar"), PathBuf::from)
}

fn fail(message: &dyn std::fmt::Display) -> ExitCode {
    let _ = writeln!(std::io::stderr(), "ultar-web: {message}");
    ExitCode::from(1)
}

fn start(a: Args) -> Result<(), Box<dyn std::error::Error>> {
    let lang = a.lang.unwrap_or_else(Lang::from_env);
    let profile = a
        .profile
        .clone()
        .unwrap_or_else(|| home().join(".local/share/ultar-web"));
    let downloads = a.downloads.clone().unwrap_or_else(default_downloads);
    std::fs::create_dir_all(&profile)?;
    std::fs::create_dir_all(&downloads)?;
    // The way out: straight to the internet (default), or through Tor when the browser's
    // setting says so (`tor` in settings.tsv, switched in the browser's settings; read here, so
    // a change applies from the next start). `--direct` always goes straight (the TV box).
    let tor_wanted = ultar_web::model::settings::Settings::load(&profile.join("settings.tsv"))
        .map(|s| s.tor)
        .unwrap_or(false);
    if a.direct || !tor_wanted {
        let _ = writeln!(std::io::stderr(), "ultar-web: route direct");
        return start_direct(a, lang, Paths { profile, downloads });
    }
    let _ = writeln!(std::io::stderr(), "ultar-web: route tor");
    start_tor(a, lang, Paths { profile, downloads })
}

/// The way through Tor (the browser's setting `tor`): WPE WebKit through Tor's SOCKS port, else
/// the reader engine over Tor; without Tor no page goes out at all.
fn start_tor(a: Args, lang: Lang, paths: Paths) -> Result<(), Box<dyn std::error::Error>> {
    let Paths { profile, downloads } = paths;
    // Pages go only through Tor (the persona of privacy::persona, the site never sees this
    // device's address); if Tor cannot start, no page goes out at all. The Tor client lives in
    // this process for the whole session, the engine reaches it only through its secret port.
    let tor = match ultar_tor::Tor::start(&profile.join("tor")) {
        Ok(t) => t,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "ultar-web: tor: {e}");
            let engine = OfflineEngine::new(Offline::NoTor);
            return show(engine, a, lang, Paths { profile, downloads });
        }
    };
    let paths = Paths {
        profile: profile.clone(),
        downloads: downloads.clone(),
    };
    let socks = ultar_web::privacy::gate::Socks::parse(&tor.proxy_url());
    // the only full engine is WPE WebKit (Servo was given up on 21.12.2026, OFFEN-PLAN 2.10)
    let full = start_box_engine(&a, &paths, socks);
    match full {
        Ok(engine) => {
            // the evidence in the app's log that the page engine is there (device check list T1)
            let _ = writeln!(std::io::stderr(), "ultar-web: full engine started");
            show(engine, a, lang, Paths { profile, downloads })
        }
        Err(e) => {
            // No full engine (bundle missing or refused to start, e.g. on the PC image): pages
            // are shown by the reader engine in pure Rust (text, links, Arabic); only if even
            // that cannot start, the window opens without pages (engine::offline).
            let _ = writeln!(
                std::io::stderr(),
                "ultar-web: full engine not available: {e}"
            );
            let route = Route::Tor(tor.proxy_url());
            match ReaderEngine::new(lang, &route) {
                Ok(reader) => {
                    let _ = writeln!(std::io::stderr(), "ultar-web: reader engine started");
                    let reader = reader.with_dpad(a.dpad);
                    show(reader, a, lang, Paths { profile, downloads })
                }
                Err(e) => {
                    let _ = writeln!(std::io::stderr(), "ultar-web: reader engine: {e}");
                    let engine = OfflineEngine::new(Offline::NoEngine);
                    show(engine, a, lang, Paths { profile, downloads })
                }
            }
        }
    }
}

/// The full engine of the TV box (WPE WebKit, `external/wpe-host`): to the internet without
/// Tor, through the browser's gate (`privacy::gate`), which keeps pages off this device and the
/// local network; the arrow keys of the remote move from link to link. Its host builds no cell – the kernel of
/// the box gives a process without privileges none – and confines itself instead: it refuses to
/// run as root, gives up new privileges and filters its system calls before WebKit starts. A
/// host that cannot ends, and the box keeps the reader engine, which runs no code of a page.
fn start_box_engine(
    a: &Args,
    paths: &Paths,
    socks: Option<ultar_web::privacy::gate::Socks>,
) -> Result<RemoteEngine, Box<dyn std::error::Error>> {
    let program = a
        .engine
        .clone()
        .unwrap_or_else(|| PathBuf::from(BUNDLE).join("libexec/ultar-web-engine"));
    let bundle = program
        .parent()
        .and_then(|p| p.parent())
        .map_or_else(|| PathBuf::from(BUNDLE), PathBuf::from);
    let engine_dir = paths.profile.join("engine");
    std::fs::create_dir_all(&engine_dir)?;
    // with Tor: the gate reaches every site through Tor's SOCKS port by name
    let gate = ultar_web::privacy::gate::Gate::start_via(socks)?;
    let mut agent = ultar_brand::release::Line::<160>::new();
    ultar_brand::release::write_user_agent(&mut agent, "UltarWeb", env!("CARGO_PKG_VERSION"))?;
    let config = HostConfig {
        program,
        cell: None,
        profile: engine_dir,
        downloads: paths.downloads.clone(),
        user_agent: agent.as_str().to_string(),
        filter: a
            .filter
            .clone()
            .or_else(|| Some(bundle.join("share/ultar-web/filter.json")).filter(|p| p.is_file())),
        // the way out: the browser's gate, which reaches only the internet – never this
        // device or the local network – and serves only the browser's own user
        proxy: Some(gate.proxy_url()),
        proxy_socket: None,
        // no cell, so no relay: the page processes run under the browser's user id and play
        // into the browser's own stream socket of the sound server
        audio_socket: Some(PathBuf::from(ultar_web::media::relay::AUDIO_SOCKET)),
        direct: false,
        spatial: a.dpad,
    };
    Ok(RemoteEngine::start(&config)?)
}

/// The TV box (`--direct`): pages straight to the internet, no Tor client started. The full
/// engine where it may start ([`start_box_engine`]), else the reader engine.
fn start_direct(a: Args, lang: Lang, paths: Paths) -> Result<(), Box<dyn std::error::Error>> {
    match start_box_engine(&a, &paths, None) {
        Ok(engine) => {
            let _ = writeln!(std::io::stderr(), "ultar-web: full engine started");
            return show(engine, a, lang, paths);
        }
        Err(e) => {
            let _ = writeln!(
                std::io::stderr(),
                "ultar-web: full engine not available: {e}"
            );
        }
    }
    match ReaderEngine::new(lang, &Route::Direct) {
        Ok(reader) => {
            let reader = reader.with_dpad(a.dpad);
            show(reader, a, lang, paths)
        }
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "ultar-web: reader engine: {e}");
            show(OfflineEngine::new(Offline::NoEngine), a, lang, paths)
        }
    }
}

/// The browser window over `engine` until it is closed.
fn show<E: WebEngine>(
    engine: E,
    a: Args,
    lang: Lang,
    paths: Paths,
) -> Result<(), Box<dyn std::error::Error>> {
    let theme = if a.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let tr = ultar_web::catalog::translator(lang)?;
    let ui = ultar_ui::ui::Ui::new(
        PaintEnv::new(lang, theme).with_session(a.light),
        InputMode::Pointer,
        ultar_ui::Size::new(992.0, 584.0),
        tr,
    )?;
    let files = Box::new(FilesApp {
        program: PathBuf::from("/usr/bin/ultar-files"),
    });
    // the TV image: arrows, OK and Back of a remote control operate the window too
    let mut browser = Browser::new(engine, ui, Some(paths), files)?.with_remote(a.dpad);
    // site permissions are asked in the system dialog (OFFEN-PLAN 7.11); without the bus
    // the launcher gave, every request is refused
    if let Some(bus) = std::env::var_os("ULTAR_BUS_SOCKET") {
        let socket = PathBuf::from(bus);
        // a page's file field: the Files window chooses, the file comes open (launcher.pick)
        let picker = ultar_pick::Picker::connect(Some(&socket), "browser");
        browser = browser
            .with_reporter(Box::new(ultar_web::app::activity::BusReporter::new(
                socket.clone(),
            )))
            .with_asker(Box::new(ultar_web::app::ask::BusAsker::new(socket)))
            .with_files(Box::new(ultar_web::app::page_ui::PickedFiles(picker)));
    }
    if a.private {
        browser.new_tab(true)?;
        browser.close_tab(0)?;
    }
    if let Some(url) = a.url {
        let field = browser.chrome().address;
        browser.open_typed(&url, field)?;
    }
    let socket = a
        .socket
        .unwrap_or_else(|| PathBuf::from(ultar_web::window::DEFAULT_SOCKET));
    let client = ultar_surface::client::Client::connect(&socket, ultar_web::window::APP_ID)?;
    ultar_web::window::run(&mut browser, client)?;
    Ok(())
}

fn main() -> ExitCode {
    // looking something up for the helper instead of the window (manifest `[service]`)
    if ultar_bus::doc_service::wanted() {
        return ultar_web::lookup::main(std::env::args().skip(1));
    }
    let Some(args) = parse() else {
        let _ = writeln!(std::io::stderr(), "usage: ultar-web [ADDRESS] [--socket PATH] [--engine PROGRAM] [--profile DIR] [--downloads DIR] [--filter FILE] [--lang ar|en|de] [--light] [--private] [--dpad] [--direct]");
        return ExitCode::from(2);
    };
    match start(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(&e),
    }
}
