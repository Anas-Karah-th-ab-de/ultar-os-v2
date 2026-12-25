//! `ultar-store` – the Store window (APP-RULES §2 `main.rs`: only start:
//! connect, register, loop). All logic lives in the library; this binary is
//! the wire between the compositor (window), the backend (launcher, files)
//! and the model.
//!
//! Environment:
//! * `ULTAR_COMPOSITOR_SOCKET` – compositor socket
//!   (default `/run/ultar/ui/compositor.sock`, the shipped socket).
//! * `ULTAR_BUS_SOCKET` – bus socket for `launcher.*` (the cell manager
//!   injects it; unset: operations honestly answer `store.error.no-launcher`).
//! * `ULTAR_STORE_CATALOG` – directory holding `ultar-catalog.toml` + `.sig`
//!   (the offline stick/folder). Unset: the store server (below), falling back
//!   to the catalogue built into the image.
//! * `ULTAR_STORE_URL` – the store server (`https://` only; default
//!   [`ultar_store::online::DEFAULT_URL`]); `ULTAR_STORE_OFFLINE=1` switches the
//!   server off. The server copy is verified like a stick and cached in
//!   `<data area>/catalog-cache` ([`ultar_store::data_dir`]: `ULTAR_STORE_DATA`, else the
//!   `HOME` the launcher gives every app – its own data area).
//! * `ULTAR_OPEN_URI` – a `store://app/<id>[?action=remove]` or `store://updates` deep link
//!   the launcher hands a fresh instance (the shell's "Details in Store" / overview search,
//!   the button of the update notification).
//!
//! `ultar-store --service` is the background service instead of the window: it looks for app
//! updates and tells about them ([`ultar_store::service`]).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ultar_store::action::{Command, StoreAction, StoreEvent};
use ultar_store::backend::{media_dir, Backend, SystemBackend};
use ultar_store::follow::{SharedMetered, SharedSettings};
use ultar_store::i18n;
use ultar_store::settings::AppUpdateSettings;
use ultar_store::state::{Area, Store};
use ultar_store::sticks::Sticks;
use ultar_store::view::{self, HitMap};
use ultar_surface::client::{Client, ClientError, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Lang, Size};

/// The shipped compositor socket (rootfs/etc/ultar/services/compositor.toml `--socket`).
const COMPOSITOR_DEFAULT: &str = "/run/ultar/ui/compositor.sock";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The manifest's `[service]`: no window, only the look for app updates (src/service.rs).
    if std::env::args().skip(1).any(|arg| arg == "--service") {
        return ultar_store::service::run();
    }
    // the device check of the online source: TLS on this CPU and what the server answers
    #[cfg(feature = "online")]
    if std::env::args().skip(1).any(|arg| arg == "--online-check") {
        let url = std::env::var("ULTAR_STORE_URL")
            .unwrap_or_else(|_| ultar_store::online::DEFAULT_URL.to_string());
        print!("{}", ultar_store::online_https::check(&url));
        return Ok(());
    }
    let mut words = std::env::args().skip(1);
    if words.any(|arg| arg == "--component-check") {
        return component_check(words);
    }
    let lang = Lang::from_env();
    let translator = i18n::full_translator(lang)?;
    // the person's theme, accent and text size, handed over by the app launcher
    let env = PaintEnv::new(lang, ThemeKind::Dark).with_session(false);
    let mut ui = Ui::new(
        env,
        InputMode::Pointer,
        Size::new(1280.0, 800.0),
        translator,
    )?;

    let mut store = Store::new();
    let mut hits = HitMap::default();
    view::build(&mut ui, &store, &mut hits)?;

    let wires = spawn_worker()?;
    let mut auto = spawn_followers();
    let socket =
        std::env::var("ULTAR_COMPOSITOR_SOCKET").unwrap_or_else(|_| COMPOSITOR_DEFAULT.to_string());
    let client = Client::connect(PathBuf::from(&socket).as_path(), "org.ultar.store")?;
    let mut win = UiWindow::new(client, &WindowConfig::toplevel(&store_title(lang)), ui)?;

    // First load: catalogue; the installed list follows as its answer.
    wires.send(store.act(StoreAction::Area(Area::Discover)));
    wires.send(vec![Command::ReloadCatalog]);
    // A deep link (store://app/<id>, ULTAR_OPEN_URI) opens that app's page once the
    // catalogue is on its way; applied after Discover so it is not reset.
    if let Some(link) = ultar_store::deeplink::from_env() {
        for action in link.actions() {
            wires.send(store.act(action));
        }
    }
    event_loop(&mut win, &mut store, &mut hits, &wires, &mut auto)
}

/// The device check of the runtime components ([`ultar_store::component::check`],
/// `tools/foreign/geraet-bausteine.sh`): `[--as UID:GID] [entry]`. With `--as` a shell of root
/// starts it again as the Store's own user, by which the bus and the service know the Store.
fn component_check(
    mut words: impl Iterator<Item = String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let first = words.next();
    if first.as_deref() == Some("--as") {
        use std::os::unix::process::CommandExt;
        let user = words.next().unwrap_or_default();
        let (uid, gid) = user.split_once(':').ok_or("--as UID:GID")?;
        let mut again = std::process::Command::new(std::env::current_exe()?);
        again.arg("--component-check").args(words);
        let ended = again.uid(uid.parse()?).gid(gid.parse()?).status()?;
        std::process::exit(ended.code().unwrap_or(1));
    }
    let source = ultar_store::source::from_env();
    let backend = SystemBackend::new(source, bus_socket().map(PathBuf::from))?;
    let mut say = |line: String| println!("{line}");
    let fine = ultar_store::component::check::run(&backend, first.as_deref(), &mut say);
    std::process::exit(i32::from(!fine))
}

/// The wires to the backend worker.
struct Wires {
    cmd_tx: Sender<Command>,
    event_rx: Receiver<StoreEvent>,
    /// Stops a running download – an app package or a runtime component (the worker is busy
    /// with it, so a command would wait behind it).
    cancel: Arc<AtomicBool>,
    /// The token of the click that opens another app ([`SystemBackend::token_slot`]).
    token: Arc<AtomicU64>,
}

impl Wires {
    /// [`Wires::send`] for what the person did in `win`: an app opened by it (the app itself,
    /// Settings on its storage page) comes up with the keyboard.
    fn send_from(&self, win: &mut UiWindow, cmds: Vec<Command>) -> Result<(), ClientError> {
        if (cmds.iter()).any(|c| matches!(c, Command::Launch(_) | Command::OpenStorage)) {
            let token = win.activation_token()?.unwrap_or(0);
            self.token.store(token, Ordering::Relaxed);
        }
        self.send(cmds);
        Ok(())
    }

    /// Sends the commands of one action; a new installation clears the stop flag.
    fn send(&self, cmds: Vec<Command>) {
        for cmd in cmds {
            if matches!(
                cmd,
                Command::Install { .. } | Command::InstallComponent { .. }
            ) {
                self.cancel.store(false, Ordering::Relaxed);
            }
            let _ = self.cmd_tx.send(cmd);
        }
    }
}

/// Automatic app updates (`updates.auto_apps`): the shared settings and metered flag the
/// follower threads keep current, the tick they send on a relevant change, and when the
/// window loop last rechecked (it also rechecks periodically for the install window).
struct AutoUpdate {
    settings: SharedSettings,
    metered: SharedMetered,
    tick: Receiver<()>,
    last: Instant,
}

/// Starts the settings and network followers on the bus (when a socket is given). Without a
/// bus the defaults stay (automatic updates on, window 02:00–05:00, metered unknown) and no
/// tick ever comes, so nothing runs by itself — browsing still works.
fn spawn_followers() -> AutoUpdate {
    let settings: SharedSettings = Arc::new(Mutex::new(AppUpdateSettings::default()));
    let metered: SharedMetered = Arc::new(Mutex::new(None));
    let (tick_tx, tick_rx) = mpsc::channel();
    if let Some(socket) = bus_socket() {
        let options = ultar_bus::ClientOptions::named("app.store");
        if let Ok(client) = ultar_bus::Client::connect(PathBuf::from(&socket).as_path(), options) {
            ultar_store::follow::follow_settings(
                client.clone(),
                Arc::clone(&settings),
                tick_tx.clone(),
            );
            ultar_store::follow::follow_net(client, Arc::clone(&metered), tick_tx);
        }
    }
    AutoUpdate {
        settings,
        metered,
        tick: tick_rx,
        last: Instant::now(),
    }
}

/// Rechecks whether automatic app updates may run now and starts them if so. Runs when a
/// follower ticked (a setting or the connection changed) and at least once a minute (the
/// install window opens with time). The model decides; nothing runs while an operation is
/// in flight or the setting is off.
fn run_auto_update(store: &mut Store, wires: &Wires, auto: &mut AutoUpdate) -> bool {
    let mut ticked = false;
    while auto.tick.try_recv().is_ok() {
        ticked = true;
    }
    if !ticked && auto.last.elapsed() < Duration::from_secs(60) {
        return false;
    }
    auto.last = Instant::now();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let settings = auto
        .settings
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    let metered = *auto
        .metered
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let chosen_changed = store.chosen != settings.chosen;
    if chosen_changed {
        store.chosen = settings.chosen.clone();
    }
    let cmds = store.auto_update(settings.allowed_now(now, metered));
    let started = !cmds.is_empty();
    // through the wires: an earlier cancel must not stop this new installation
    wires.send(cmds);
    chosen_changed || started
}

/// The backend worker: commands in, events out, nothing blocks the UI thread.
fn spawn_worker() -> Result<Wires, Box<dyn std::error::Error>> {
    let backend = Arc::new(SystemBackend::new(
        ultar_store::source::from_env(),
        bus_socket().map(PathBuf::from),
    )?);
    let (cancel, token) = (backend.cancel_flag(), backend.token_slot());
    let (event_tx, event_rx) = mpsc::channel::<StoreEvent>();
    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
    std::thread::spawn(move || {
        // loaded package files left behind for more than a day go first (bounded, and on
        // this thread: the window never waits for it)
        backend.sweep_package_cache();
        while let Ok(cmd) = cmd_rx.recv() {
            let tx = &event_tx;
            backend.run(cmd, &mut |ev| {
                let _ = tx.send(ev);
            });
        }
    });
    Ok(Wires {
        cmd_tx,
        event_rx,
        cancel,
        token,
    })
}

/// Builds the page anew. That clears the input state; the caret stays in the search field while
/// the user types (it restarts at the end).
fn rebuild(
    win: &mut UiWindow,
    store: &Store,
    hits: &mut HitMap,
) -> Result<(), Box<dyn std::error::Error>> {
    let had_focus = hits
        .search_field()
        .is_some_and(|field| win.ui_mut().focused() == Some(field));
    view::build(win.ui_mut(), store, hits)?;
    if let Some(field) = hits.search_field().filter(|_| had_focus) {
        let _ = win.ui_mut().focus(field);
    }
    Ok(())
}

/// The frame loop: answers → state, input → actions → state, redraw on change.
fn event_loop(
    win: &mut UiWindow,
    store: &mut Store,
    hits: &mut HitMap,
    wires: &Wires,
    auto: &mut AutoUpdate,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut dirty = true;
    let mut shape = view::shape(win.ui_mut());
    let mut sticks = Sticks::new(media_dir());
    loop {
        let now = view::shape(win.ui_mut());
        if std::mem::replace(&mut shape, now) != now {
            dirty = true;
        }
        while let Ok(ev) = wires.event_rx.try_recv() {
            wires.send(store.event(ev));
            dirty = true;
        }
        wires.send(
            sticks
                .look(store.area, Instant::now())
                .into_iter()
                .collect(),
        );
        // Automatic app updates (updates.auto_apps), gated on the window and the connection.
        if run_auto_update(store, wires, auto) {
            dirty = true;
        }
        if dirty {
            rebuild(win, store, hits)?;
            dirty = false;
        }
        let actions = win.dispatch(Some(Duration::from_millis(30)))?;
        for action in actions {
            let node = action.node;
            let Some(store_action) = hits.translate(win.ui_mut(), &action) else {
                continue;
            };
            if matches!(store_action, StoreAction::More) {
                hits.open_more(win.ui_mut(), node)?;
            }
            if matches!(store_action, StoreAction::Cancel) {
                wires.cancel.store(true, Ordering::Relaxed);
            }
            wires.send_from(win, store.act(store_action))?;
            dirty = true;
        }
        if win.window().close_requested() {
            return Ok(());
        }
    }
}

fn bus_socket() -> Option<String> {
    std::env::var("ULTAR_BUS_SOCKET").ok()
}

/// The window title is the app name from the catalog (brand rule: app
/// windows show the app name, never the product name).
fn store_title(lang: Lang) -> String {
    i18n::full_translator(lang)
        .map(|tr| tr.t("app.store.name").into_owned())
        .unwrap_or_else(|_| "Ultar Store".to_string())
}
