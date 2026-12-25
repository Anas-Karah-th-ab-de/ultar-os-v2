//! Changes made on a page reach their service and take effect in the window: the language of
//! Region & language (German, a language pack), Download and Install of Updates; without the
//! settings service a page says why and a change made then is reported, not shown as stored.

mod common;
mod groups_world;

use common::*;
use groups_world::*;
// the wide window of the groups world, not the one of the click tests in `common`
use groups_world::wide;
use ultar_bus::messages::settings::{ItemKind, SettingValue};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::index_of;
use ultar_settings::service::fake::Shared;
use ultar_ui::event::Key;

/// The language row of Region & language as settingsd lists it: Arabic, English and German
/// (German is a language pack), `current` stored.
fn languages(world: &Shared, current: &str) {
    let mut w = world.borrow_mut();
    let panels = w.panels.as_mut().expect("panels");
    let region = panels
        .iter_mut()
        .find(|p| p.id == "region")
        .expect("region panel");
    let choices = ["ar", "en", "de"]
        .iter()
        .map(|c| ultar_bus::messages::settings::ChoiceInfo {
            id: (*c).into(),
            label: ultar_bus::Text::key(&format!("settings.region.language.choice.{c}")),
        })
        .collect();
    region.items = vec![row(
        "region.language",
        ItemKind::Choice { choices },
        SettingValue::Text(current.into()),
    )];
}

/// The choice the language row shows.
fn shown_language(app: &ultar_settings::App) -> usize {
    match app.ui.widget(node(app, Act::PanelItem(0))) {
        Some(ultar_ui::widgets::Widget::Select(s)) => s.selected,
        other => panic!("the language row is a choice: {other:?}"),
    }
}

/// Region & language: the language chosen on its page goes to settingsd, and the window speaks
/// it at once – texts and reading direction – without leaving the page. Opened again (a new
/// start of the app), the page shows what settingsd keeps (that it survives a restart of the
/// service is settingsd's own test, `tests/service.rs`).
#[test]
fn the_window_speaks_the_language_chosen_on_the_region_page() {
    let world = world();
    languages(&world, "ar");
    let mut app = wide(&world, Lang::Ar, "region");
    assert_eq!(shown_language(&app), 0, "Arabic stored");
    assert!(app.ui.env().lang.is_rtl());
    let language = node(&app, Act::PanelItem(0));
    click(&mut app, language);
    key(&mut app, Key::ArrowDown);
    key(&mut app, Key::ArrowDown);
    key(&mut app, Key::Enter);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("settings.set region.language=Text(\"de\")")
    );
    app.poll().expect("poll");
    assert_eq!(app.ui.env().lang, Lang::De, "the window speaks German");
    assert!(!app.ui.env().lang.is_rtl(), "and reads left to right");
    assert_eq!(app.state.area, index_of("region").unwrap(), "same page");
    let german = translator(Lang::De)
        .t("app.settings.area.region")
        .into_owned();
    assert_ne!(german, translator(Lang::Ar).t("app.settings.area.region"));
    assert!(texts(&mut app).contains(&german), "German title shown");
    assert_eq!(shown_language(&app), 2);

    let again = wide(&world, Lang::De, "region");
    assert_eq!(shown_language(&again), 2, "German after a new start");
}

/// Without the settings service a page says why – no empty page, no invented values – and a
/// change made while the service is gone is reported, the row keeps the value last read.
#[test]
fn without_settingsd_a_page_says_why_and_a_change_is_not_claimed() {
    let gone = world();
    gone.borrow_mut().panels = None;
    let mut app = wide(&gone, Lang::En, "appearance");
    let tr = app.ui.translator().clone();
    let shown = texts(&mut app);
    let why = tr.t("app.settings.panel.unavailable").into_owned();
    assert!(shown.contains(&why), "{shown:?}");
    assert!(app.view.node(Act::PanelItem(0)).is_none(), "no rows");

    // The service is there at the start and goes away before the change.
    let world = world();
    let mut app = wide(&world, Lang::En, "appearance");
    let theme = node(&app, Act::PanelItem(0));
    world.borrow_mut().panels = None;
    click(&mut app, theme);
    key(&mut app, Key::ArrowDown);
    key(&mut app, Key::Enter);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("settings.set appearance.theme=Text(\"light\")")
    );
    assert_eq!(app.toasts_shown(), 1, "the failed change is reported");
    let shown = texts(&mut app);
    let unavailable = tr.t("app.settings.error.unavailable").into_owned();
    assert!(
        shown.contains(&unavailable),
        "the message says why: {shown:?}"
    );
    // The page keeps the values last read from the service: the row shows the stored theme,
    // not the one that could not be stored.
    match app.ui.widget(node(&app, Act::PanelItem(0))) {
        Some(ultar_ui::widgets::Widget::Select(s)) => assert_eq!(s.selected, 0, "still dark"),
        other => panic!("the theme row is a choice: {other:?}"),
    }
}

/// Updates: a release the check found is downloaded with its button, a downloaded one installed
/// – each through the updater, the state line says what runs.
#[test]
fn updates_download_and_install_through_the_updater() {
    let world = world();
    world.borrow_mut().system.security.2 = Some(("update.state.available".into(), None));
    let mut app = wide(&world, Lang::En, "updates");
    assert!(app.view.node(Act::UpdateInstall).is_none());
    let download = node(&app, Act::UpdateDownload);
    click(&mut app, download);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("update.download")
    );
    let tr = app.ui.translator().clone();
    let downloading = tr.t("update.state.downloading").into_owned();
    assert!(texts(&mut app).contains(&downloading));

    world.borrow_mut().system.security.2 = Some(("update.state.staged".into(), None));
    app.poll().expect("poll");
    assert!(app.view.node(Act::UpdateDownload).is_none());
    let install = node(&app, Act::UpdateInstall);
    click(&mut app, install);
    assert_eq!(log(&world).last().map(String::as_str), Some("update.apply"));
    let applying = tr.t("update.state.applying").into_owned();
    assert!(texts(&mut app).contains(&applying));
}

/// settingsd answers a change at once and writes it a moment later; when that write fails
/// (`settings.write_state`), every page says so until it works again (OFFEN-PLAN 1.6 c).
#[test]
fn a_change_that_could_not_be_written_is_said_on_every_page_until_it_was() {
    let world = world();
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        world.borrow_mut().told.unsaved = false;
        let mut app = wide(&world, lang, "appearance");
        let tr = app.ui.translator().clone();
        let title = tr.t("app.settings.unsaved").into_owned();
        app.poll().expect("poll");
        assert!(!texts(&mut app).contains(&title), "nothing is wrong");
        world.borrow_mut().told.unsaved = true;
        app.poll().expect("poll");
        assert!(texts(&mut app).contains(&title), "{lang:?}: the open page");
        if let Some(out) = std::env::var_os("ULTAR_TAFELN") {
            let name = format!("ober-nicht-gespeichert-{}.png", lang.code());
            write_png(&std::path::Path::new(&out).join(name), &mut app.ui);
        }
        app.open_area(index_of("network").unwrap()).expect("page");
        assert!(texts(&mut app).contains(&title), "{lang:?}: another page");
        world.borrow_mut().told.unsaved = false;
        app.poll().expect("poll");
        assert!(!texts(&mut app).contains(&title), "{lang:?}: written again");
    }
}
