//! The device of `foreignapp`: bus, launcher, system dialog, compositor and the
//! service `ultar-foreign`, with the paths of the test machine.

use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::foreign::{Progress, Step};
use ultar_bus::messages::launcher::AppStatus;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::{AuthResult, Authenticate, AuthenticateReply};
use ultar_bus::{Broker, Call, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_launcher::config::Config;
use ultar_launcher::platform::Platform;
use ultar_launcher::service::{self, Admins};
use ultar_launcher::Launcher;
use ultar_service::log::{output, wire, Logger};
use ultar_service::{Lifecycle, StopCause};
use ultar_sys::cell::PROC;

const POLICY: &str = include_str!("../../../../../rootfs/etc/ultar/bus-policy.toml");
pub const WORK: &str = "/tmp/fa";
/// The apps' own data: on the disk, as on a device (in memory there are other rules for links).
pub const APP_DATA: &str = "/data/appdata";
/// The compositor socket where the bridge looks for it (its default).
const UI_DIR: &str = "/run/ultar/ui";
const FOREIGN_ROOT: &str = "/data/foreign";
const SOURCES: &str = "/data/areas";
const IDENTITIES: [&str; 5] = [
    "system.launcher",
    "system.foreign",
    "system.sysdialog",
    "app.files",
    "app.settings",
];
const CALL: Duration = Duration::from_secs(60);

/// Command line.
pub struct Args {
    pub bin: PathBuf,
    /// The program file of the other system.
    pub file: PathBuf,
    pub groups: bool,
    pub draw: u64,
    /// The driver works the app on the screen.
    pub hand: bool,
    /// The app attacks its cell.
    pub attack: bool,
    /// The language of the programs and of the title bars.
    pub lang: String,
}

impl Args {
    pub fn parse() -> Option<Self> {
        let words: Vec<String> = std::env::args().skip(1).collect();
        let value = |name: &str| {
            let i = words.iter().position(|w| w == name)?;
            words.get(i + 1).cloned()
        };
        Some(Self {
            bin: PathBuf::from(value("--bin")?),
            file: PathBuf::from(value("--file").or_else(|| value("--deb"))?),
            groups: words.iter().any(|w| w == "--groups"),
            draw: value("--draw").map_or(Some(60), |d| d.parse().ok())?,
            hand: words.iter().any(|w| w == "--hand"),
            attack: words.iter().any(|w| w == "--attack"),
            lang: value("--lang").unwrap_or_else(|| "ar".into()),
        })
    }
}

/// Polls `f` until it is true or `limit` passed.
pub fn poll(limit: Duration, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    f()
}

/// The end of `job` on `foreign.progress`.
pub fn end_of(
    progress: &ultar_bus::TypedSubscription<Progress>,
    job: u64,
    limit: Duration,
) -> Option<Progress> {
    let end = Instant::now() + limit;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let Ok(p) = progress.recv_timeout(left) else {
            continue;
        };
        if p.job == job && matches!(p.step, Step::Done | Step::Cancelled | Step::Failed(_)) {
            return Some(p);
        }
    }
}

/// The running device.
pub struct World {
    pub file: PathBuf,
    /// The app the file became, once it is installed.
    app: std::sync::OnceLock<String>,
    pub launcher: Arc<Launcher>,
    groups: bool,
    _broker: Broker,
    life: Lifecycle,
    stop_dialog: Arc<AtomicBool>,
    asked: Arc<AtomicUsize>,
    children: Mutex<Vec<Child>>,
}

fn socket(identity: &str) -> PathBuf {
    Path::new(WORK).join(format!("bus/{identity}.sock"))
}

fn dir(path: &Path, mode: u32) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

fn config_text(groups: bool) -> String {
    let group = if groups {
        format!("group_root = \"{}\"\n", ultar_sys::machine::GROUP_ROOT)
    } else {
        String::new()
    };
    let accept = if groups { "" } else { "\"groups\"" };
    format!(
        "uid_first = 20000\nuid_last = 20009\nsystem_view = [\"/bin\"]\nshares = [\"{UI_DIR}\"]\n\
         accept_missing = [{accept}]\nmax_running = 4\nstop_grace_ms = 3000\n\
         [paths]\nstate_dir = \"{WORK}/state\"\ndata_root = \"{APP_DATA}\"\ncell_root = \"{WORK}/cells\"\n{group}\
         system_keys = \"{WORK}/keys/system\"\nstore_keys = \"{WORK}/keys\"\n\
         compositor_rights = \"{WORK}/share/compositor-apps.toml\"\noutput_socket = \"{WORK}/out.sock\"\n\
         foreign_runtime = \"{FOREIGN_ROOT}/linux\"\nforeign_bridge = \"{WORK}/bridge\"\n\
         foreign_setup = \"{FOREIGN_ROOT}/setup\"\n"
    )
}

fn layout(bin: &Path) -> std::io::Result<()> {
    for (path, mode) in [
        ("", 0o755),
        ("keys/system", 0o755),
        ("state", 0o700),
        ("cells", 0o700),
        ("share", 0o755),
        ("bridge", 0o755),
        ("bus", 0o755),
    ] {
        dir(&Path::new(WORK).join(path), mode)?;
    }
    dir(Path::new(APP_DATA), 0o700)?;
    dir(Path::new(UI_DIR), 0o755)?;
    dir(Path::new(SOURCES), 0o755)?;
    let (_, system) = ultar_pkg::keygen();
    let (_, store) = ultar_pkg::keygen();
    std::fs::write(format!("{WORK}/keys/system/km.ed25519"), system)?;
    std::fs::write(format!("{WORK}/keys/store.ed25519"), store)?;
    std::fs::write(format!("{WORK}/policy.toml"), POLICY)?;
    let bridge = Path::new(WORK).join("bridge/ultar-wayland");
    std::fs::copy(bin.join("ultar-wayland"), &bridge)?;
    std::fs::set_permissions(&bridge, std::fs::Permissions::from_mode(0o755))
}

fn broker() -> Result<Broker, String> {
    let policy =
        Policy::load(Path::new(&format!("{WORK}/policy.toml"))).map_err(|e| format!("{e:?}"))?;
    let mut builder = Broker::builder(policy);
    for identity in IDENTITIES {
        let fixed = Arc::new(FixedIdentity::new(
            Identity::new(identity).map_err(|e| format!("{e:?}"))?,
        ));
        builder = builder.listen(&socket(identity), fixed);
    }
    builder.start().map_err(|e| format!("{e:?}"))
}

fn open_launcher(bin: &Path, groups: bool) -> Result<Arc<Launcher>, String> {
    let config = Config::parse(&config_text(groups)).map_err(|e| format!("config {e:?}"))?;
    let helper = bin.join("ultar-launcher");
    let platform = Platform::detect(
        &helper,
        &config.paths.cell_root,
        config.paths.group_root.as_deref(),
    );
    let launcher = Launcher::open(config, platform, helper, Logger::discard())
        .map_err(|e| format!("launcher {e:?}"))?;
    let timer = Arc::clone(&launcher);
    std::thread::spawn(move || timer.run_timer());
    Ok(launcher)
}

/// What the apps print, said on the console: the launcher hands it to the log service, whose
/// place this takes. A program of another system that gives up says why only here.
fn said() -> std::io::Result<()> {
    let listener = UnixListener::bind(format!("{WORK}/out.sock"))?;
    std::thread::spawn(move || {
        for mut from in listener.incoming().flatten() {
            let (mut frames, mut buf) = (wire::FrameReader::new(), [0u8; 4096]);
            while let Ok(n @ 1..) = from.read(&mut buf) {
                let whole = frames.push(&buf[..n], |body| {
                    if let Ok(line) = output::decode_body(body) {
                        println!("FOREIGN-APP: AUS {}", line.text);
                    }
                });
                if whole.is_err() {
                    break;
                }
            }
        }
    });
    Ok(())
}

/// The system dialog: every question is answered "authorized" and counted.
fn dialog(stop: Arc<AtomicBool>, asked: Arc<AtomicUsize>) -> Result<(), String> {
    let client = Client::connect(
        &socket("system.sysdialog"),
        ClientOptions::named("system.sysdialog"),
    )
    .map_err(|e| format!("sysdialog {e:?}"))?;
    let endpoint = client
        .register("sysdialog")
        .map_err(|e| format!("sysdialog {e:?}"))?;
    std::thread::spawn(move || {
        let _keep = client;
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(100)) else {
                continue;
            };
            if request.decode::<Authenticate>().is_ok() {
                asked.fetch_add(1, Ordering::SeqCst);
                let _ = request.reply(&AuthenticateReply::plain(AuthResult::Authorized));
            }
        }
    });
    Ok(())
}

/// Fork + exec (the Ultar kernel releases a vfork parent only when the child exits).
fn spawn(program: &Path, args: &[&str]) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;
    Command::new(program)
        .args(args)
        .uid(0)
        .stdin(Stdio::null())
        .spawn()
}

impl World {
    pub fn start(args: &Args) -> Result<Self, String> {
        layout(&args.bin).map_err(|e| format!("layout {e}"))?;
        let name = args.file.file_name().ok_or("no file name")?;
        let file = Path::new(SOURCES).join(name);
        std::fs::copy(&args.file, &file).map_err(|e| format!("file {e}"))?;
        said().map_err(|e| format!("output {e}"))?;
        let broker = broker()?;
        let launcher = open_launcher(&args.bin, args.groups)?;
        // the programs in the language of the test, as the person's setting gives it to them
        launcher.follow_setting("region.language", &SettingValue::Text(args.lang.clone()));
        let life = serve_launcher(&launcher);
        let (stop_dialog, asked) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicUsize::new(0)),
        );
        dialog(Arc::clone(&stop_dialog), Arc::clone(&asked))?;
        let compositor = start_compositor(&args.bin, &args.lang)?;
        let service = start_service(&args.bin)?;
        Ok(Self {
            file,
            app: std::sync::OnceLock::new(),
            launcher,
            groups: args.groups,
            _broker: broker,
            life,
            stop_dialog,
            asked,
            children: Mutex::new(vec![compositor, service]),
        })
    }
}

/// The launcher's service on the bus, until the returned lifecycle stops.
fn serve_launcher(launcher: &Arc<Launcher>) -> Lifecycle {
    let life = Lifecycle::new();
    let admins = Arc::new(Mutex::new(Admins::load(Some(Path::new(&format!(
        "{WORK}/policy.toml"
    ))))));
    let (launcher, stop) = (Arc::clone(launcher), life.clone());
    std::thread::spawn(move || service::serve(socket("system.launcher"), launcher, admins, stop));
    life
}

/// The compositor on the screen, once its socket is there.
fn start_compositor(bin: &Path, lang: &str) -> Result<Child, String> {
    let rights = format!("{WORK}/share/compositor-apps.toml");
    let socket_path = format!("{UI_DIR}/compositor.sock");
    let compositor = spawn(
        &bin.join("ultar-compositor"),
        &[
            "--socket",
            &socket_path,
            "--allow-root",
            "--lang",
            lang,
            "--no-cursor",
            "--app-rights",
            &rights,
            "--app-uids",
            "20000-20009",
            "--app-rights-owner",
            "0",
        ],
    )
    .map_err(|e| format!("compositor {e}"))?;
    if !poll(Duration::from_secs(120), || {
        Path::new(&socket_path).exists()
    }) {
        return Err("the compositor has no socket".into());
    }
    Ok(compositor)
}

/// The real service `ultar-foreign`.
fn start_service(bin: &Path) -> Result<Child, String> {
    let bus = socket("system.foreign").display().to_string();
    spawn(
        &bin.join("ultar-foreign"),
        &[
            "--bus",
            &bus,
            "--root",
            FOREIGN_ROOT,
            "--sources",
            SOURCES,
            "--allow-root",
        ],
    )
    .map_err(|e| format!("ultar-foreign {e}"))
}

impl World {
    pub fn client(&self, identity: &str) -> Client {
        Client::connect(&socket(identity), ClientOptions::named(identity))
            .unwrap_or_else(|e| crate::fail(&format!("connect {identity}: {e:?}")))
    }

    pub fn call<C: Call>(&self, client: &Client, message: &C) -> C::Reply {
        client
            .call(message, CALL)
            .unwrap_or_else(|e| crate::fail(&format!("call: {e:?}")))
    }

    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    /// The app's id (after the installation).
    pub fn id(&self) -> &str {
        self.app.get().map_or("", String::as_str)
    }

    /// Takes the app the file is named after among those it brought (`mousepad.deb`:
    /// `foreign.deb-mousepad`), else the first.
    pub fn found(&self, apps: &[String]) -> bool {
        let stem = self.file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let named = format!("foreign.deb-{stem}");
        let app = apps.iter().find(|a| **a == named).or_else(|| apps.first());
        app.is_some_and(|a| self.app.set(a.clone()).is_ok())
    }

    pub fn app(&self) -> Option<AppStatus> {
        let id = self.id();
        self.launcher.list().into_iter().find(|a| a.app == id)
    }

    pub fn compositor_rights(&self) -> PathBuf {
        Path::new(WORK).join("share/compositor-apps.toml")
    }

    pub fn app_data(&self) -> PathBuf {
        Path::new(APP_DATA).join(self.id())
    }

    /// The processes of the app's cell (its memory group, or by name without groups).
    pub fn cell_pids(&self) -> Vec<u32> {
        // the app's group and its programs by name (a kernel whose group file stays empty)
        let mut pids = named(&["mousepad", "ultar-wayland"]);
        if self.groups {
            let group = Path::new(ultar_sys::machine::GROUP_ROOT).join("apps");
            group_pids(&group.join(self.id()), &mut pids);
        }
        pids.sort_unstable();
        pids.dedup();
        pids
    }

    /// The program itself runs in the cell (not only the bridge).
    pub fn window_drawn(&self) -> bool {
        self.cell_pids().iter().any(|pid| comm(*pid) == "mousepad")
    }

    /// Files below the app's data owned by `uid` (what the program wrote as itself).
    pub fn data_owned_by(&self, uid: u32) -> usize {
        fn walk(dir: &Path, uid: u32, n: &mut usize) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let Ok(meta) = entry.path().symlink_metadata() else {
                    continue;
                };
                if meta.uid() == uid {
                    *n += 1;
                }
                if meta.is_dir() {
                    walk(&entry.path(), uid, n);
                }
            }
        }
        let mut n = 0;
        walk(&self.app_data(), uid, &mut n);
        n
    }

    /// The package of a `.deb` is still in the area.
    pub fn installed(&self) -> bool {
        let Some(package) = self.id().strip_prefix("foreign.deb-") else {
            return false;
        };
        ["", ":amd64", ":all"].iter().any(|arch| {
            Path::new(FOREIGN_ROOT)
                .join(format!("linux/var/lib/dpkg/info/{package}{arch}.list"))
                .exists()
        })
    }

    pub fn stop(&self) {
        self.stop_dialog.store(true, Ordering::SeqCst);
        self.life.request_stop(StopCause::Request);
        let mut children = self
            .children
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for child in children.iter_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The processes of a memory group and of the groups in it (one per role of the app).
fn group_pids(group: &Path, pids: &mut Vec<u32>) {
    let procs = std::fs::read_to_string(group.join("cgroup.procs")).unwrap_or_default();
    pids.extend(procs.lines().filter_map(|l| l.trim().parse::<u32>().ok()));
    for entry in std::fs::read_dir(group).into_iter().flatten().flatten() {
        if entry.path().is_dir() {
            group_pids(&entry.path(), pids);
        }
    }
}

pub fn comm(pid: u32) -> String {
    std::fs::read_to_string(Path::new(PROC).join(pid.to_string()).join("comm"))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn named(names: &[&str]) -> Vec<u32> {
    std::fs::read_dir(PROC)
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
                .filter(|pid| names.contains(&comm(*pid).as_str()))
                .collect()
        })
        .unwrap_or_default()
}
