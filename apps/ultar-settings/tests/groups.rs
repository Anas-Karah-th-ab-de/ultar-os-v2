//! The grouped sidebar (headings, search across every area, keyboard, right-to-left) and every
//! area page: none may show "not available in this version", every settingsd page shows its rows,
//! and text rows store what is typed.

mod common;
mod groups_world;

use common::*;
use groups_world::*;
// the wide window of the groups world, not the one of the click tests in `common`
use groups_world::wide;
use ultar_bus::messages::account_local::UserKind;
use ultar_bus::messages::settings::{ItemKind, SettingValue};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::{index_of, PageKind, AREAS, GROUPS};
use ultar_settings::service::fake::Shared;
use ultar_settings::state::DialogPurpose;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

#[test]
fn every_page_opens_and_none_is_unavailable() {
    let world = world();
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        for area in AREAS.iter() {
            // The mobile network is only listed on phones: open it on a phone-sized window.
            let size = if area.id == "cellular" {
                Size::new(360.0, 712.0)
            } else {
                content_size(1440.0, 900.0)
            };
            let mut app = app(&world, lang, ThemeKind::Dark, size, area.id);
            assert_ne!(app.state.page(), PageKind::NoService, "{}", area.id);
            let tr = app.ui.translator().clone();
            let banned = [
                tr.t("app.settings.no_service").into_owned(),
                tr.t("app.settings.no_service.sub").into_owned(),
                tr.t("app.settings.panel.unavailable").into_owned(),
                // R2: no visible row without effect in the normal view
                tr.t("app.settings.panel.not_yet").into_owned(),
            ];
            let shown = texts(&mut app);
            for text in &shown {
                assert!(
                    !banned.contains(text),
                    "{lang:?} {}: shows {text:?}",
                    area.id
                );
                assert!(
                    !text.starts_with("settings."),
                    "{}: untranslated {text}",
                    area.id
                );
            }
            if let PageKind::Panel(id) = area.page {
                let rows = app.state.shown_rows(id);
                if let Some((first, _)) = rows.first() {
                    assert!(
                        app.view.node(Act::PanelItem(*first)).is_some(),
                        "{lang:?} {}: no rows",
                        area.id
                    );
                } else if !ultar_settings::view::has_top(id) {
                    // Only planned rows: a meaningful empty state.
                    let empty = tr.t("app.settings.panel.planned_only").into_owned();
                    assert!(shown.contains(&empty), "{lang:?} {}: {shown:?}", area.id);
                }
            }
        }
    }
}

#[test]
fn the_sidebar_is_grouped_under_headings() {
    let world = world();
    for (lang, first, last) in [
        (Lang::En, "Connections", "System"),
        (Lang::Ar, "الاتصالات", "النظام"),
        (Lang::De, "Verbindungen", "System"),
    ] {
        let mut app = wide(&world, lang, "displays");
        let heads = headings(&mut app);
        assert_eq!(heads.len(), GROUPS.len(), "{lang:?}");
        assert_eq!(heads[0].0, first);
        assert_eq!(heads[GROUPS.len() - 1].0, last);
        // Every heading comes right before the first area of its group.
        let nav = app.view.nav.expect("nav");
        let children = app.ui.children(nav).to_vec();
        for (g, group) in GROUPS.iter().enumerate() {
            let at = children
                .iter()
                .position(|c| app.ui.children(*c).first() == Some(&heads[g].1))
                .expect("heading in nav");
            let first_area = group
                .areas
                .iter()
                .find(|id| **id != "cellular")
                .expect("area");
            let next = app.view.shell.act(children[at + 1]);
            assert_eq!(next, Some(Act::Area(index_of(first_area).expect("id"))));
        }
        assert_eq!(children.len(), app.view.nav_areas.len() + GROUPS.len());
    }
}

#[test]
fn headings_follow_the_reading_direction() {
    let world = world();
    for (lang, sidebar_at_end) in [(Lang::En, false), (Lang::Ar, true)] {
        let mut app = wide(&world, lang, "displays");
        app.ui.layout();
        let width = app.ui.size().w;
        let heads = headings(&mut app);
        let nav = app.view.nav.expect("nav");
        let nav_rect = app.ui.rect(nav).expect("nav rect");
        for (name, node) in heads {
            let r = app.ui.rect(node).expect("rect");
            assert_eq!(
                r.center().x > width / 2.0,
                sidebar_at_end,
                "{lang:?} {name}"
            );
            // The text starts at the start edge of the list (start padding 12).
            let gap = if sidebar_at_end {
                nav_rect.x + nav_rect.w - (r.x + r.w)
            } else {
                r.x - nav_rect.x
            };
            assert!((gap - 12.0).abs() < 1.0, "{lang:?} {name}: {gap}");
        }
    }
}

#[test]
fn search_finds_areas_rows_and_groups_and_keeps_the_headings() {
    let world = world();
    let mut app = wide(&world, Lang::En, "displays");
    let search = app.view.search.expect("search");
    click(&mut app, search);
    // A row ultar-sshd follows: "Remote login (SSH)" on Sharing, and nothing where the letters
    // only run across two words ("Press shortcut keys" on Accessibility).
    type_text(&mut app, "ssh");
    assert_eq!(app.view.nav_areas, vec![index_of("sharing").unwrap()]);
    for _ in 0..3 {
        key(&mut app, Key::Backspace);
    }
    // A row of a page: "Remote control for the developer" is on Sharing.
    type_text(&mut app, "remote control");
    assert_eq!(app.view.nav_areas, vec![index_of("sharing").unwrap()]);
    let heads = headings(&mut app);
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[0].0, "Connections");
    key(&mut app, Key::Enter);
    assert_eq!(app.state.area, index_of("sharing").unwrap());

    // A heading: every area of its group.
    let mut app = wide(&world, Lang::Ar, "displays");
    let search = app.view.search.expect("search");
    click(&mut app, search);
    type_text(&mut app, "الأمان والحماية");
    let ids: Vec<&str> = app.view.nav_areas.iter().map(|&i| AREAS[i].id).collect();
    assert_eq!(ids, ["privacy", "history", "cells", "emergency"]);
    // Nothing: no heading either.
    for _ in 0.."الأمان والحماية".chars().count() {
        key(&mut app, Key::Backspace);
    }
    type_text(&mut app, "zzz");
    assert!(app.view.nav_areas.is_empty());
    assert!(headings(&mut app).is_empty());
}

#[test]
fn arrow_keys_skip_the_headings() {
    let world = world();
    let mut app = wide(&world, Lang::Ar, "displays");
    let mesh = app
        .view
        .node(Act::Area(index_of("mesh").unwrap()))
        .expect("mesh");
    click(&mut app, mesh);
    assert_eq!(app.state.area, index_of("mesh").unwrap());
    assert_eq!(app.ui.focused(), Some(mesh));
    // The next item is the first of the next group, not its heading.
    key(&mut app, Key::ArrowDown);
    let displays = app.view.node(Act::Area(index_of("displays").unwrap()));
    assert_eq!(app.ui.focused(), displays);
    key(&mut app, Key::Enter);
    assert_eq!(app.state.area, index_of("displays").unwrap());
}

#[test]
fn a_text_row_stores_what_is_typed_on_enter() {
    let world = world();
    let mut app = wide(&world, Lang::En, "datetime");
    let zone = app.view.node(Act::PanelItem(0)).expect("time zone field");
    click(&mut app, zone);
    type_text(&mut app, "Asia/Damascus");
    assert!(log(&world).is_empty(), "nothing stored before Enter");
    key(&mut app, Key::Enter);
    assert_eq!(
        log(&world),
        ["settings.set datetime.timezone.name=Text(\"Asia/Damascus\")"]
    );
}

#[test]
fn areas_without_their_hardware_are_hidden() {
    let world = world();
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        panels.retain(|p| p.id != "mobile" && p.id != "pointer");
    }
    let app = wide(&world, Lang::En, "displays");
    let ids: Vec<&str> = app.view.nav_areas.iter().map(|&i| AREAS[i].id).collect();
    assert!(
        !ids.contains(&"cellular") && !ids.contains(&"mouse"),
        "{ids:?}"
    );
    assert!(ids.contains(&"keyboard") && ids.contains(&"sharing"));
    assert_eq!(ids.len(), AREAS.len() - 2);
    // While settingsd cannot be read nothing is hidden: the pages say why.
    world.borrow_mut().panels = None;
    let app = wide(&world, Lang::En, "displays");
    assert_eq!(app.view.nav_areas.len(), AREAS.len());
}

#[test]
fn users_are_added_and_removed_through_the_account_service() {
    let world = world();
    let mut app = wide(&world, Lang::En, "users");
    let shown = texts(&mut app);
    assert!(shown.iter().any(|t| t == "anas") && shown.iter().any(|t| t == "leila"));
    // The signed-in user cannot be removed.
    let own = app.view.node(Act::UserRemove(0)).expect("remove anas");
    assert!(app.ui.is_disabled(own));
    let add = app.view.node(Act::UserAdd).expect("add user");
    click(&mut app, add);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::UserAdd)
    );
    for (field, text) in [(0, "sami"), (1, "sesame-1"), (2, "sesame-2")] {
        let node = app.view.node(Act::DialogField(field)).expect("field");
        click(&mut app, node);
        type_text(&mut app, text);
    }
    let ok = app.view.node(Act::DialogOk).expect("ok");
    click(&mut app, ok);
    assert!(log(&world).is_empty(), "different passwords: nothing sent");
    assert!(app.state.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    for (field, text) in [(0, "sami"), (1, "sesame-1"), (2, "sesame-1")] {
        let node = app.view.node(Act::DialogField(field)).expect("field");
        click(&mut app, node);
        type_text(&mut app, text);
    }
    let ok = app.view.node(Act::DialogOk).expect("ok");
    click(&mut app, ok);
    assert_eq!(log(&world), ["account.user_create sami"]);
    assert!(app.state.dialog.is_none());
    assert_eq!(app.state.more.users.len(), 3);
    // users.new_kind was standard (the schema default): sami is a standard user.
    assert_eq!(app.state.more.users[2].kind, UserKind::Standard);
    let leila = app.view.node(Act::UserRemove(1)).expect("remove leila");
    click(&mut app, leila);
    let ok = app.view.node(Act::DialogOk).expect("ok");
    click(&mut app, ok);
    assert_eq!(
        log(&world).last().expect("call"),
        "account.user_remove leila keep"
    );
    assert_eq!(app.state.more.users.len(), 2);
}

#[test]
fn apps_storage_and_updates_show_their_services() {
    let world = world();
    let mut app = wide(&world, Lang::En, "apps");
    let granted = app.view.node(Act::AppRevoke(0, 0)).expect("network switch");
    let asked = app
        .view
        .node(Act::AppRevoke(0, 1))
        .expect("background switch");
    assert!(app.ui.is_disabled(asked), "granting is the system dialog's");
    click(&mut app, granted);
    assert_eq!(log(&world), ["launcher.revoke org.ultar.files network"]);
    assert!(!app.state.more.apps[0].permissions[0].1);

    let mut app = wide(&world, Lang::En, "storage");
    let shown = texts(&mut app);
    assert!(shown.iter().any(|t| t == "KM-USB"), "{shown:?}");
    assert!(shown.iter().any(|t| t == "This device"), "{shown:?}");
    assert!(
        shown.iter().any(|t| t == "16.0 GB free of 64.0 GB"),
        "{shown:?}"
    );
    assert!(shown.iter().any(|t| t == "6.0 GB free of 8.0 GB"));

    let mut app = wide(&world, Lang::En, "updates");
    let check = app.view.node(Act::FirmwareCheck).expect("check now");
    click(&mut app, check);
    assert_eq!(log(&world).last().expect("call"), "update.check");
    let usb = app
        .view
        .node(Act::FirmwareUsb)
        .expect("update from a drive");
    click(&mut app, usb);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::FirmwareUsb)
    );
}

#[test]
fn the_window_follows_the_accessibility_switches_it_shows() {
    let world = world();
    let mut app = wide(&world, Lang::En, "accessibility");
    assert!(!app.ui.env().high_contrast);
    let contrast = app.view.node(Act::PanelItem(0)).expect("high contrast");
    assert!(!app.ui.is_disabled(contrast), "the shell follows it");
    click(&mut app, contrast);
    assert_eq!(
        log(&world),
        ["settings.set accessibility.high_contrast=Flag(true)"]
    );
    assert!(app.ui.env().high_contrast, "the palette changed at once");
    // A window opened later starts with it.
    let mut later = wide(&world, Lang::Ar, "displays");
    assert!(later.ui.env().high_contrast);
    // Switched off elsewhere (quick settings): the open window follows.
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        let access = panels.iter_mut().find(|p| p.id == "accessibility");
        access.expect("panel").items[0].value = SettingValue::Flag(false);
        w.changed = true;
    }
    later.poll().expect("poll");
    assert!(!later.ui.env().high_contrast);
}

#[test]
fn the_window_follows_the_double_click_time() {
    let world = world();
    let mut app = wide(&world, Lang::En, "accessibility");
    assert_eq!(app.ui.double_click_ms(), 500);
    let set_ms = |world: &Shared, value: SettingValue| {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        let access = panels
            .iter_mut()
            .find(|p| p.id == "accessibility")
            .expect("panel");
        match access
            .items
            .iter_mut()
            .find(|i| i.key == "accessibility.double_click_ms")
        {
            Some(row) => row.value = value,
            None => access.items.push(row(
                "accessibility.double_click_ms",
                ItemKind::Integer {
                    min: 200,
                    max: 1000,
                    step: 50,
                },
                value,
            )),
        }
        w.changed = true;
    };
    // Changed elsewhere (another window, quick settings): this one follows.
    set_ms(&world, SettingValue::Integer(700));
    app.poll().expect("poll");
    assert_eq!(app.ui.double_click_ms(), 700);
    // Outside the schema's range: the toolkit falls back to its default.
    set_ms(&world, SettingValue::Integer(5000));
    app.poll().expect("poll");
    assert_eq!(app.ui.double_click_ms(), 500);
}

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
