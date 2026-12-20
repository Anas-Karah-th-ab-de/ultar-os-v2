//! The Store's real backend against a launcher over a real bus, under the **shipped** bus
//! policy (`rootfs/etc/ultar/bus-policy.toml`): an installation without room arrives as
//! "no space", the surface gets the launcher's list, "free" names exactly the launcher's
//! items of the chosen kinds, and the launcher's steps arrive as the percent. The launcher
//! here is a double that answers by its contract; the real one is tested in
//! `system/core/ultar-launcher/tests/free_space.rs`.

#![cfg(feature = "bus")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{
    Free, FreeItem, FreeItems, FreeItemsReply, FreeKind, FreeRef, FreeReply, Install, InstallReply,
    PermissionState, Progress, Uninstall, UninstallReply, ERROR_NO_SPACE, ERROR_PROTECTED,
};
use ultar_bus::{
    Broker, Client, ClientOptions, ErrorCode, Identity, IncomingRequest, Policy, TokenIdentity,
};
use ultar_store::action::{Command, StoreEvent};
use ultar_store::backend::{Backend, SystemBackend};
use ultar_store::component::OpPhase;
use ultar_store::error::{BackendError, SourceError, StoreError};
use ultar_store::source::{CatalogSource, LoadedCatalog, PackageWatch};
use ultar_store::space::InstallLimits;
use ultar_store::state::FreeEntry;

/// A source whose package files are on the device already.
struct Present;

impl CatalogSource for Present {
    fn name(&self) -> String {
        "double".into()
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        Err(SourceError::Unreadable)
    }

    fn ensure_package(
        &self,
        _path: &std::path::Path,
        _watch: &mut PackageWatch<'_>,
    ) -> Result<(), SourceError> {
        Ok(())
    }
}

/// A bus with the shipped policy; peers are who their token says.
fn bus(tag: &str) -> (Broker, PathBuf) {
    let policy =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/ultar/bus-policy.toml");
    let path = std::env::temp_dir().join(format!("store-space-{}-{tag}.sock", std::process::id()));
    let mut auth = TokenIdentity::new();
    for name in ["app.store", "system.launcher"] {
        auth = auth.with_token(name, Identity::new(name).unwrap());
    }
    let broker = Broker::builder(Policy::load(&policy).unwrap())
        .listen(&path, Arc::new(auth))
        .start()
        .unwrap();
    (broker, path)
}

fn connect(path: &std::path::Path, name: &str) -> Client {
    let options = ClientOptions {
        token: Some(name.to_owned()),
        ..ClientOptions::named(name)
    };
    Client::connect(path, options).unwrap()
}

fn listed() -> Vec<FreeItem> {
    let item = |kind, app: &str, bytes| FreeItem {
        kind,
        app: app.into(),
        bytes,
    };
    vec![
        item(FreeKind::Staging, "acme.game", Some(700)),
        item(FreeKind::OldVersion, "camera", Some(300)),
        item(FreeKind::OldVersion, "files", Some(200)),
    ]
}

/// The launcher double: `full.uap` has no room, every other package installs in three
/// published steps (one of another package in between); it lists [`listed`] and records
/// what it was asked to free.
fn serve(service: Client, freed: Arc<Mutex<Vec<FreeRef>>>) {
    let endpoint = service.register("launcher").unwrap();
    std::thread::spawn(move || {
        endpoint.run(|request| match request.method() {
            "install" => answer_install(&service, request),
            "uninstall" => {
                let _ = request.respond::<Uninstall>(uninstall);
            }
            "free_items" => {
                let _ = request.respond::<FreeItems>(|_| {
                    Ok(FreeItemsReply {
                        items: listed(),
                        available: Some(5_000),
                        reserve: 64,
                    })
                });
            }
            "free" => {
                let _ = request.respond::<Free>(|free| {
                    let bytes = 100 * free.items.len() as u64;
                    lock(&freed).extend(free.items);
                    Ok(FreeReply {
                        freed: bytes,
                        removed: 1,
                    })
                });
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        });
    });
}

/// The double's `install`: see [`serve`]; [`greedy`] and [`paced`] packages answer their own way.
fn answer_install(service: &Client, request: IncomingRequest) {
    let Ok(install) = request.decode::<Install>() else {
        let _ = request.fail(ErrorCode::BadPayload);
        return;
    };
    if install.package.ends_with("full.uap") {
        let _ = request.fail(ErrorCode::Service(ERROR_NO_SPACE));
        return;
    }
    if let Some(reply) = greedy(&install.package) {
        let _ = request.reply(&reply);
        return;
    }
    if let Some(reply) = paced(service, &install.package) {
        if reply {
            let _ = request.reply(&installed());
        }
        return;
    }
    let step = |package: &str, percent| {
        let _ = service.publish(&Progress {
            package: package.into(),
            app: "media".into(),
            percent,
        });
    };
    step(&install.package, 25);
    step("/cache/other.uap", 99);
    step(&install.package, 50);
    step(&install.package, 100);
    // the answer comes after the last step
    std::thread::sleep(std::time::Duration::from_millis(400));
    let _ = request.reply(&installed());
}

/// The double's `uninstall`: recorded in [`UNINSTALLED`]; a base app of the system stays installed.
fn uninstall(call: Uninstall) -> Result<UninstallReply, ErrorCode> {
    lock(&UNINSTALLED).push((call.app.clone(), call.keep_data));
    if call.app == "files" {
        return Err(ErrorCode::Service(ERROR_PROTECTED));
    }
    Ok(UninstallReply { stopped: 0 })
}

/// What the launcher double was asked to uninstall: app id and whether its data stays.
static UNINSTALLED: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());

/// The packages that declare more than their catalogue entry shows (OFFEN-PLAN 2.12):
/// `greedy.uap` installs the app `greedy`, `greedy-base.uap` the base app `files`,
/// `greedy-shown.uap` and `greedy-picked.uap` the apps `shown` and `picked`; all declare
/// `network` (shown), `background` and `ui.capture` (not shown by [`install`]).
fn greedy(package: &str) -> Option<InstallReply> {
    let app = match package.rsplit('/').next()? {
        "greedy.uap" => "greedy",
        "greedy-base.uap" => "files",
        "greedy-shown.uap" => "shown",
        "greedy-picked.uap" => "picked",
        _ => return None,
    };
    let state = |name: &str, granted| PermissionState {
        name: name.into(),
        granted,
    };
    Some(InstallReply {
        app: app.into(),
        uid: 20001,
        profile: "app.standard".into(),
        declared: vec![
            state("network", true),
            state("background", false),
            state("ui.capture", false),
        ],
    })
}

fn installed() -> InstallReply {
    InstallReply {
        app: "media".into(),
        uid: 20000,
        profile: "app.standard".into(),
        declared: Vec::new(),
    }
}

/// The packages that take their time: `slow.uap` works for 1.2 s and publishes a step
/// every 100 ms, `silent.uap` works as long without a single step, `endless.uap` keeps
/// publishing for 3 s. `Some(true)`: answer now; `Some(false)`: the request is dropped
/// unanswered; `None`: not one of them.
fn paced(service: &Client, package: &str) -> Option<bool> {
    let pause = std::time::Duration::from_millis(100);
    let steps = |count: u8| {
        for n in 1..=count {
            std::thread::sleep(pause);
            let _ = service.publish(&Progress {
                package: package.into(),
                app: "media".into(),
                percent: n.min(100),
            });
        }
    };
    if package.ends_with("slow.uap") {
        steps(12);
        Some(true)
    } else if package.ends_with("silent.uap") {
        std::thread::sleep(12 * pause);
        Some(true)
    } else if package.ends_with("endless.uap") {
        steps(30);
        Some(false)
    } else {
        None
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn run(backend: &SystemBackend, cmd: Command) -> Vec<StoreEvent> {
    let mut events = Vec::new();
    backend.run(cmd, &mut |e| events.push(e));
    events
}

/// The catalogue entry of every test package shows `files` and `network`.
fn install(package: &str) -> Command {
    Command::Install {
        app: "media".into(),
        path: package.into(),
        catalog_permissions: Some(vec!["files".into(), "network".into()]),
        needs: None,
    }
}

/// Short times for the tests: half a second without a sign of life, two seconds in all.
const LIMITS: InstallLimits = InstallLimits {
    quiet: Duration::from_millis(500),
    total: Duration::from_secs(2),
};

/// The Store's backend as `app.store` and what the launcher double was asked to free.
fn world(tag: &str) -> (Broker, SystemBackend, Arc<Mutex<Vec<FreeRef>>>) {
    let (broker, path) = bus(tag);
    let freed = Arc::new(Mutex::new(Vec::new()));
    serve(connect(&path, "system.launcher"), Arc::clone(&freed));
    let backend = SystemBackend::with_client(Arc::new(Present), connect(&path, "app.store"))
        .with_install_limits(LIMITS);
    (broker, backend, freed)
}

/// The launcher's part names itself before its percent.
fn unpack() -> StoreEvent {
    StoreEvent::Phase {
        app: "media".into(),
        phase: OpPhase::Unpack,
    }
}

fn outcome(events: &[StoreEvent]) -> Option<Result<(), StoreError>> {
    match events.last() {
        Some(StoreEvent::OperationDone { result, .. }) => Some(result.clone()),
        _ => None,
    }
}

fn steps(events: &[StoreEvent]) -> usize {
    let step = |e: &&StoreEvent| matches!(e, StoreEvent::Progress { .. });
    events.iter().filter(step).count()
}

const UNREACHABLE: StoreError = StoreError::Backend(BackendError::Unreachable);

#[test]
fn an_installation_that_reports_progress_may_take_longer_than_the_quiet_time() {
    let (_broker, backend, _) = world("slow");
    let started = Instant::now();
    let events = run(&backend, install("/cache/slow.uap"));
    // 1.2 s of work with a step every 100 ms: more than twice the quiet time
    assert!(started.elapsed() > 2 * LIMITS.quiet);
    assert_eq!(outcome(&events), Some(Ok(())));
    assert_eq!(steps(&events), 12);
}

#[test]
fn without_a_sign_of_life_the_wait_ends_after_the_quiet_time() {
    let (_broker, backend, _) = world("silent");
    let started = Instant::now();
    let events = run(&backend, install("/cache/silent.uap"));
    // the launcher would answer after 1.2 s; nobody waits that long for a silent one
    let waited = started.elapsed();
    assert!(waited >= LIMITS.quiet && waited < Duration::from_millis(1100));
    assert_eq!(events, [unpack(), done_with(UNREACHABLE)]);
}

#[test]
fn steps_without_end_stop_at_the_hard_limit() {
    let (_broker, backend, _) = world("endless");
    let started = Instant::now();
    let events = run(&backend, install("/cache/endless.uap"));
    // the steps would go on for 3 s
    let waited = started.elapsed();
    assert!(waited >= LIMITS.total && waited < Duration::from_millis(2800));
    assert_eq!(outcome(&events), Some(Err(UNREACHABLE)));
    assert!(steps(&events) >= 10);
}

fn done_with(error: StoreError) -> StoreEvent {
    StoreEvent::OperationDone {
        app: "media".into(),
        result: Err(error),
    }
}

#[test]
fn the_loaded_package_goes_after_the_installation_and_is_offered_when_space_is_short() {
    let tmp = tempfile::tempdir().unwrap();
    let file = |name: &str, bytes: usize| {
        let path = tmp.path().join(name);
        std::fs::write(&path, vec![0u8; bytes]).unwrap();
        path
    };
    let (full, other, media) = (
        file("full.uap", 900),
        file("other.uap", 40),
        file("media.uap", 5),
    );
    let catalogue = file("ultar-catalog.toml", 3);
    let (_broker, backend, freed) = world("cache");
    let backend = backend.with_package_cache(tmp.path());
    let path = |p: &std::path::Path| p.display().to_string();
    // no room for `full.uap`: it stays, and the Store offers its other packages only
    let events = run(&backend, install(&path(&full)));
    assert!(matches!(
        outcome(&events),
        Some(Err(StoreError::Backend(BackendError::NoSpace { .. })))
    ));
    let ask = Command::FreeItems {
        for_app: Some("media".into()),
        needs: None,
    };
    let listed = run(&backend, ask);
    let [StoreEvent::FreeItems(lines, _, _)] = listed.as_slice() else {
        panic!("{listed:?}");
    };
    let shown: Vec<(&str, Option<u64>)> = lines.iter().map(|l| (l.id.as_str(), l.size)).collect();
    let own = ("store-packages", Some(45));
    assert_eq!(
        shown,
        [("staging", Some(700)), ("old-updates", Some(500)), own]
    );
    // the Store's line alone: its folder is emptied, the launcher is not asked to free
    let go = Command::Free {
        ids: vec!["store-packages".into()],
        resume: Some("media".into()),
    };
    let done = StoreEvent::Freed {
        freed: 45,
        resumed: Some("media".into()),
    };
    assert_eq!(run(&backend, go), [done]);
    assert!(lock(&freed).is_empty());
    assert!(full.exists() && catalogue.exists() && !other.exists() && !media.exists());
    // an installation that succeeds takes its package file away
    let media = file("media.uap", 5);
    assert_eq!(
        outcome(&run(&backend, install(&path(&media)))),
        Some(Ok(()))
    );
    assert!(!media.exists() && full.exists() && catalogue.exists());
}

#[test]
fn the_launchers_error_is_no_space_and_its_steps_are_the_percent() {
    let (_broker, backend, _) = world("install");
    // (a) the launcher's error 15 is "no space", not a protocol error
    let no_space = StoreError::Backend(BackendError::NoSpace {
        required: None,
        available: None,
    });
    let refused = StoreEvent::OperationDone {
        app: "media".into(),
        result: Err(no_space),
    };
    assert_eq!(
        run(&backend, install("/cache/full.uap")),
        [unpack(), refused]
    );
    // (c) the launcher's steps of this package are the percent; another package's is not
    let step = |percent| StoreEvent::Progress {
        app: "media".into(),
        percent: Some(percent),
    };
    let done = StoreEvent::OperationDone {
        app: "media".into(),
        result: Ok(()),
    };
    assert_eq!(
        run(&backend, install("/cache/media.uap")),
        [unpack(), step(0.25), step(0.5), step(1.0), done]
    );
}

#[test]
fn the_surface_gets_the_launchers_list_and_free_names_the_chosen_kinds() {
    let (_broker, backend, freed) = world("free");
    // (b) one line per kind with the launcher's bytes; the need is the catalogue's size
    // and the launcher's reserve, what is free is the launcher's number
    let line = |id: &str, size| FreeEntry {
        id: id.into(),
        size: Some(size),
        selected: true,
    };
    let ask = Command::FreeItems {
        for_app: Some("media".into()),
        needs: Some(9_000),
    };
    let lines = vec![line("staging", 700), line("old-updates", 500)];
    assert_eq!(
        run(&backend, ask),
        [StoreEvent::FreeItems(lines, Some(9_064), Some(5_000))]
    );
    // freeing names exactly the launcher's items of the chosen kind, then the blocked
    // installation is tried again
    let go = Command::Free {
        ids: vec!["old-updates".into(), "trash".into()],
        resume: Some("media".into()),
    };
    assert_eq!(
        run(&backend, go),
        [StoreEvent::Freed {
            freed: 200,
            resumed: Some("media".into()),
        }]
    );
    let named: Vec<(FreeKind, String)> = lock(&freed)
        .iter()
        .map(|item| (item.kind, item.app.clone()))
        .collect();
    let old = |app: &str| (FreeKind::OldVersion, app.to_string());
    assert_eq!(named, [old("camera"), old("files")]);
}

#[test]
fn without_a_launcher_the_list_is_empty_and_nothing_is_claimed_as_freed() {
    let backend = SystemBackend::offline(Arc::new(Present));
    let ask = Command::FreeItems {
        for_app: Some("media".into()),
        needs: Some(9_000),
    };
    assert_eq!(
        run(&backend, ask),
        [StoreEvent::FreeItems(Vec::new(), None, None)]
    );
    let go = Command::Free {
        ids: vec!["staging".into()],
        resume: Some("media".into()),
    };
    assert_eq!(
        run(&backend, go),
        [StoreEvent::OperationDone {
            app: "media".into(),
            result: Err(StoreError::Backend(BackendError::NoLauncher)),
        }]
    );
}

#[test]
fn a_package_that_declares_more_than_its_catalogue_entry_is_refused_and_removed() {
    let (_broker, backend, _) = world("greedy");
    let events = run(&backend, install("/cache/greedy.uap"));
    let extra = vec!["background".to_string(), "ui.capture".to_string()];
    assert_eq!(
        outcome(&events),
        Some(Err(StoreError::Backend(
            BackendError::PermissionsExceedCatalog {
                extra: extra.clone(),
                removed: true,
            }
        )))
    );
    // removed again at once, its data kept
    assert!(lock(&UNINSTALLED).contains(&("greedy".to_string(), true)));

    // a base app the launcher keeps: still refused, and the message says it stayed
    let events = run(&backend, install("/cache/greedy-base.uap"));
    assert_eq!(
        outcome(&events),
        Some(Err(StoreError::Backend(
            BackendError::PermissionsExceedCatalog {
                extra,
                removed: false,
            }
        )))
    );
    assert!(lock(&UNINSTALLED).contains(&("files".to_string(), true)));
}

#[test]
fn a_package_within_its_catalogue_entry_or_from_a_picked_file_is_kept() {
    let (_broker, backend, _) = world("within");
    // what it declares is all shown: nothing is taken away
    let shown = Command::Install {
        app: "media".into(),
        path: "/cache/greedy-shown.uap".into(),
        catalog_permissions: Some(vec![
            "network".into(),
            "background".into(),
            "ui.capture".into(),
        ]),
        needs: None,
    };
    assert_eq!(outcome(&run(&backend, shown)), Some(Ok(())));
    // a file the person picked has no catalogue entry to compare with
    let picked = Command::Install {
        app: "/media/stick/greedy-picked.uap".into(),
        path: "/media/stick/greedy-picked.uap".into(),
        catalog_permissions: None,
        needs: None,
    };
    assert_eq!(outcome(&run(&backend, picked)), Some(Ok(())));
    let taken = lock(&UNINSTALLED);
    assert!(!taken
        .iter()
        .any(|(app, _)| app == "shown" || app == "picked"));
}

/// A source that counts the downloads it is asked for.
struct Counting(Arc<Mutex<u32>>);

impl CatalogSource for Counting {
    fn name(&self) -> String {
        "counting".into()
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        Err(SourceError::Unreadable)
    }

    fn ensure_package(
        &self,
        _path: &std::path::Path,
        _watch: &mut PackageWatch<'_>,
    ) -> Result<(), SourceError> {
        *lock(&self.0) += 1;
        Ok(())
    }
}

/// OFFEN-PLAN 2.14: with the catalogue's `size_installed` the Store asks the launcher for the
/// free bytes before it downloads; too little room is "no space" at once – nothing loaded,
/// nothing installed. Counter-check: with room (or without a figure) it loads and installs.
#[test]
fn too_little_room_is_known_before_the_download() {
    let (broker, path) = bus("before-download");
    let freed = Arc::new(Mutex::new(Vec::new()));
    serve(connect(&path, "system.launcher"), Arc::clone(&freed));
    let loads = Arc::new(Mutex::new(0));
    let backend = SystemBackend::with_client(
        Arc::new(Counting(Arc::clone(&loads))),
        connect(&path, "app.store"),
    )
    .with_install_limits(LIMITS);
    let with_needs = |needs| Command::Install {
        app: "media".into(),
        path: "/cache/media.uap".into(),
        catalog_permissions: Some(vec!["files".into(), "network".into()]),
        needs,
    };
    // the double has 5000 bytes free and keeps 64 in reserve
    let events = run(&backend, with_needs(Some(10_000)));
    assert_eq!(
        outcome(&events),
        Some(Err(StoreError::Backend(BackendError::NoSpace {
            required: Some(10_064),
            available: Some(5_000),
        })))
    );
    assert_eq!(*lock(&loads), 0, "nothing was downloaded");
    // just enough room: loaded and installed
    assert_eq!(
        outcome(&run(&backend, with_needs(Some(4_936)))),
        Some(Ok(()))
    );
    assert_eq!(*lock(&loads), 1);
    // no figure in the catalogue: nothing asked, the launcher's own check decides
    assert_eq!(outcome(&run(&backend, with_needs(None))), Some(Ok(())));
    assert_eq!(*lock(&loads), 2);
    drop(broker);
}

/// OFFEN-PLAN 2.14: cancelling in the no-space surface removes the package the installation
/// waited with from the Store's folder at once; a package outside that folder stays.
#[test]
fn a_cancelled_installation_that_waited_for_room_leaves_no_package() {
    let tmp = tempfile::tempdir().unwrap();
    let full = tmp.path().join("full.uap");
    std::fs::write(&full, vec![0u8; 900]).unwrap();
    let (_broker, backend, _) = world("cancel-blocked");
    let backend = backend.with_package_cache(tmp.path());
    let cancel = || Command::CancelOp {
        kind: ultar_store::state::OpKind::Install,
    };
    // counter-check: a package outside the Store's folder is never removed
    let elsewhere = tempfile::tempdir().unwrap();
    let stick = elsewhere.path().join("full.uap");
    std::fs::write(&stick, b"x").unwrap();
    run(&backend, install(&stick.display().to_string()));
    run(&backend, cancel());
    assert!(stick.exists());
    // the Store's own package that waited for room goes with the cancel
    let events = run(&backend, install(&full.display().to_string()));
    assert!(matches!(
        outcome(&events),
        Some(Err(StoreError::Backend(BackendError::NoSpace { .. })))
    ));
    assert!(full.exists(), "kept while the installation waits");
    run(&backend, cancel());
    assert!(!full.exists());
}
