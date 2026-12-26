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
//! only through the browser's gate (docs/archiv/integration/wpe-engine.md). Either engine reaches only
//! public addresses, never this device or the local network.
//! Exit codes: 0 closed normally, 1 failed, 2 usage.

use std::io::Write;
use std::os::fd::BorrowedFd;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use ultar_i18n::Lang;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_web::app::{Browser, BusFiles, FilesApp, Handoff, Paths};
use ultar_web::engine::choice::{choose, Engine};
use ultar_web::engine::offline::OfflineEngine;
use ultar_web::engine::reader::{self, ReaderEngine};
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::engine::WebEngine;
use ultar_web::privacy::gate::{home::System, pages::Pages, sites::Sites, Gate, Socks};
use ultar_web::window::Addresses;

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

/// Makes a folder for this user alone, whatever the umask (007 in the cell of an app with file
/// areas); one that is there stays as it is.
fn private_folder(dir: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

fn start(a: Args) -> Result<(), Box<dyn std::error::Error>> {
    let lang = a.lang.unwrap_or_else(Lang::from_env);
    let profile = a
        .profile
        .clone()
        .unwrap_or_else(|| home().join(".local/share/ultar-web"));
    let downloads = a.downloads.clone().unwrap_or_else(default_downloads);
    private_folder(&profile)?;
    std::fs::create_dir_all(&downloads)?;
    // The way out: straight to the internet (default), or through Tor when the browser's
    // setting says so (`tor` in settings.tsv, switched in the browser's settings; read here, so
    // a change applies from the next start). `--direct` always goes straight (the TV box).
    let tor_wanted = ultar_web::model::settings::Settings::load(&profile.join("settings.tsv"))
        .map(|s| s.tor)
        .unwrap_or(false);
    let tor_wanted = tor_wanted && !a.direct;
    let mut log = |line: &str| {
        let _ = writeln!(std::io::stderr(), "ultar-web: {line}");
    };
    log(if tor_wanted {
        "route tor"
    } else {
        "route direct"
    });
    let paths = Paths { profile, downloads };
    // The Tor client lives in this process for the whole session, the engines reach it only
    // through its secret port.
    let mut tor = None;
    let mut sites = Sites::default();
    let picked = choose(
        tor_wanted,
        || {
            let client = ultar_tor::Tor::start(&paths.profile.join("tor"))?;
            let url = client.proxy_url();
            tor = Some(client);
            Ok::<_, Box<dyn std::error::Error>>(url)
        },
        |socks| {
            let (engine, gate) = start_box_engine(&a, &paths, socks, lang)?;
            sites = gate.sites();
            Ok::<_, Box<dyn std::error::Error>>(engine)
        },
        |route| Ok(ReaderEngine::new(lang, route)?.with_dpad(a.dpad)),
        &mut log,
    );
    let way = Way {
        sites,
        tor: tor_wanted,
    };
    let shown = match picked {
        Engine::Full(engine) => show(engine, a, lang, paths, way),
        Engine::Reader(engine) => show(engine, a, lang, paths, way),
        Engine::None(why) => show(OfflineEngine::new(why), a, lang, paths, way),
    };
    drop(tor);
    shown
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
    socks: Option<Socks>,
    lang: Lang,
) -> Result<(RemoteEngine, Gate), Box<dyn std::error::Error>> {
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
    let pages = Pages::new(&ultar_web::catalog::translator(lang)?);
    let gate = Gate::start_via(socks, pages)?;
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
    Ok((RemoteEngine::start(&config)?, gate))
}

/// What the window has to know of the engine's way out.
struct Way {
    /// What it did not reach.
    sites: Sites,
    /// It goes through Tor.
    tor: bool,
}

fn empty_window(a: &Args, lang: Lang) -> Result<Ui, Box<dyn std::error::Error>> {
    let theme = if a.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let tr = ultar_web::catalog::translator(lang)?;
    Ok(Ui::new(
        PaintEnv::new(lang, theme).with_session(a.light),
        InputMode::Pointer,
        ultar_ui::Size::new(992.0, 584.0),
        tr,
    )?)
}

/// The browser window over `engine` until it is closed.
fn show<E: WebEngine>(
    engine: E,
    a: Args,
    lang: Lang,
    paths: Paths,
    way: Way,
) -> Result<(), Box<dyn std::error::Error>> {
    let ui = empty_window(&a, lang)?;
    let bus = std::env::var_os("ULTAR_BUS_SOCKET").map(PathBuf::from);
    let files: Box<dyn Handoff> = match &bus {
        Some(socket) => Box::new(BusFiles::new(socket.clone())),
        None => Box::new(FilesApp {
            program: PathBuf::from("/usr/bin/ultar-files"),
        }),
    };
    // the TV image: arrows, OK and Back of a remote control operate the window too
    let browser = Browser::new(engine, ui, Some(paths), files)?;
    let browser = browser.with_remote(a.dpad).with_sites(way.sites);
    // an address in the home network is opened after a question. Through Tor only an address, no
    // name: where a name leads would be asked past it
    let mut browser = browser.with_home(Arc::new(System), !way.tor);
    // site permissions are asked in the system dialog (OFFEN-PLAN 7.11); without the bus
    // the launcher gave, every request is refused
    let mut addresses = None;
    if let Some(socket) = bus {
        addresses = follow(&socket);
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
    ultar_web::window::run(&mut browser, client, addresses)?;
    Ok(())
}

/// Links other apps open while the browser runs: its profile belongs to one process, so they come
/// to this one (manifest `[open] running`, OFFEN-PLAN 2.7).
struct Links(ultar_pick::Openings);

impl Addresses for Links {
    fn fd(&self) -> BorrowedFd<'_> {
        self.0.fd()
    }
    fn take(&mut self) -> Option<(String, Option<u64>)> {
        let opening = self.0.take()?;
        Some((opening.uri?, opening.activation_token))
    }
}

fn follow(socket: &Path) -> Option<Box<dyn Addresses>> {
    let options = ultar_bus::ClientOptions::named("browser");
    let bus = ultar_bus::Client::connect(socket, options).ok()?;
    let links = ultar_pick::Openings::follow(bus, "browser")?;
    Some(Box::new(Links(links)))
}

fn main() -> ExitCode {
    // the same program is the helper that reads the pictures of pages, without rights
    if reader::PICTURES.is_helper() {
        return reader::serve_pictures();
    }
    reader::PICTURES.here();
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
