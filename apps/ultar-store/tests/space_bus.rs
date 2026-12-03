//! The Store's real backend against a launcher over a real bus, under the **shipped** bus
//! policy (`rootfs/etc/ultar/bus-policy.toml`): an installation without room arrives as
//! "no space", the surface gets the launcher's list, "free" names exactly the launcher's
//! items of the chosen kinds, and the launcher's steps arrive as the percent. The launcher
//! here is a double that answers by its contract; the real one is tested in
//! `system/core/ultar-launcher/tests/free_space.rs`.

#![cfg(feature = "bus")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::launcher::{
    Free, FreeItem, FreeItems, FreeItemsReply, FreeKind, FreeRef, FreeReply, Install, InstallReply,
    Progress, ERROR_NO_SPACE,
};
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, Identity, Policy, TokenIdentity};
use ultar_store::action::{Command, StoreEvent};
use ultar_store::backend::{Backend, SystemBackend};
use ultar_store::error::{BackendError, SourceError, StoreError};
use ultar_store::source::{CatalogSource, LoadedCatalog, PackageWatch};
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
            "install" => {
                let Ok(install) = request.decode::<Install>() else {
                    let _ = request.fail(ErrorCode::BadPayload);
                    return;
                };
                if install.package.ends_with("full.uap") {
                    let _ = request.fail(ErrorCode::Service(ERROR_NO_SPACE));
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
                let _ = request.reply(&InstallReply {
                    app: "media".into(),
                    uid: 20000,
                    profile: "app.standard".into(),
                    declared: Vec::new(),
                });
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

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn run(backend: &SystemBackend, cmd: Command) -> Vec<StoreEvent> {
    let mut events = Vec::new();
    backend.run(cmd, &mut |e| events.push(e));
    events
}

fn install(package: &str) -> Command {
    Command::Install {
        app: "media".into(),
        path: package.into(),
    }
}

/// The Store's backend as `app.store` and what the launcher double was asked to free.
fn world(tag: &str) -> (Broker, SystemBackend, Arc<Mutex<Vec<FreeRef>>>) {
    let (broker, path) = bus(tag);
    let freed = Arc::new(Mutex::new(Vec::new()));
    serve(connect(&path, "system.launcher"), Arc::clone(&freed));
    let backend = SystemBackend::with_client(Arc::new(Present), connect(&path, "app.store"));
    (broker, backend, freed)
}

#[test]
fn the_launchers_error_is_no_space_and_its_steps_are_the_percent() {
    let (_broker, backend, _) = world("install");
    // (a) the launcher's error 15 is "no space", not a protocol error
    let no_space = StoreError::Backend(BackendError::NoSpace {
        required: None,
        available: None,
    });
    assert_eq!(
        run(&backend, install("/cache/full.uap")),
        [StoreEvent::OperationDone {
            app: "media".into(),
            result: Err(no_space),
        }]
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
        [step(0.25), step(0.5), step(1.0), done]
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
