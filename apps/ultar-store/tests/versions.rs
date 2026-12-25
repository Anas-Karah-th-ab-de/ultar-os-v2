//! Versions and going back (board *StoreVersions*, OFFEN-PLAN 2.13): one test per new click
//! of docs/referenz/CLICKS.md (`store.rollback`, `store.rollback.confirm`, `store.rollback.cancel`)
//! through the real widget tree, the scripted launcher's answers, and the real backend
//! against a launcher over a real bus under the **shipped** policy (with a counter-check:
//! without the two rules of the Store the launcher is never asked).

mod common;

use common::Scene;
use ultar_store::action::{Command, StoreAction, StoreEvent};
use ultar_store::backend::{Backend, ScriptedBackend};
use ultar_store::state::{Area, InstalledApp, OpKind};
use ultar_store::versions::{AppHistory, HistoryLine, VersionEvent};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

/// The history of the board: 1.3.0, then 1.4.1, then 1.4.2; 1.4.1 is kept.
fn board_history() -> AppHistory {
    let line = |at, event, version: &str| HistoryLine {
        at,
        event,
        version: version.into(),
    };
    AppHistory {
        app: "media".into(),
        lines: vec![
            line(1_793_000_000, VersionEvent::Installed, "1.3.0"),
            line(1_795_000_000, VersionEvent::Updated, "1.4.1"),
            line(1_797_700_000, VersionEvent::Updated, "1.4.2"),
        ],
        rollback: Some("1.4.1".into()),
    }
}

fn media_installed(version: &str) -> InstalledApp {
    InstalledApp {
        id: "media".into(),
        version: version.into(),
        size: Some(38 << 20),
        last_used_ms: None,
    }
}

/// The accessible texts on screen, without the direction marks around inserted values.
fn shown(s: &mut Scene) -> String {
    s.a11y_texts()
        .join("\n")
        .replace(['\u{2068}', '\u{2069}'], "")
}

/// Runs the commands through the scripted launcher and feeds its answers back (what the
/// window's worker does), until nothing is left.
fn run(s: &mut Scene, backend: &ScriptedBackend, mut cmds: Vec<Command>) {
    while let Some(cmd) = cmds.pop() {
        let mut events = Vec::new();
        backend.run(cmd, &mut |e| events.push(e));
        for e in events {
            cmds.extend(s.answer(e));
        }
    }
}

/// The app page of Media (installed 1.4.2) after the launcher named its versions.
fn page(lang: Lang, wide: bool) -> (Scene, ScriptedBackend) {
    let backend = ScriptedBackend::empty();
    backend.set_installed(vec![media_installed("1.4.2")]);
    backend.set_history(board_history());
    let mut store = common::ready_store();
    store.installed.push(media_installed("1.4.2"));
    store.act(StoreAction::Area(Area::Installed));
    let size = if wide { common::WIDE } else { common::COMPACT };
    let mut s = Scene::new(store, lang, ThemeKind::Light, size);
    let cmds = s.store.act(StoreAction::Open("media".into()));
    assert_eq!(
        cmds,
        vec![Command::History("media".into())],
        "an installed app asks"
    );
    s.rebuild();
    run(&mut s, &backend, cmds);
    (s, backend)
}

#[test]
fn the_page_of_an_installed_app_shows_its_versions_newest_first() {
    for (lang, wide) in [(Lang::En, true), (Lang::Ar, true), (Lang::Ar, false)] {
        let (mut s, _) = page(lang, wide);
        let texts = shown(&mut s);
        let p142 = texts.find("1.4.2").expect("installed version");
        let p141 = texts.find("1.4.1").expect("kept version");
        let p130 = texts.find("1.3.0").expect("old version");
        assert!(p142 < p141 && p141 < p130, "newest first:\n{texts}");
        // exactly one way back, to the kept version
        let backs = s.hits.nodes_for_id("store.rollback");
        assert_eq!(backs.len(), 1, "{lang:?} wide={wide}");
    }
    // counter-check: a page whose app is not installed asks nothing and shows no card
    let mut store = common::ready_store();
    assert!(store.act(StoreAction::Open("media".into())).is_empty());
    let s = Scene::new(store, Lang::En, ThemeKind::Light, common::WIDE);
    assert!(s.hits.nodes_for_id("store.rollback").is_empty());
}

/// The question before going back says that the app is updated again only when a version newer than
/// the one left comes. Before 25.12.2026 the Store offered the version left again at once, and
/// automatic updates installed it the next night.
/// VM, 25.12.2026: "Details in Store" (`store://app/<id>`) opens the page before the first list of
/// the installed apps is there; its versions were never asked for then.
#[test]
fn a_page_opened_from_outside_shows_its_versions_too() {
    let backend = ScriptedBackend::empty();
    backend.set_installed(vec![media_installed("1.4.2")]);
    backend.set_history(board_history());
    let store = common::ready_store();
    let mut s = Scene::new(store, Lang::En, ThemeKind::Light, common::WIDE);
    let cmds = s.store.act(StoreAction::Open("media".into()));
    assert!(
        cmds.is_empty(),
        "nothing is known to be installed yet: {cmds:?}"
    );
    run(&mut s, &backend, vec![Command::ReloadInstalled]);
    assert!(shown(&mut s).contains("Version 1.4.1"), "{}", shown(&mut s));
    // known by now: the next list asks nothing again
    let again = StoreEvent::Installed(vec![media_installed("1.4.2")]);
    assert!(s.answer(again).is_empty());
}

#[test]
fn what_the_person_went_back_from_is_not_offered_again() {
    let mut history = board_history();
    assert_eq!(history.held(), None, "updated last");
    history.lines.push(HistoryLine {
        at: 1_797_800_000,
        event: VersionEvent::RolledBack,
        version: "1.4.1".into(),
    });
    assert_eq!(history.held(), Some("1.4.2"));
    let backend = ScriptedBackend::empty();
    backend.set_installed(vec![media_installed("1.4.1")]);
    backend.set_history(history);
    for (offered, update) in [("1.4.2", false), ("1.4.3", true)] {
        let mut store = common::ready_store();
        let catalog = store.catalog.data.as_mut().unwrap();
        let media = catalog.apps.iter_mut().find(|a| a.id == "media").unwrap();
        media.version = Some(offered.into());
        store.installed.push(media_installed("1.4.1"));
        assert!(store.update_available("media"), "newer than the installed");
        backend.run(Command::ReloadInstalled, &mut |e| {
            let _ = store.event(e);
        });
        assert_eq!(store.update_available("media"), update, "{offered}");
    }
}

#[test]
fn store_rollback_asks_first_and_nothing_changes_yet() {
    let (mut s, backend) = page(Lang::En, true);
    let cmds = s.click(&StoreAction::Rollback("media".into()));
    assert!(cmds.is_empty(), "nothing is sent before the answer");
    assert_eq!(s.store.page.rollback.as_deref(), Some("media"));
    s.rebuild();
    let texts = shown(&mut s);
    assert!(
        texts.contains("Go back to") && texts.contains("1.4.1?"),
        "{texts}"
    );
    assert!(texts.contains("Your data and settings stay"), "{texts}");
    assert!(!backend.seen().contains(&Command::Rollback("media".into())));
}

#[test]
fn store_rollback_cancel_closes_the_question() {
    let (mut s, backend) = page(Lang::Ar, true);
    s.click(&StoreAction::Rollback("media".into()));
    s.rebuild();
    let cmds = s.click(&StoreAction::RollbackCancelled);
    assert!(cmds.is_empty());
    assert!(s.store.page.rollback.is_none());
    s.rebuild();
    assert!(
        s.hits.node_for(&StoreAction::RollbackCancelled).is_none(),
        "dialog closed"
    );
    assert!(!backend
        .seen()
        .iter()
        .any(|c| matches!(c, Command::Rollback(_))));
}

#[test]
fn store_rollback_confirm_goes_back_and_the_page_shows_it() {
    let (mut s, backend) = page(Lang::En, true);
    s.click(&StoreAction::Rollback("media".into()));
    s.rebuild();
    let cmds = s.click(&StoreAction::RollbackConfirmed("media".into()));
    assert_eq!(cmds, vec![Command::Rollback("media".into())]);
    assert_eq!(
        s.store.operation.as_ref().map(|o| o.kind),
        Some(OpKind::Rollback)
    );
    s.rebuild();
    run(&mut s, &backend, cmds);
    // the launcher went back: installed list and history read again
    assert_eq!(s.store.installed_app("media").unwrap().version, "1.4.1");
    assert!(s.store.operation.is_none());
    assert!(backend.seen().contains(&Command::ReloadInstalled));
    assert!(
        s.hits.nodes_for_id("store.rollback").is_empty(),
        "nothing kept any more"
    );
    let texts = shown(&mut s);
    assert!(
        texts.contains("1.4.2") && texts.contains("Not kept"),
        "{texts}"
    );
}

#[test]
fn a_refused_way_back_is_said_and_changes_nothing() {
    let (mut s, backend) = page(Lang::En, true);
    backend.installs(
        "media",
        Err(ultar_store::error::StoreError::Backend(
            ultar_store::error::BackendError::Declined,
        )),
    );
    s.click(&StoreAction::Rollback("media".into()));
    s.rebuild();
    let cmds = s.click(&StoreAction::RollbackConfirmed("media".into()));
    run(&mut s, &backend, cmds);
    assert_eq!(s.store.installed_app("media").unwrap().version, "1.4.2");
    assert!(s.store.last_error.is_some(), "the reason is shown");
    // a confirmation without the question (or for another app) does nothing
    let mut store = s.store.clone();
    assert!(store
        .act(StoreAction::RollbackConfirmed("media".into()))
        .is_empty());
}

#[test]
fn an_answer_for_another_page_is_not_shown() {
    let (mut s, _) = page(Lang::En, true);
    let mut other = board_history();
    other.app = "km-office".into();
    s.answer(StoreEvent::History(other));
    assert_eq!(s.store.page.history.as_ref().unwrap().app, "media");
}

#[cfg(feature = "bus")]
mod over_the_bus {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;
    use ultar_bus::messages::launcher::{
        AppStatus, History, HistoryEntry, HistoryKind, HistoryReply, InstanceState, List,
        ListReply, Rollback, RollbackReply, Start, StartReply,
    };
    use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, Identity, Policy, TokenIdentity};
    use ultar_store::backend::SystemBackend;
    use ultar_store::error::SourceError;
    use ultar_store::source::{CatalogSource, LoadedCatalog, PackageWatch};

    struct NoSource;
    impl CatalogSource for NoSource {
        fn name(&self) -> String {
            "none".into()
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

    fn shipped() -> String {
        std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../rootfs/etc/ultar/bus-policy.toml"),
        )
        .unwrap()
    }

    /// A bus with `policy`, a launcher double that answers by the contract of
    /// `launcher_history.rs`, and the Store's real backend.
    fn world(tag: &str, policy: &str) -> (Broker, SystemBackend) {
        let dir = std::env::temp_dir().join(format!("store-versions-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bus-policy.toml");
        std::fs::write(&file, policy).unwrap();
        let path = dir.join("bus.sock");
        let mut auth = TokenIdentity::new();
        for name in ["app.store", "system.launcher"] {
            auth = auth.with_token(name, Identity::new(name).unwrap());
        }
        let broker = Broker::builder(Policy::load(&file).unwrap())
            .listen(&path, Arc::new(auth))
            .start()
            .unwrap();
        let connect = |name: &str| {
            let options = ClientOptions {
                token: Some(name.to_owned()),
                ..ClientOptions::named(name)
            };
            Client::connect(&path, options).unwrap()
        };
        serve(connect("system.launcher"));
        let backend = SystemBackend::with_client(Arc::new(NoSource), connect("app.store"));
        (broker, backend)
    }

    /// What the launcher double knows of an app: two versions, and with the coder the way back.
    fn history(app: &str) -> HistoryReply {
        let entry = |at, kind, version: &str| HistoryEntry {
            at,
            kind,
            version: version.into(),
        };
        let mut entries = vec![
            entry(1, HistoryKind::Installed, "1.0.0"),
            entry(2, HistoryKind::Updated, "1.1.0"),
        ];
        // the person went back with the coder
        let back = entry(3, HistoryKind::RolledBack, "1.0.0");
        entries.extend((app == "coder").then_some(back));
        HistoryReply {
            entries,
            rollback: (app == "media").then(|| "1.0.0".into()),
        }
    }

    /// The launcher double: answers `history` and `rollback` by the contract of
    /// `launcher_history.rs` (Media keeps 1.0.0 to go back to).
    fn serve(launcher: Client) {
        let endpoint = launcher.register("launcher").unwrap();
        std::thread::spawn(move || {
            let _keep = launcher;
            endpoint.run(|request| match request.method() {
                "history" => {
                    let _ = request.respond::<History>(|h| Ok(history(&h.app)));
                }
                "list" => {
                    let app = |app: &str| AppStatus {
                        app: app.into(),
                        uid: 20_000,
                        profile: "app.standard".into(),
                        version: "1.0.0".into(),
                        instances: Vec::new(),
                        size_bytes: None,
                    };
                    let apps = vec![app("coder"), app("media")];
                    let _ = request.respond::<List>(|_| Ok(ListReply { apps }));
                }
                "rollback" => {
                    let _ = request.respond::<Rollback>(|r| {
                        Ok(RollbackReply {
                            app: r.app,
                            version: "1.0.0".into(),
                        })
                    });
                }
                // takes a start only with the compositor's token for the person's click
                "start" => {
                    let _ = request.respond::<Start>(|s| match s.activation_token {
                        Some(_) => Ok(StartReply {
                            state: InstanceState::Running,
                            pid: 7,
                            already: false,
                            opened: s.uri.is_some(),
                        }),
                        None => Err(ErrorCode::PermissionDenied),
                    });
                }
                _ => {
                    let _ = request.fail(ErrorCode::UnknownMethod);
                }
            });
        });
    }

    fn events(backend: &SystemBackend, cmd: Command) -> Vec<StoreEvent> {
        let mut out = Vec::new();
        backend.run(cmd, &mut |e| out.push(e));
        out
    }

    #[test]
    fn the_store_reads_the_versions_and_goes_back_under_the_shipped_policy() {
        let (_broker, backend) = world("shipped", &shipped());
        let got = events(&backend, Command::History("media".into()));
        let [StoreEvent::History(h)] = got.as_slice() else {
            panic!("{got:?}")
        };
        assert_eq!(h.app, "media");
        assert_eq!(h.rollback.as_deref(), Some("1.0.0"));
        assert_eq!(h.lines.len(), 2);
        assert_eq!(h.lines[1].event, VersionEvent::Updated);
        let got = events(&backend, Command::Rollback("media".into()));
        assert!(
            matches!(got.as_slice(), [StoreEvent::OperationDone { app, result: Ok(()) }] if app == "media"),
            "{got:?}"
        );
    }

    #[test]
    fn the_store_asks_which_version_the_person_left() {
        let (_broker, backend) = world("held", &shipped());
        let got = events(&backend, Command::ReloadInstalled);
        let held = got.iter().find_map(|e| match e {
            StoreEvent::Held(held) => Some(held.clone()),
            _ => None,
        });
        let left = [("coder".to_owned(), "1.1.0".to_owned())];
        assert_eq!(held, Some(left.into_iter().collect()), "{got:?}");
    }

    /// "Open" and "Free up space" carry the token of the click, each its own: the app opened
    /// comes up with the keyboard (before, both came without and the window stayed inactive).
    #[test]
    fn what_the_store_opens_carries_the_token_of_the_click() {
        let (_broker, backend) = world("token", &shipped());
        let slot = backend.token_slot();
        for cmd in [Command::Launch("media".into()), Command::OpenStorage] {
            slot.store(9, std::sync::atomic::Ordering::Relaxed);
            let first = events(&backend, cmd.clone());
            assert!(!first.iter().any(refused), "{cmd:?}: {first:?}");
            let again = events(&backend, cmd);
            assert!(again.iter().any(refused), "one click, one token: {again:?}");
        }
    }

    fn refused(event: &StoreEvent) -> bool {
        matches!(event, StoreEvent::OperationDone { result: Err(_), .. })
    }

    #[test]
    fn without_its_rules_the_store_never_reaches_the_launcher() {
        let policy = shipped().replace("\"launcher.history\", \"launcher.rollback\",", "");
        assert_ne!(
            policy,
            shipped(),
            "the shipped policy names both calls for the Store"
        );
        let (_broker, backend) = world("refused", &policy);
        let got = events(&backend, Command::History("media".into()));
        let [StoreEvent::History(h)] = got.as_slice() else {
            panic!("{got:?}")
        };
        assert!(
            h.lines.is_empty() && h.rollback.is_none(),
            "no versions, no way back"
        );
        let got = events(&backend, Command::Rollback("media".into()));
        assert!(
            matches!(
                got.as_slice(),
                [StoreEvent::OperationDone { result: Err(_), .. }]
            ),
            "{got:?}"
        );
    }
}
