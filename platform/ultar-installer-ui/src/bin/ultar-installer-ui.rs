//! `ultar-installer-ui` – the graphical installer as a compositor client.
//!
//! ```text
//! ultar-installer-ui --source PATH (--disk PATH=NAME [--disk …] | --disks-dir DIR) [--plans DIR]
//!                    [--compositor PATH] [--bus PATH] [--lang ar|en|de] [--light] [--report]
//!                    [--auto NAME] [--state DIR]
//! ```
//! `--state DIR` – where the mark "writing has begun" is kept for an installer started again after a fault
//! (`remote_log::Begun`): cancelling it then says that the target is partly written.
//! `--auto NAME` – remote installation: when the medium's start partition carries a spec file of
//! this name (looked for as `/boot/efi/NAME`, `/NAME` and `/media/*/NAME`, where the kernel mounts
//! the medium's FAT partitions), the installer installs from it without a screen
//! (`ultar_installer_ui::headless`; the spec must name a partition under `require` that the target
//! holds now) and restarts; without the file the graphical installer opens as before. Lines:
//! `[installer-ui] remote: …`, each also in `ultar-fern.log` beside the spec, when one was prepared
//! there; a failure is shown on step 1 of the graphical installer. A spec with the line `repair` (`headless_repair`) writes the system of an installed
//! disk anew and keeps its data.
//! The live session's launcher passes the installation medium and the disks it offers. On the
//! Ultar kernel's installation medium (profile `installer`) these are the kernel's whole-disk
//! nodes: `--source /dev/ultar/medium --disks-dir /dev/ultar/disk` (every entry of the
//! directory is one disk, the boot disk is never among them; only the installer's user opens
//! them). "Cancel" restarts the machine too: the medium's session has no other program. `--report` writes one line per change of step, focus or the Next button's state to
//! standard error (`[installer-ui] step=… focus=… next=…`; never typed text) – the session's
//! console and the end-to-end test follow it. "Restart" on the last step asks the service manager
//! over the bus to end every service in order and restart the machine (`init.power`); when that
//! call is refused or the bus is gone, the installer says why and ends with 1 (init starts it again). Exit
//! status: 0 installed (restart), 3 cancelled (nothing written, restart), 1 failure, 2 usage.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;
use ultar_bus::{Client as Bus, ClientOptions};
use ultar_i18n::Lang;
use ultar_installer_ui::engine::{inspect, repair, write, EngineError};
use ultar_installer_ui::headless;
use ultar_installer_ui::headless_repair::{self, RepairSpec};
use ultar_installer_ui::ports::{BusDevices, FolderStore};
use ultar_installer_ui::remote_log::{self, Begun};
use ultar_installer_ui::wizard::{Step, Wizard};
use ultar_installer_ui::{Exit, InstallerApp};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

const APP_ID: &str = "system.installer";
const TICK: Duration = Duration::from_millis(100);

struct Options {
    compositor: Option<PathBuf>,
    bus: Option<PathBuf>,
    lang: Lang,
    light: bool,
    source: Option<PathBuf>,
    disks: Vec<(PathBuf, String)>,
    plans: PathBuf,
    report: bool,
    auto: Option<String>,
    begun: Begun,
}

/// Most disks taken from a `--disks-dir` directory.
const MAX_DISKS: usize = 32;

/// The entries of a disk directory (sorted by name), each named after its entry.
fn disks_in(dir: &std::path::Path) -> Option<Vec<(PathBuf, String)>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .take(MAX_DISKS)
        .collect();
    names.sort();
    Some(names.into_iter().map(|n| (dir.join(&n), n)).collect())
}

fn parse(args: impl Iterator<Item = String>) -> Option<Options> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut o = Options {
        compositor: env("ULTAR_COMPOSITOR"),
        bus: env("ULTAR_BUS_SOCKET"),
        lang: Lang::from_env(),
        light: false,
        source: None,
        disks: Vec::new(),
        plans: PathBuf::from("."),
        report: false,
        auto: None,
        begun: Begun::default(),
    };
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--bus" => o.bus = Some(args.next()?.into()),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            "--source" => o.source = Some(args.next()?.into()),
            "--plans" => o.plans = args.next()?.into(),
            "--report" => o.report = true,
            "--state" => o.begun = Begun::new(Some(Path::new(&args.next()?))),
            "--auto" => o.auto = Some(args.next()?).filter(|n| !n.contains('/') && !n.is_empty()),
            "--disks-dir" => o
                .disks
                .extend(disks_in(std::path::Path::new(&args.next()?))?),
            "--disk" => {
                let v = args.next()?;
                let (path, name) = v.split_once('=').unwrap_or((v.as_str(), v.as_str()));
                o.disks.push((path.into(), name.to_owned()));
            }
            _ => return None,
        }
    }
    Some(o)
}

enum Run {
    Exit(Exit),
    Failed,
}

type Report = Result<(u64, u64), Result<(), ultar_installer_ui::engine::EngineError>>;

/// Connects, builds the app and its window.
fn open(o: Options) -> Option<(UiWindow, InstallerApp)> {
    let socket = o.compositor.clone()?;
    let source = o.source.clone()?;
    let disks = o
        .disks
        .iter()
        .filter_map(|(p, n)| inspect(p, n).ok())
        .collect();
    let bus = Bus::connect(o.bus.as_ref()?, ClientOptions::named(APP_ID)).ok()?;
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    let new_ui = || {
        let tr = ultar_installer_ui::i18n::translator(o.lang);
        Ui::new(
            PaintEnv::new(o.lang, theme),
            InputMode::Pointer,
            Size::new(1.0, 1.0),
            tr,
        )
        .ok()
    };
    let ui = new_ui()?;
    let client = Client::connect(&socket, APP_ID).ok()?;
    let title = ui.translator().t("installer.title").into_owned();
    let mut window = UiWindow::new(client, &WindowConfig::toplevel(&title), ui).ok()?;
    let ui = std::mem::replace(window.ui_mut(), new_ui()?);
    let wizard = Wizard::new(source, disks);
    let mut app = InstallerApp::new(
        ui,
        wizard,
        Box::new(BusDevices(bus)),
        Box::new(FolderStore(o.plans)),
    )
    .ok()?;
    // The version to be installed is the live system's (the medium boots what it installs).
    app.model.version = release_version(std::path::Path::new("/etc/os-release"));
    std::mem::swap(window.ui_mut(), &mut app.ui);
    Some((window, app))
}

/// `VERSION_ID` of an os-release file (at most 4 KiB read).
fn release_version(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(4096)
        .read_to_string(&mut text)
        .ok()?;
    ultar_brand::release::field(&text, "VERSION_ID").map(str::to_owned)
}

/// Remembers that a disk is being written to; a mark that cannot be set only costs the exact text later.
fn mark(begun: &Begun) {
    if let Err(e) = begun.set() {
        say(&format!("[installer-ui] mark not set: {}", e.kind()));
    }
}

/// Starts writing what was confirmed, an installation or a repair, on its own thread.
fn start(app: &mut InstallerApp, begun: &Begun) -> Option<mpsc::Receiver<Report>> {
    let (tx, rx) = mpsc::channel();
    let progress_tx = tx.clone();
    let mut progress = move |d: u64, t: u64| {
        let _ = progress_tx.send(Ok((d, t)));
    };
    let work: Box<dyn FnOnce() -> Result<(), EngineError> + Send> = match app.take_install() {
        Some((confirm, plan)) => {
            Box::new(move || write::execute(&plan, &confirm, &mut progress))
        }
        None => {
            let (confirm, plan) = app.take_repair()?;
            Box::new(move || repair::execute(&plan, &confirm, &mut progress))
        }
    };
    mark(begun);
    std::thread::spawn(move || {
        let _ = tx.send(Err(work()));
    });
    Some(rx)
}

/// The line `--report` writes when step, focus or the Next button changed.
/// Writes one console line with a single `write`: `eprintln!` writes the text and the line end
/// apart, and a line of the service manager written in between (e.g. `[ultar-init …] ready devd`)
/// split the report so that the end-to-end test never saw it whole.
fn say(line: &str) {
    use std::io::Write;
    let mut whole = String::with_capacity(line.len() + 1);
    whole.push_str(line);
    whole.push('\n');
    let _ = std::io::stderr().lock().write_all(whole.as_bytes());
}

fn report_line(app: &InstallerApp) -> String {
    let focus = app.ui.focused().and_then(|node| {
        app.view
            .registry
            .entries()
            .iter()
            .find(|(n, _)| *n == node)
            .map(|(_, act)| format!("{act:?}"))
    });
    let next = app.view.next.map(|n| {
        if app.ui.is_disabled(n) {
            // the reason's catalog key (never a value the user typed)
            format!("off:{}", app.model.wizard.blocked().unwrap_or("-"))
        } else {
            "on".to_owned()
        }
    });
    // within step 8 the assistant's pages (boards InstallerModelTier, InstallerModelSource)
    let page = match app.model.wizard.prefs.assistant.page {
        Some(page) if app.model.wizard.step == Step::Components => format!("{page:?}"),
        _ => String::new(),
    };
    format!(
        "[installer-ui] step={:?}{page} focus={} next={}",
        app.model.wizard.step,
        focus.as_deref().unwrap_or("-"),
        next.as_deref().unwrap_or("-")
    )
}

/// Takes what the writing thread said since the last look; `false`: the window could not be changed.
/// The end builds the page anew, so it waits for the person's hand.
fn hear_worker(app: &mut InstallerApp, rx: &mpsc::Receiver<Report>, report: bool) -> bool {
    let mut ok = true;
    while !app.ui.is_busy() {
        let Ok(msg) = rx.try_recv() else {
            break;
        };
        ok &= match msg {
            Ok((d, t)) => app.progress(d, t).is_ok(),
            Err(result) => {
                if report {
                    let what = match app.model.wizard.repairs() {
                        true => "repair",
                        false => "installation",
                    };
                    match &result {
                        Ok(()) => say(&format!("[installer-ui] {what} written")),
                        Err(e) => say(&format!("[installer-ui] {what} failed: {e}")),
                    }
                }
                app.finished(result).is_ok()
            }
        };
    }
    ok
}

fn run(o: Options, remote_failure: Option<String>) -> Run {
    let (report, begun) = (o.report, o.begun.clone());
    let Some((mut window, mut app)) = open(o) else {
        if report {
            say("[installer-ui] cannot start (compositor, bus, medium or disks missing)");
        }
        return Run::Failed;
    };
    app.model.written = begun.is_set();
    if let Some(reason) = remote_failure {
        app.model.remote_failure = Some(ultar_bus::Text::key(remote_log::reason_key(&reason)));
        std::mem::swap(window.ui_mut(), &mut app.ui);
        let shown = app.rebuild();
        std::mem::swap(window.ui_mut(), &mut app.ui);
        if shown.is_err() {
            return Run::Failed;
        }
    }
    let mut worker: Option<mpsc::Receiver<Report>> = None;
    let mut last = String::new();
    loop {
        let Ok(actions) = window.dispatch(Some(TICK)) else {
            return Run::Failed;
        };
        let close = window.window().close_requested();
        if close {
            window.keep_open();
        }
        std::mem::swap(window.ui_mut(), &mut app.ui);
        let mut ok = app.actions(actions).is_ok();
        if close {
            ok &= app.ask_cancel().is_ok();
        }
        if let Some(rx) = start(&mut app, &begun) {
            worker = Some(rx);
        }
        if let Some(rx) = &worker {
            ok &= hear_worker(&mut app, rx, report);
        }
        if report {
            let line = report_line(&app);
            if line != last {
                say(&line);
                last = line;
            }
        }
        std::mem::swap(window.ui_mut(), &mut app.ui);
        if !ok {
            return Run::Failed;
        }
        if let Some(exit) = app.exit() {
            return Run::Exit(exit);
        }
        if window.draw().is_err() {
            return Run::Failed;
        }
    }
}

/// Asks the service manager to end every service in order and restart the machine.
fn restart(bus: Option<&std::path::Path>) -> Result<(), String> {
    use ultar_bus::messages::init::{Power, PowerAction};
    let path = bus.ok_or("no bus socket")?;
    let client = Bus::connect(path, ClientOptions::named(APP_ID)).map_err(|e| format!("{e:?}"))?;
    client
        .call(
            &Power {
                action: PowerAction::Reboot,
            },
            Duration::from_secs(5),
        )
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

/// Where the kernel mounts the medium's FAT partitions: the spec file `name` on one of them.
fn auto_spec(name: &str) -> Option<PathBuf> {
    let mut places = vec![
        PathBuf::from("/boot/efi").join(name),
        PathBuf::from("/").join(name),
    ];
    if let Ok(media) = std::fs::read_dir("/media") {
        let mut more: Vec<PathBuf> = media
            .filter_map(|e| Some(e.ok()?.path().join(name)))
            .collect();
        more.sort();
        places.extend(more);
    }
    places.into_iter().find(|p| p.is_file())
}

/// What became of the remote installation.
enum Remote {
    /// No spec on the medium: the graphical installer as always.
    None,
    /// Installed or repaired: restart.
    Done,
    /// Why not.
    Failed(String),
}

/// The remote installation from a spec on the medium. Every line goes to the console and at once into the
/// prepared log beside the spec ([`remote_log::LOG_NAME`]) – a machine without a serial console shows only the
/// graphical installer, and nobody saw why (device G1, 2026-12-23).
fn remote(o: &Options) -> Remote {
    let (Some(name), Some(source)) = (o.auto.as_deref(), o.source.as_deref()) else {
        return Remote::None;
    };
    let spec = auto_spec(name);
    let place = spec.as_ref().map_or_else(
        || auto_spec(remote_log::LOG_NAME),
        |p| Some(p.with_file_name(remote_log::LOG_NAME)),
    );
    if spec.is_none() && place.is_none() {
        return Remote::None;
    }
    let no_log = |e: std::io::Error| {
        say(&format!(
            "[installer-ui] remote: no log on the medium: {}",
            e.kind()
        ));
    };
    let mut log = place.and_then(|p| remote_log::Log::open(&p).map_err(no_log).ok());
    let mut hear = |line: String| {
        say(&format!("[installer-ui] remote: {line}"));
        if line == remote_log::WRITING {
            mark(&o.begun);
        }
        if let Some(Err(e)) = log.as_mut().map(|l| l.add(&line)) {
            no_log(e);
            log = None;
        }
    };
    let result = match &spec {
        Some(path) => from_spec(path, source, &o.disks, &mut hear),
        None => Err(format!("spec: no {name} on the medium")),
    };
    hear(match &result {
        Ok(done) => done.clone(),
        Err(e) => format!("failed: {e}"),
    });
    match result {
        Ok(_) => Remote::Done,
        Err(e) => Remote::Failed(e),
    }
}

/// Reads the spec at `path`, blackens its password and does what it says; the closing line.
fn from_spec(
    path: &Path,
    source: &Path,
    disks: &[(PathBuf, String)],
    hear: &mut dyn FnMut(String),
) -> Result<String, String> {
    hear(format!("spec {}", path.display()));
    let text = headless::read_spec(path)?;
    // the clear-text password leaves the medium as soon as it is in memory (register N-16)
    hear(match headless::scrub_spec(path) {
        Ok(n) => format!("password line(s) overwritten on the medium: {n}"),
        Err(e) => format!("password not overwritten on the medium: {}", e.kind()),
    });
    if let Some(floor) = ultar_installer_ui::engine::floor::machine() {
        hear(format!("rollback floor of this machine: {floor}"));
    }
    if let Some(spec) = RepairSpec::parse(&text) {
        let spec = spec.map_err(|e| format!("spec: {e}"))?;
        let parts = headless_repair::run(&spec, source, disks, hear)?;
        return Ok(format!("repaired: {parts} partitions, data kept"));
    }
    let spec = headless::Spec::parse(&text).map_err(|e| format!("spec: {e}"))?;
    if spec.require.is_none() {
        return Err("spec: require missing (the remote installation needs it)".to_owned());
    }
    hear(format!(
        "device chip (TPM): {}",
        if ultar_hal_system::crypt::has_tpm() {
            "yes"
        } else {
            "no"
        }
    ));
    let parts = headless::install(&spec, source.to_owned(), disks, hear)?;
    Ok(format!(
        "installed: A/B layout, {parts} partitions, slot A active"
    ))
}

fn main() -> ExitCode {
    let Some(options) = parse(std::env::args().skip(1)) else {
        return ExitCode::from(2);
    };
    let (bus, begun) = (options.bus.clone(), options.begun.clone());
    let failed = match remote(&options) {
        Remote::None => None,
        Remote::Failed(reason) => Some(reason),
        Remote::Done => return leave(bus.as_deref(), 0),
    };
    match run(options, failed) {
        Run::Exit(Exit::Restart) => leave(bus.as_deref(), 0),
        // the medium's session holds nothing but the installer: ending it alone left an empty screen
        // with the power switch as the only way out (device G1, 2026-12-23)
        Run::Exit(Exit::Cancelled) => {
            say(if begun.is_set() {
                "[installer-ui] cancelled (the target disk is partly written)"
            } else {
                "[installer-ui] cancelled (nothing written)"
            });
            leave(bus.as_deref(), 3)
        }
        // the service manager starts it again (`restart = "on-failure"`)
        Run::Failed => ExitCode::FAILURE,
    }
}

/// Restarts the machine and ends with `code`; said before the call: the service manager may end this process before
/// the answer. A refused restart is a failure: the installer opens again instead of leaving an empty screen.
fn leave(bus: Option<&Path>, code: u8) -> ExitCode {
    say("[installer-ui] restart requested");
    match restart(bus) {
        Ok(()) => ExitCode::from(code),
        Err(e) => {
            say(&format!("[installer-ui] restart not possible: {e}"));
            ExitCode::FAILURE
        }
    }
}
