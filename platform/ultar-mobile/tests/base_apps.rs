//! Every app the phone edition installs (`tools/vm/system-apps.sh`, `SYSTEM_APPS`; the launcher lists
//! them as `launcher.list` does) is on the home screen – in the grid's pages or the dock –
//! under its name in the language, never its id, and starts with a tap: the start asks the
//! launcher for an id it knows. The voice button belongs to the assistant, which is no package
//! of the launcher: it is offered only while the launcher lists the assistant.

mod common;

use common::*;
use ultar_mobile::click::Click;
use ultar_mobile::model::apps::ASSISTANT;
use ultar_mobile::program::bus_map::{apps_from, launcher_id};
use ultar_mobile::Effect;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

/// The launcher ids of the apps the phone image installs (`SYSTEM_APPS="id:binary:args|…"`, and
/// for the phone edition `SYSTEM_APPS="$SYSTEM_APPS|…"`: the small office apps doc and sheet).
fn vmware_apps() -> Vec<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/vm/system-apps.sh");
    let script = std::fs::read_to_string(path).unwrap();
    let list = script
        .lines()
        .find_map(|l| l.trim_start().strip_prefix("SYSTEM_APPS=\""))
        .expect("SYSTEM_APPS= in system-apps.sh");
    let phone = script
        .lines()
        .find_map(|l| {
            l.split_once("SYSTEM_APPS=\"$SYSTEM_APPS|")
                .map(|(_, rest)| rest)
        })
        .expect("the phone's apps in system-apps.sh");
    list.split('|')
        .chain(phone.split('|'))
        .filter_map(|entry| entry.split(':').next())
        .map(str::to_owned)
        .collect()
}

/// The phone after the launcher answered with `listed`.
fn phone(lang: Lang, listed: &[String]) -> ultar_mobile::MobileApp {
    let mut m = sample(false);
    m.launcher.apps = apps_from(listed);
    app(lang, ThemeKind::Dark, m)
}

#[test]
fn every_app_of_the_image_is_named_in_the_language_and_starts_with_a_tap() {
    let listed = vmware_apps();
    assert_eq!(listed.len(), 17);
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = ultar_mobile::i18n::translator(lang).unwrap();
        let mut a = phone(lang, &listed);
        let apps = a.model.launcher.apps.clone();
        assert_eq!(apps.len(), listed.len(), "every listed app is shown");
        let mut started = Vec::new();
        let pages = a.model.page_count(ultar_mobile::view::per_page(PHONE.h));
        for page in 0..pages {
            if pages > 1 {
                tap(&mut a, &Click::Page(page));
            }
            for app in &apps {
                let click = Click::App(app.id.clone());
                if started.contains(&app.id) || a.built().node(&click).is_none() {
                    continue;
                }
                let key = app.key.as_deref().unwrap_or_else(|| {
                    panic!("{}: named by its id ({})", app.id, app.name);
                });
                let name = tr.t(key);
                assert!(name != key && !name.is_empty(), "{lang:?}: {key}");
                assert_eq!(tap(&mut a, &click), vec![Effect::Launch(app.id.clone())]);
                let id = launcher_id(&app.id).to_owned();
                assert!(listed.contains(&id), "{}: the launcher has no {id}", app.id);
                started.push(app.id.clone());
            }
        }
        started.sort();
        let mut all: Vec<String> = apps.iter().map(|a| a.id.clone()).collect();
        all.sort();
        assert_eq!(started, all, "{lang:?}: every app reached with a tap");
    }
}

#[test]
fn the_voice_button_is_there_only_while_the_launcher_lists_the_assistant() {
    let mut listed = vmware_apps();
    let mut a = phone(Lang::Ar, &listed);
    assert!(a.model.app(ASSISTANT).is_none());
    assert!(
        a.built().node(&Click::Voice).is_none(),
        "a voice button without the assistant asks the launcher for nothing it has"
    );
    // the search beside it still opens
    tap(&mut a, &Click::Search);
    assert_eq!(a.model.screen, ultar_mobile::Screen::Search);
    listed.push("assistant".into());
    let mut a = phone(Lang::Ar, &listed);
    assert_eq!(tap(&mut a, &Click::Voice), vec![Effect::Voice]);
}
