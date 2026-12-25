//! Runtime components in the Store („Linux programs“, „Windows programs“, „Android apps“):
//! an entry exists only when the catalogue offers the component for this device; its state
//! comes from the service `foreign`; installing it goes through the real clicks and a
//! scripted backend, and every end is shown as what it is.

mod common;

use common::Scene;
use ultar_store::action::{Command, StoreAction, StoreEvent};
use ultar_store::backend::{Backend, ScriptedBackend};
use ultar_store::catalog::Catalog;
use ultar_store::component::{ComponentError, OpPhase, RuntimeArea};
use ultar_store::error::{BackendError, StoreError};
use ultar_store::source::LoadedCatalog;
use ultar_store::state::{Area, InstalledApp, OpState};
use ultar_store::Store;
use ultar_ui::Lang;

const LINUX: &str = "foreign.linux-programs";
const WINDOWS: &str = "foreign.windows-programs";
const ANDROID: &str = "foreign.android-apps";

/// One `[[component]]` of the catalogue.
fn component(id: &str, source: &str, name: &str, arch: &str, extra: &str) -> String {
    let stem = format!("foreign.linux-runtime-26.04-20261201-{source}-amd64");
    format!(
        "[[component]]\nid = \"{id}\"\ncategory = \"{source}\"\nsource = \"{source}\"\n\
         icon = \"package\"\npublisher = \"KM Code Craft\"\nversion = \"26.04-20261201\"\n\
         arch = \"{arch}\"\npackage = \"{stem}.uap\"\nsize_download = 2048\n\
         sha256 = \"{hash}\"\narchive = \"{stem}.tar.gz\"\nsize_archive = 734003200\n\
         sha256_archive = \"{hash}\"\nsize_installed = 1288490188\n{extra}\
         [component.name]\nar = \"{name}\"\nen = \"{name}\"\n\
         [component.summary]\nar = \"s\"\nen = \"s\"\n\
         [component.description]\nar = \"d\"\nen = \"d\"\n",
        hash = "ab".repeat(32)
    )
}

/// A catalogue with one app and the given components.
fn catalog(components: &[String]) -> LoadedCatalog {
    let app =
        "[[app]]\nid = \"doc\"\ncategory = \"office\"\nsource = \"ultar\"\nicon = \"office\"\n\
               publisher = \"KM Code Craft\"\nversion = \"1.0.0\"\npackage = \"doc.uap\"\n\
               [app.name]\nar = \"Documents\"\nen = \"Documents\"\n\
               [app.summary]\nar = \"s\"\nen = \"s\"\n[app.description]\nar = \"d\"\nen = \"d\"\n";
    let text = format!("format_version = 1\n{app}{}", components.concat());
    LoadedCatalog {
        catalog: Catalog::parse(&text).expect("catalogue parses"),
        verified: true,
        signer: Some("test-key".into()),
        dir: Some("/cache".into()),
    }
}

fn here() -> &'static str {
    std::env::consts::ARCH
}

/// The three components as a release would offer them: each richer one keeps the parts of
/// the one before.
fn offered() -> LoadedCatalog {
    catalog(&[
        component(LINUX, "linux", "Linux programs", here(), ""),
        component(WINDOWS, "windows", "Windows programs", here(), ""),
        component(
            ANDROID,
            "android",
            "Android apps",
            here(),
            "provides = [\"windows\"]\n",
        ),
    ])
}

fn area(version: &str, windows: bool, android: bool) -> RuntimeArea {
    RuntimeArea {
        installed: true,
        version: version.into(),
        size_bytes: 900_000_000,
        windows,
        android,
    }
}

fn none() -> RuntimeArea {
    RuntimeArea::default()
}

/// A store with the catalogue loaded and the service's answer.
fn store(loaded: LoadedCatalog, runtime: Option<RuntimeArea>) -> Store {
    let mut s = Store::new();
    s.event(StoreEvent::CatalogLoaded(Ok(loaded)));
    s.event(StoreEvent::Runtime(runtime));
    s
}

fn scene(store: Store) -> Scene {
    Scene::new(store, Lang::En, common::dark(), common::WIDE)
}

fn page(store: Store, id: &str) -> Scene {
    let mut s = scene(store);
    s.store.act(StoreAction::Open(id.into()));
    s.rebuild();
    s
}

fn shows(scene: &mut Scene, text: &str) -> bool {
    scene.a11y_texts().iter().any(|t| t.contains(text))
}

/// Runs commands through the backend and feeds the answers back, like the window loop.
fn pump(scene: &mut Scene, backend: &ScriptedBackend, cmds: Vec<Command>) {
    let mut events = Vec::new();
    for cmd in cmds {
        backend.run(cmd, &mut |ev| events.push(ev));
    }
    for ev in events {
        let more = scene.store.event(ev);
        if !more.is_empty() {
            pump(scene, backend, more);
        }
    }
    scene.rebuild();
}

#[test]
fn an_entry_exists_only_when_the_catalogue_offers_the_component() {
    // no component in the catalogue: no entry, however the device is
    let mut plain = scene(store(catalog(&[]), Some(area("26.04-1", true, true))));
    assert_eq!(plain.store.apps().len(), 1);
    for name in ["Linux programs", "Windows programs", "Android apps"] {
        assert!(!shows(&mut plain, name), "{name}");
    }
    assert!(plain.store.entry(WINDOWS).is_none());
    // the built-in catalogue of the image offers none either
    let image = store(common::loaded_from_asset(), Some(none()));
    assert!(image.catalog.data.as_ref().unwrap().components.is_empty());
    // offered: the three entries are on Discover and found by the search
    let mut s = scene(store(offered(), Some(none())));
    for name in ["Linux programs", "Windows programs", "Android apps"] {
        assert!(shows(&mut s, name), "{name}");
    }
    s.store.act(StoreAction::Search("android".into()));
    s.rebuild();
    assert!(shows(&mut s, "Android apps") && !shows(&mut s, "Documents"));
}

#[test]
fn a_component_for_another_processor_is_not_offered_here() {
    let other = if here() == "x86_64" {
        "aarch64"
    } else {
        "x86_64"
    };
    let loaded = catalog(&[
        component(LINUX, "linux", "Linux programs", other, ""),
        component(WINDOWS, "windows", "Windows programs", here(), ""),
    ]);
    let mut s = scene(store(loaded, Some(none())));
    assert!(s.store.entry(LINUX).is_none() && !s.store.is_component(LINUX));
    assert!(!shows(&mut s, "Linux programs"));
    assert!(s.store.is_component(WINDOWS) && shows(&mut s, "Windows programs"));
}

#[test]
fn the_installed_state_is_what_the_service_says() {
    let installed = |runtime| {
        let s = store(offered(), runtime);
        [LINUX, WINDOWS, ANDROID].map(|id| s.is_installed(id))
    };
    assert_eq!(installed(None), [false; 3]);
    assert_eq!(installed(Some(none())), [false; 3]);
    let same = "26.04-20261201";
    assert_eq!(
        installed(Some(area(same, false, false))),
        [true, false, false]
    );
    assert_eq!(
        installed(Some(area(same, true, false))),
        [true, true, false]
    );
    assert_eq!(installed(Some(area(same, true, true))), [true; 3]);
    // the area's version is the entry's installed version
    let s = store(offered(), Some(area("26.04-20261101", true, false)));
    assert_eq!(s.installed_app(WINDOWS).unwrap().version, "26.04-20261101");
    // a component is no app of the launcher: the launcher's list does not make or drop it
    let mut s = s;
    s.event(StoreEvent::Installed(vec![InstalledApp {
        id: "doc".into(),
        version: "1.0.0".into(),
        size: None,
        last_used_ms: None,
    }]));
    assert!(s.is_installed(WINDOWS) && s.is_installed("doc"));
    assert_eq!(s.installed.len(), 1);
    // gone at the service: gone in the Store
    s.event(StoreEvent::Runtime(Some(none())));
    assert!(!s.is_installed(WINDOWS) && !s.is_installed(LINUX));
}

#[test]
fn an_update_is_offered_only_by_the_entry_that_keeps_every_part() {
    let updates = |runtime| {
        let s = store(offered(), Some(runtime));
        [LINUX, WINDOWS, ANDROID].map(|id| s.update_available(id))
    };
    // current: nothing to update
    assert_eq!(updates(area("26.04-20261201", true, false)), [false; 3]);
    assert_eq!(updates(area("26.10-1", false, false)), [false; 3]);
    // older, plain Linux: the Linux entry updates (the others are not installed)
    assert_eq!(
        updates(area("26.04-20261101", false, false)),
        [true, false, false]
    );
    // older, with Wine: only „Windows programs“ updates – „Linux programs“ would take Wine away
    assert_eq!(
        updates(area("26.04-20261101", true, false)),
        [false, true, false]
    );
    // older, with Wine and Android: only the component that has both
    assert_eq!(
        updates(area("26.04-20261101", true, true)),
        [false, false, true]
    );
}

#[test]
fn the_page_offers_install_and_the_click_asks_for_both_pinned_files() {
    let mut s = page(store(offered(), Some(none())), WINDOWS);
    assert!(shows(&mut s, "Install"));
    // what installing means is said before the click, with the size of the download
    assert!(shows(&mut s, "An administrator confirms"));
    let cmds = s.click(&StoreAction::Install(WINDOWS.into()));
    let [Command::InstallComponent { app, files }] = cmds.as_slice() else {
        panic!("unexpected {cmds:?}");
    };
    assert_eq!(app, WINDOWS);
    assert_eq!(files.dir, "/cache");
    assert_eq!(
        files.package,
        "foreign.linux-runtime-26.04-20261201-windows-amd64.uap"
    );
    assert_eq!(
        files.archive,
        "foreign.linux-runtime-26.04-20261201-windows-amd64.tar.gz"
    );
    assert_eq!(
        (files.size_package, files.size_archive),
        (2048, 734_003_200)
    );
    assert_eq!(files.sha256_archive, "ab".repeat(32));
    // never the launcher's package installation
    assert!(!cmds.iter().any(|c| matches!(c, Command::Install { .. })));
}

#[test]
fn the_phases_are_shown_and_the_store_cannot_cancel_what_the_service_does() {
    let mut s = page(store(offered(), Some(none())), LINUX);
    s.click(&StoreAction::Install(LINUX.into()));
    s.rebuild();
    assert!(shows(&mut s, "Downloading"));
    assert!(s.hits.node_for(&StoreAction::Cancel).is_some());
    s.answer(StoreEvent::Progress {
        app: LINUX.into(),
        percent: Some(0.42),
    });
    assert!(shows(&mut s, "42"));
    for (phase, text, cancel) in [
        (OpPhase::Check, "Handing over", true),
        (OpPhase::Confirm, "Waiting for an administrator", false),
        (OpPhase::Unpack, "unpacks", false),
    ] {
        s.answer(StoreEvent::Phase {
            app: LINUX.into(),
            phase,
        });
        assert!(shows(&mut s, text), "{text}");
        assert_eq!(
            s.hits.node_for(&StoreAction::Cancel).is_some(),
            cancel,
            "{phase:?}"
        );
        // a new phase has no percent of its own yet
        let op = s.store.operation.as_ref().unwrap();
        assert_eq!(op.state(LINUX), Some(&OpState::Running(None)));
    }
}

#[test]
fn a_finished_installation_shows_installed_only_after_the_service_says_so() {
    let be = ScriptedBackend::with_catalog(Ok(offered()));
    be.set_runtime(Some(none()));
    be.set_runtime_after_install(area("26.04-20261201", true, false));
    let mut s = scene(Store::new());
    pump(&mut s, &be, vec![Command::ReloadCatalog]);
    assert!(!s.store.is_installed(WINDOWS));
    s.store.act(StoreAction::Open(WINDOWS.into()));
    s.rebuild();
    let cmds = s.click(&StoreAction::Install(WINDOWS.into()));
    pump(&mut s, &be, cmds);
    assert!(s.store.operation.is_none());
    assert!(s.store.is_installed(WINDOWS) && s.store.is_installed(LINUX));
    assert!(!s.store.is_installed(ANDROID));
    // installed: no Install, nothing to open or remove here
    assert!(shows(&mut s, "Installed. Programs of this kind"));
    for gone in [
        StoreAction::Install(WINDOWS.into()),
        StoreAction::Launch(WINDOWS.into()),
        StoreAction::Remove(WINDOWS.into()),
    ] {
        assert!(s.hits.node_for(&gone).is_none(), "{gone:?}");
    }
    // nor on the cards and in the Installed list (it is no app of the launcher)
    s.store.act(StoreAction::Area(Area::Discover));
    s.rebuild();
    assert!(s
        .hits
        .node_for(&StoreAction::Launch(WINDOWS.into()))
        .is_none());
    assert!(s.store.installed.iter().all(|a| a.id != WINDOWS));
}

#[test]
fn a_success_the_service_does_not_confirm_is_not_shown_as_installed() {
    // the backend reports the job as done, but the area is still not there
    let be = ScriptedBackend::with_catalog(Ok(offered()));
    be.set_runtime(Some(none()));
    let mut s = scene(Store::new());
    pump(&mut s, &be, vec![Command::ReloadCatalog]);
    s.store.act(StoreAction::Open(LINUX.into()));
    s.rebuild();
    let cmds = s.click(&StoreAction::Install(LINUX.into()));
    pump(&mut s, &be, cmds);
    assert!(!s.store.is_installed(LINUX));
    assert!(s
        .hits
        .node_for(&StoreAction::Install(LINUX.into()))
        .is_some());
}

#[test]
fn every_failure_is_named_on_the_page_and_nothing_counts_as_installed() {
    for error in ComponentError::ALL {
        let be = ScriptedBackend::with_catalog(Ok(offered()));
        be.set_runtime(Some(none()));
        be.installs(
            ANDROID,
            Err(StoreError::Backend(BackendError::Component(error))),
        );
        let mut s = scene(Store::new());
        pump(&mut s, &be, vec![Command::ReloadCatalog]);
        s.store.act(StoreAction::Open(ANDROID.into()));
        s.rebuild();
        let cmds = s.click(&StoreAction::Install(ANDROID.into()));
        pump(&mut s, &be, cmds);
        let text = s.ui.translator().t(error.key()).into_owned();
        assert_ne!(text, error.key(), "{error:?} has no text");
        assert!(shows(&mut s, &text), "{error:?}");
        assert!(!s.store.is_installed(ANDROID), "{error:?}");
        // the person can try again
        assert!(
            s.hits
                .node_for(&StoreAction::Install(ANDROID.into()))
                .is_some(),
            "{error:?}"
        );
    }
}

#[test]
fn a_component_that_would_take_a_part_away_is_not_offered() {
    // the area has Android apps; the catalogue's Windows component has no Android runtime
    let loaded = catalog(&[
        component(LINUX, "linux", "Linux programs", here(), ""),
        component(WINDOWS, "windows", "Windows programs", here(), ""),
        component(ANDROID, "android", "Android apps", here(), ""),
    ]);
    let mut s = page(
        store(loaded, Some(area("26.04-20261201", false, true))),
        WINDOWS,
    );
    assert!(s.store.component_blocked(WINDOWS));
    assert!(shows(&mut s, "would replace the Linux area"));
    assert!(s
        .hits
        .node_for(&StoreAction::Install(WINDOWS.into()))
        .is_none());
    // a request that did not come from a button starts nothing either
    assert!(s.store.act(StoreAction::Install(WINDOWS.into())).is_empty());
    assert!(s.store.operation.is_none());
    // with a component that has both, it is offered
    let s = store(offered(), Some(area("26.04-20261201", true, false)));
    assert!(!s.component_blocked(ANDROID));
}

#[test]
fn without_the_service_nothing_is_offered_for_installation() {
    let mut s = page(store(offered(), None), LINUX);
    assert!(shows(&mut s, "is not running on this device"));
    assert!(s
        .hits
        .node_for(&StoreAction::Install(LINUX.into()))
        .is_none());
    assert!(s.store.act(StoreAction::Install(LINUX.into())).is_empty());
}

#[test]
fn a_source_without_the_files_offers_nothing() {
    // the catalogue is known but not where its files are (no directory)
    let mut loaded = offered();
    loaded.dir = None;
    let mut s = page(store(loaded, Some(none())), LINUX);
    assert!(s.store.component_files(LINUX).is_none());
    assert!(s
        .hits
        .node_for(&StoreAction::Install(LINUX.into()))
        .is_none());
    assert!(shows(&mut s, "Not available from this source yet."));
}

#[test]
fn components_never_join_update_all_or_the_automatic_updates() {
    let mut s = store(offered(), Some(area("26.04-20261101", false, false)));
    s.event(StoreEvent::Installed(vec![InstalledApp {
        id: "doc".into(),
        version: "0.9.0".into(),
        size: None,
        last_used_ms: None,
    }]));
    assert!(s.update_available(LINUX) && s.update_available("doc"));
    let cmds = s.act(StoreAction::UpdateAll);
    assert_eq!(s.update_queue, ["doc"]);
    assert!(matches!(cmds.as_slice(), [Command::Install { app, .. }] if app == "doc"));
    let mut s = store(offered(), Some(area("26.04-20261101", false, false)));
    assert!(s.auto_update(true).is_empty());
    // the Updates page still lists it, and its button is the person's own click
    let mut scene = scene(s);
    scene.store.act(StoreAction::Area(Area::Updates));
    scene.rebuild();
    assert!(shows(&mut scene, "Linux programs"));
    let cmds = scene.click(&StoreAction::Install(LINUX.into()));
    assert!(matches!(
        cmds.as_slice(),
        [Command::InstallComponent { app, .. }] if app == LINUX
    ));
}

#[test]
fn a_requirement_is_a_link_only_when_the_catalogue_offers_it() {
    // the image catalogue: Firefox names the component, which is not offered there
    let mut image = page(store(common::loaded_from_asset(), Some(none())), "firefox");
    assert!(image.store.entry(LINUX).is_none());
    assert!(shows(
        &mut image,
        "a component this catalogue does not offer"
    ));
    assert!(!shows(&mut image, LINUX), "no raw id on the page");
    assert!(image
        .hits
        .node_for(&StoreAction::Open(LINUX.into()))
        .is_none());
    assert!(image
        .store
        .act(StoreAction::Install("firefox".into()))
        .is_empty());
    // a catalogue that offers it: the requirement is named and opens its page
    let text = format!(
        "{}\n{}",
        include_str!("fixtures/sample-catalog.toml"),
        component(LINUX, "linux", "Linux programs", here(), "")
    );
    let loaded = LoadedCatalog {
        catalog: Catalog::parse(&text).expect("catalogue parses"),
        verified: true,
        signer: Some("test-key".into()),
        dir: Some("/cache".into()),
    };
    let mut s = page(store(loaded, Some(none())), "firefox");
    assert!(shows(&mut s, "Linux programs"));
    let cmds = s.click(&StoreAction::Open(LINUX.into()));
    assert!(cmds.is_empty());
    // not installed: Firefox does not start; installed (the service says so): it does
    assert!(s
        .store
        .act(StoreAction::Install("firefox".into()))
        .is_empty());
    s.store.event(StoreEvent::Runtime(Some(area(
        "26.04-20261201",
        false,
        false,
    ))));
    let cmds = s.store.act(StoreAction::Install("firefox".into()));
    assert!(matches!(cmds.as_slice(), [Command::Install { app, .. }] if app == "firefox"));
}

/// `ultar-store --component-check` (OFFEN-PLAN 2.21a): the window's own way, said in lines.
#[test]
fn the_device_check_says_what_is_offered_and_whether_it_was_installed() {
    let check = |be: &ScriptedBackend, entry: Option<&str>| {
        let mut lines = Vec::new();
        let fine = ultar_store::component::check::run(be, entry, &mut |line| lines.push(line));
        (fine, lines)
    };
    let be = ScriptedBackend::with_catalog(Ok(offered()));
    be.set_runtime(Some(none()));
    let (fine, lines) = check(&be, None);
    assert!(fine);
    assert_eq!(lines[0], "BEREICH: keiner windows=0 android=0");
    let linux = "BAUSTEIN foreign.linux-programs: angeboten, 26.04-20261201, 700 MiB";
    assert_eq!((lines.len(), lines[1].as_str()), (4, linux));

    // the service refuses: named, and nothing counts as installed
    let declined = StoreError::Backend(BackendError::Component(ComponentError::Declined));
    be.installs(LINUX, Err(declined.clone()));
    let (fine, lines) = check(&be, Some(LINUX));
    let end = format!("EINBAU {LINUX}: {}", declined.message_key());
    assert!(!fine && lines.last() == Some(&end), "{lines:?}");
    let (fine, lines) = check(&be, Some("foreign.unknown"));
    assert!(!fine && lines.last().unwrap().contains("nicht begonnen"));

    // done and confirmed by the service's own state
    be.installs(LINUX, Ok(()));
    be.set_runtime_after_install(area("26.04-20261201", false, false));
    let (fine, lines) = check(&be, Some(LINUX));
    let end = format!("EINBAU {LINUX}: OK");
    assert!(fine && lines.last() == Some(&end), "{lines:?}");
    assert!(lines.contains(&"BEREICH: 26.04-20261201 windows=0 android=0".to_owned()));

    // a server without components, and one that does not answer
    let (fine, lines) = check(&ScriptedBackend::with_catalog(Ok(catalog(&[]))), None);
    assert!(!fine && lines.last().unwrap().starts_with("BAUSTEINE: "));
    let (fine, lines) = check(&ScriptedBackend::empty(), None);
    assert!(!fine && lines.iter().any(|l| l.starts_with("KATALOG: store.error.")));
}
