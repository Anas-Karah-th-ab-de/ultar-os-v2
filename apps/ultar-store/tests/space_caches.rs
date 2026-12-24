//! "Not enough space": the line "Temporary files" is the cache folders of apps that do not run
//! (OFFEN-PLAN 2.6a (1)) – asked for and emptied over a real bus under the shipped policy; a
//! launcher of an earlier version, which has no such call, gives no line and spoils nothing.

#![cfg(feature = "bus")]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use ultar_bus::messages::launcher::{
    CacheFree, CacheItem, CacheItems, CacheItemsReply, FreeItems, FreeItemsReply, FreeReply,
};
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_store::action::{Command, StoreEvent};
use ultar_store::backend::{Backend, SystemBackend};
use ultar_store::error::SourceError;
use ultar_store::source::{CatalogSource, LoadedCatalog};
use ultar_store::state::FreeEntry;

struct Nothing;

impl CatalogSource for Nothing {
    fn name(&self) -> String {
        "double".into()
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        Err(SourceError::Unreadable)
    }
}

struct World {
    _broker: Broker,
    backend: SystemBackend,
    /// The apps whose caches the launcher double was asked to empty.
    emptied: Arc<Mutex<Vec<String>>>,
}

/// A launcher double by its contract; `knows`: it has the calls for caches.
fn world(tag: &str, knows: bool) -> World {
    let dir = std::env::temp_dir().join(format!("store-caches-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let policy =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/ultar/bus-policy.toml");
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let broker = Broker::builder(Policy::load(&policy).unwrap())
        .listen(&dir.join("launcher"), fixed("system.launcher"))
        .listen(&dir.join("store"), fixed("app.store"))
        .start()
        .unwrap();
    let connect = |path: &Path| Client::connect(path, ClientOptions::named("test")).unwrap();
    let service = connect(&dir.join("launcher"));
    let endpoint = service.register("launcher").unwrap();
    let emptied: Arc<Mutex<Vec<String>>> = Arc::default();
    let asked = Arc::clone(&emptied);
    std::thread::spawn(move || {
        let _service = service;
        endpoint.run(|request| {
            let _ = match request.method() {
                "free_items" => request.respond::<FreeItems>(|_| Ok(FreeItemsReply::default())),
                "cache_items" if knows => request.respond::<CacheItems>(|_| {
                    let item = |app: &str, bytes| CacheItem {
                        app: app.into(),
                        bytes,
                    };
                    let items = vec![item("browser", Some(800)), item("maps", None)];
                    Ok(CacheItemsReply { items })
                }),
                "cache_free" if knows => request.respond::<CacheFree>(|free| {
                    asked.lock().unwrap().extend(free.apps);
                    Ok(FreeReply {
                        freed: 900,
                        removed: 2,
                    })
                }),
                _ => request.fail(ErrorCode::UnknownMethod),
            };
        });
    });
    let backend = SystemBackend::with_client(Arc::new(Nothing), connect(&dir.join("store")));
    World {
        _broker: broker,
        backend,
        emptied,
    }
}

fn run(backend: &SystemBackend, command: Command) -> Vec<StoreEvent> {
    let mut events = Vec::new();
    backend.run(command, &mut |event| events.push(event));
    events
}

fn ask() -> Command {
    Command::FreeItems {
        for_app: None,
        needs: None,
    }
}

fn free(id: &str) -> Command {
    Command::Free {
        ids: vec![id.into()],
        resume: None,
    }
}

#[test]
fn the_caches_are_the_line_temporary_files_and_go_when_it_is_chosen() {
    let w = world("line", true);
    let line = FreeEntry {
        id: "temp".into(),
        size: Some(800),
        selected: true,
    };
    let listed = run(&w.backend, ask());
    let [StoreEvent::FreeItems(lines, _, _)] = listed.as_slice() else {
        panic!("{listed:?}");
    };
    assert_eq!(lines, &[line]);
    // another line was chosen: the caches stay
    run(&w.backend, free("old-updates"));
    assert!(w.emptied.lock().unwrap().is_empty());
    let freed = StoreEvent::Freed {
        freed: 900,
        resumed: None,
    };
    assert_eq!(run(&w.backend, free("temp")), [freed]);
    assert_eq!(*w.emptied.lock().unwrap(), ["browser", "maps"]);
}

#[test]
fn a_launcher_without_the_call_gives_no_line() {
    let w = world("older", false);
    let listed = run(&w.backend, ask());
    let [StoreEvent::FreeItems(lines, _, available)] = listed.as_slice() else {
        panic!("{listed:?}");
    };
    assert!(lines.is_empty() && available.is_none());
}
