//! How a person knows an installed app (`launcher.about`, seen on G1 on 26.12.2026): an app of
//! the system image is "part of the system" with the person's data behind it, not the few bytes
//! of the note in its program folder, and one the catalogue does not carry has its name, not its
//! id. A launcher of an earlier version has no such call: the list shows what it showed before.

mod common;

use common::{Scene, COMPACT, WIDE};
use ultar_store::action::{StoreAction, StoreEvent};
use ultar_store::state::{About, Area, InstalledApp, InstalledSize, Store};
use ultar_ui::{Lang, Size};

/// What G1 had in its program folders: a note of 42 bytes.
const NOTE: u64 = 42;

fn installed(id: &str, name: Option<(&str, bool, Option<u64>)>) -> InstalledApp {
    let about = name.map(|(name, in_system, data)| About {
        name: name.into(),
        in_system,
        data,
    });
    let own = about.as_ref().and_then(|a| a.data).unwrap_or_default();
    InstalledApp {
        id: id.into(),
        version: "0.9.10".into(),
        size: Some(NOTE + own),
        about,
    }
}

/// Media is in the catalogue, the other two are not.
fn store(tells: bool) -> Store {
    let mut s = common::ready_store();
    let known = |name, data| tells.then_some((name, true, data));
    s.event(StoreEvent::Installed(vec![
        installed("backup", known("Datensicherung", Some(2 << 20))),
        installed("manual", known("Handbuch", None)),
        installed("media", known("Medien", Some(0))),
    ]));
    s
}

/// The read-out texts of `scene` without the marks around their values.
fn texts(scene: &mut Scene) -> Vec<String> {
    let plain = |t: String| t.replace(['\u{2068}', '\u{2069}'], "");
    scene.a11y_texts().into_iter().map(plain).collect()
}

fn shown(store: Store, size: Size) -> Vec<String> {
    texts(&mut Scene::new(store, Lang::De, common::dark(), size))
}

fn has(texts: &[String], want: &str) -> bool {
    texts.iter().any(|t| t.contains(want))
}

#[test]
fn the_list_names_the_apps_and_calls_what_is_part_of_the_system_that() {
    for size in [WIDE, COMPACT] {
        let mut s = store(true);
        s.act(StoreAction::Area(Area::Installed));
        let lines = shown(s, size);
        assert!(has(&lines, "Datensicherung"), "{lines:?}");
        assert!(
            has(&lines, "Teil des Systems · deine Daten: 2,0 MB"),
            "{lines:?}"
        );
        // not measured is the dash, nothing is nothing
        assert!(has(&lines, "Handbuch"), "{lines:?}");
        assert!(
            has(&lines, "Teil des Systems · deine Daten: —"),
            "{lines:?}"
        );
        assert!(
            has(&lines, "Teil des Systems · deine Daten: 0 B"),
            "{lines:?}"
        );
        let bare = |t: &String| t.contains("42 B") || t.contains("backup") || t.contains("manual");
        assert!(!lines.iter().any(bare), "{lines:?}");
    }
}

#[test]
fn the_page_of_an_app_says_the_same() {
    for size in [WIDE, COMPACT] {
        // one the catalogue carries: the cell "Size" of the row
        let mut s = store(true);
        s.act(StoreAction::Open("media".into()));
        let page = shown(s, size);
        assert!(has(&page, "Teil des Systems"), "{page:?}");
        assert!(has(&page, "deine Daten: 0 B"), "{page:?}");
        assert!(!has(&page, "42 B"), "{page:?}");
        // … and one it does not: its name, its version and what it takes
        let mut s = store(true);
        s.act(StoreAction::Open("backup".into()));
        let page = shown(s, size);
        for want in [
            "Datensicherung",
            "Installierte Version: 0.9.10",
            "Teil des Systems · deine Daten: 2,0 MB",
        ] {
            assert!(has(&page, want), "{want}: {page:?}");
        }
    }
}

#[test]
fn a_program_of_its_own_keeps_its_measured_size() {
    let mut s = common::ready_store();
    let mut app = installed("media", Some(("Medien", false, Some(8))));
    app.size = Some(5 << 20);
    s.event(StoreEvent::Installed(vec![app]));
    assert_eq!(
        s.installed_size("media"),
        Some(InstalledSize::Measured(5 << 20))
    );
    s.act(StoreAction::Area(Area::Installed));
    let lines = shown(s, WIDE);
    assert!(
        has(&lines, "Größe: 5,0 MB (gemessen, mit deinen Daten)"),
        "{lines:?}"
    );
}

#[test]
fn an_older_launcher_leaves_a_readable_id_and_the_measured_size() {
    let mut s = store(false);
    assert_eq!(
        s.installed_size("backup"),
        Some(InstalledSize::Measured(NOTE))
    );
    s.act(StoreAction::Area(Area::Installed));
    let lines = shown(s, WIDE);
    assert!(has(&lines, "Backup") && has(&lines, "Manual"), "{lines:?}");
    assert!(has(&lines, "Größe: 42 B"), "{lines:?}");
}
