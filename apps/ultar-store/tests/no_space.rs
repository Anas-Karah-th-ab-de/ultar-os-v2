//! The "not enough space" surface with what the launcher really lists (OFFEN-PLAN 2.6):
//! its lines replace the board's placeholders, an empty list offers the way to Settings ›
//! Storage instead of a button that frees nothing, and the launcher's part of an
//! installation shows its percent.

mod common;

use common::{no_space_store, Scene};
use ultar_store::action::{Command, StoreAction, StoreEvent};
use ultar_store::error::{BackendError, StoreError};
use ultar_store::state::{FreeEntry, OpState};
use ultar_ui::Lang;

fn scene(lang: Lang) -> Scene {
    let mut s = Scene::new(no_space_store(), lang, common::dark(), common::WIDE);
    s.render();
    s
}

fn shows(s: &mut Scene, part: &str) -> bool {
    s.a11y_texts().iter().any(|t| t.contains(part))
}

fn bound(s: &Scene, id: &str) -> bool {
    s.hits.ids().contains(&id)
}

#[test]
fn the_launchers_error_opens_the_surface_and_asks_what_can_be_freed() {
    let mut s = Scene::ready(Lang::En, common::dark(), true);
    s.store.act(StoreAction::Open("media".into()));
    s.store.act(StoreAction::Install("media".into()));
    // what the backend makes of the launcher's error 15: no numbers come with it
    let cmds = s.answer(StoreEvent::OperationDone {
        app: "media".into(),
        result: Err(StoreError::Backend(BackendError::NoSpace {
            required: None,
            available: None,
        })),
    });
    let needs = s.store.entry("media").and_then(|e| e.size_installed);
    assert_eq!(
        cmds,
        [Command::FreeItems {
            for_app: Some("media".into()),
            needs,
        }]
    );
    assert!(shows(&mut s, "Not enough space to install"));
    assert!(shows(&mut s, "What can be freed"));
}

#[test]
fn the_launchers_lines_replace_the_placeholders_in_every_language() {
    let lines = [
        (
            "Leftovers of unfinished installations",
            "Old updates",
            "Only leftovers",
        ),
        (
            "بقايا تثبيتات لم تكتمل",
            "تحديثات قديمة",
            "تُزال بقايا التثبيتات فقط",
        ),
        (
            "Reste nicht beendeter Installationen",
            "Alte Aktualisierungen",
            "Entfernt werden nur Reste",
        ),
    ];
    for (lang, (staging, old, note)) in [Lang::En, Lang::Ar, Lang::De].into_iter().zip(lines) {
        let mut s = scene(lang);
        let listed = vec![
            FreeEntry {
                id: "staging".into(),
                size: Some(700),
                selected: true,
            },
            FreeEntry {
                id: "old-updates".into(),
                size: None,
                selected: true,
            },
        ];
        let _ = s.answer(StoreEvent::FreeItems(listed, Some(900_000), Some(100_000)));
        assert_eq!(s.store.free.entries.len(), 2, "the placeholders are gone");
        for text in [staging, old, note] {
            assert!(shows(&mut s, text), "{text} in {lang:?}");
        }
        assert!(bound(&s, "store.free.go") && bound(&s, "store.free.item"));
        // exactly the chosen lines are asked for; "old updates" starts off, like the board
        let go = |ids: &[&str]| Command::Free {
            ids: ids.iter().map(|id| (*id).to_string()).collect(),
            resume: Some("media".into()),
        };
        assert_eq!(s.click(&StoreAction::FreeGo), [go(&["staging"])]);
        let _ = s.click(&StoreAction::FreeItem("old-updates".into()));
        let both = go(&["staging", "old-updates"]);
        assert_eq!(s.click(&StoreAction::FreeGo), [both]);
    }
}

/// OFFEN-PLAN 2.6a: a catalogue that names only what the package weighs knows the least, and the
/// surface says no more than that.
#[test]
fn a_need_that_is_only_the_least_says_so() {
    let least = ["at least", "على الأقل", "mindestens"];
    for (lang, least) in [Lang::En, Lang::Ar, Lang::De].into_iter().zip(least) {
        for (installed, said) in [(None, true), (Some(9_000_000), false)] {
            let mut s = Scene::ready(lang, common::dark(), true);
            let apps = &mut s.store.catalog.data.as_mut().expect("a catalogue").apps;
            let media = apps.iter_mut().find(|a| a.id == "media").expect("media");
            media.size_download = Some(4_000_000);
            media.size_installed = installed;
            s.store.act(StoreAction::Install("media".into()));
            let short = |required| BackendError::NoSpace {
                required,
                available: Some(50_000_000),
            };
            let refused = |required| StoreEvent::OperationDone {
                app: "media".into(),
                result: Err(StoreError::Backend(short(required))),
            };
            let _ = s.answer(refused(Some(71_000_000)));
            assert_eq!(shows(&mut s, least), said, "{lang:?} {installed:?}");
            // without a number there is nothing to be the least of
            let _ = s.answer(refused(None));
            assert!(!shows(&mut s, least), "{lang:?}");
        }
    }
}

#[test]
fn an_empty_list_offers_the_storage_settings_and_no_free_button() {
    let texts = [
        "nothing the system can free by itself",
        "لا يوجد ما يستطيع النظام تحريره بنفسه",
        "Das System kann von sich aus nichts freigeben",
    ];
    for (lang, text) in [Lang::En, Lang::Ar, Lang::De].into_iter().zip(texts) {
        let mut s = scene(lang);
        let _ = s.answer(StoreEvent::FreeItems(Vec::new(), None, Some(100_000)));
        assert!(shows(&mut s, text), "{lang:?}");
        assert!(!bound(&s, "store.free.go") && !bound(&s, "store.free.item"));
        assert!(bound(&s, "store.free.cancel"));
        assert_eq!(s.click(&StoreAction::OpenStorage), [Command::OpenStorage]);
        // cancel still ends the blocked installation and frees nothing
        let cmds = s.click(&StoreAction::FreeCancel);
        assert!(matches!(&cmds[0], Command::CancelOp { .. }));
        assert!(s.store.operation.is_none());
    }
}

#[test]
fn the_launchers_part_of_an_installation_shows_its_percent() {
    let mut s = Scene::ready(Lang::En, common::dark(), true);
    s.store.act(StoreAction::Open("media".into()));
    s.store.act(StoreAction::Install("media".into()));
    s.rebuild();
    let step = |percent| StoreEvent::Progress {
        app: "media".into(),
        percent,
    };
    // the download ended, its number was taken back; the launcher's own follows
    let _ = s.answer(step(None));
    assert!(!shows(&mut s, "%"));
    let _ = s.answer(step(Some(0.5)));
    let state = s.store.operation.as_ref().and_then(|o| o.state("media"));
    assert_eq!(state, Some(&OpState::Running(Some(0.5))));
    assert!(shows(&mut s, "50%"));
    let _ = s.answer(step(Some(1.0)));
    assert!(shows(&mut s, "100%"));
}
