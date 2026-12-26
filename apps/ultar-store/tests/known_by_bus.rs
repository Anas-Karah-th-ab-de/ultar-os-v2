//! The Store asks the launcher what the installed apps are called and what their data takes
//! (`launcher.about`) – over a real bus under the shipped policy, before it shows the list; a
//! launcher of an earlier version, which has no such call, still gives the list.

#![cfg(feature = "bus")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use ultar_bus::messages::launcher::{
    About, AboutReply, AppAbout, AppStatus, History, HistoryReply, List, ListReply,
};
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_store::action::{Command, StoreEvent};
use ultar_store::backend::{Backend, SystemBackend};
use ultar_store::error::SourceError;
use ultar_store::source::{CatalogSource, LoadedCatalog};
use ultar_store::state::InstalledApp;

struct Nothing;

impl CatalogSource for Nothing {
    fn name(&self) -> String {
        "double".into()
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        Err(SourceError::Unreadable)
    }
}

fn status(app: &str) -> AppStatus {
    AppStatus {
        app: app.into(),
        uid: 20_000,
        profile: "app.system".into(),
        version: "0.9.10".into(),
        instances: Vec::new(),
        size_bytes: Some(42),
    }
}

/// The installed apps a Store hears of from a launcher double; `knows`: it has the call.
fn heard(tag: &str, knows: bool) -> Vec<InstalledApp> {
    let dir = std::env::temp_dir().join(format!("store-known-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let policy =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/ultar/bus-policy.toml");
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let _broker = Broker::builder(Policy::load(&policy).unwrap())
        .listen(&dir.join("launcher"), fixed("system.launcher"))
        .listen(&dir.join("store"), fixed("app.store"))
        .start()
        .unwrap();
    let connect = |path: &Path| Client::connect(path, ClientOptions::named("test")).unwrap();
    let service = connect(&dir.join("launcher"));
    let endpoint = service.register("launcher").unwrap();
    std::thread::spawn(move || {
        let _service = service;
        endpoint.run(|request| {
            let _ = match request.method() {
                "list" => request.respond::<List>(|_| {
                    let apps = vec![status("backup"), status("notes")];
                    Ok(ListReply { apps })
                }),
                "history" => request.respond::<History>(|_| Ok(HistoryReply::default())),
                "about" if knows => request.respond::<About>(|ask| {
                    let told = AppAbout {
                        app: "backup".into(),
                        name: format!("Sicherung ({})", ask.lang),
                        in_system: true,
                        data_bytes: Some(7),
                    };
                    Ok(AboutReply { apps: vec![told] })
                }),
                _ => request.fail(ErrorCode::UnknownMethod),
            };
        });
    });
    let backend = SystemBackend::with_client(Arc::new(Nothing), connect(&dir.join("store")));
    let mut lists = Vec::new();
    backend.run(Command::ReloadInstalled, &mut |event| {
        if let StoreEvent::Installed(apps) = event {
            lists.push(apps);
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lists.len(), 1, "one list, complete at once");
    lists.remove(0)
}

#[test]
fn the_list_comes_with_what_the_launcher_knows_of_each_app() {
    let apps = heard("told", true);
    let backup = &apps[0];
    let about = backup.about.as_ref().expect("told of");
    let lang = ultar_ui::Lang::from_env().code();
    assert_eq!(about.name, format!("Sicherung ({lang})"));
    assert_eq!((about.in_system, about.data), (true, Some(7)));
    assert_eq!((backup.id.as_str(), backup.size), ("backup", Some(42)));
    // an app the launcher says nothing of keeps its line
    assert_eq!((apps[1].id.as_str(), &apps[1].about), ("notes", &None));
}

#[test]
fn a_launcher_without_the_call_still_gives_the_list() {
    let apps = heard("older", false);
    let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["backup", "notes"]);
    assert!(apps.iter().all(|a| a.about.is_none() && a.size == Some(42)));
}
