//! The lock screen names the apps whose notifications wait by their catalog name and icon
//! (UI-UMBAU B6, S14, rule R5): never the raw application id, a neutral "App" for one
//! nothing names.

mod common;

use common::*;
use ultar_desktop::lock::{self, LockState};
use ultar_desktop::model::time::LocalTime;
use ultar_desktop::view::Look;
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

fn lock_texts(lang: Lang, notes: Vec<(String, usize)>) -> Vec<String> {
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let mut s = LockState {
        notes,
        ..LockState::default()
    };
    s.locked();
    let t = LocalTime::at(BOARD_MS, 0);
    let mut v = lock::view::build(
        &s,
        (BOARD_MS, t),
        Look::new(lang, ThemeKind::Dark),
        SCREEN,
        &tr,
    )
    .unwrap()
    .unwrap();
    v.ui.a11y_tree()
        .iter()
        .filter_map(|n| n.name.as_ref())
        .map(|l| l.resolve(&tr).into_owned())
        .collect()
}

#[test]
fn waiting_notifications_show_the_app_name_never_its_id() {
    for lang in [Lang::Ar, Lang::En] {
        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        let notes = vec![
            ("org.ultar.phone".to_owned(), 1),
            ("com.example.unknown".to_owned(), 2),
        ];
        let texts = lock_texts(lang, notes);
        assert!(
            texts
                .iter()
                .all(|t| !t.contains("org.ultar") && !t.contains("com.example")),
            "{lang:?}: an application id is visible: {texts:?}"
        );
        assert!(
            texts.contains(&tr.t("desk.app.phone").into_owned()),
            "{texts:?}"
        );
        assert!(
            texts.contains(&tr.t("desk.app.unknown").into_owned()),
            "{texts:?}"
        );
    }
}
