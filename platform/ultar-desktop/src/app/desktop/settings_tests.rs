//! Tests of the settings the shell follows (`settings.rs`).

use super::*;
use ultar_i18n::datefmt::ClockStyle;
use ultar_i18n::{Date, Lang, Translator};
use ultar_ui::tokens::ThemeKind;

#[test]
fn language_look_and_clock_reach_the_state() {
    let mut d = Desktop::new(Lang::Ar);
    let text = |t: &str| SettingValue::Text(t.into());
    apply_setting(&mut d, "region.language", &text("de"));
    assert_eq!(d.lang, Lang::De);
    apply_setting(&mut d, "region.language", &text("xx"));
    assert_eq!(d.lang, Lang::De, "an unknown language changes nothing");
    assert_eq!(
        d.prefs.week_start, None,
        "the language's week start until said"
    );
    apply_setting(&mut d, "region.first_weekday", &text("monday"));
    let monday = Some(ultar_i18n::calendar::WeekStart::Monday);
    assert_eq!(d.prefs.week_start, monday);
    apply_setting(&mut d, keys::ACCENT, &text("teal"));
    assert_eq!(d.prefs.accent, ultar_ui::tokens::Accent::Teal);
    apply_setting(&mut d, keys::FONT_SIZE, &SettingValue::Integer(150));
    assert_eq!(d.prefs.font_percent, 150);
    apply_setting(&mut d, "datetime.clock_format", &text("h12"));
    assert_eq!(d.prefs.clock.style, ClockStyle::H12);
    apply_setting(&mut d, "datetime.timezone.name", &text("Europe/Berlin"));
    assert_eq!(d.prefs.zone.as_deref(), Some("Europe/Berlin"));
    apply_setting(&mut d, "datetime.timezone.name", &text("../etc"));
    assert_eq!(d.prefs.zone, None, "a bad zone name is not used");
    for (key, on) in [
        ("bar.clock.show_seconds", true),
        ("bar.clock.show_hijri", true),
        ("bar.show_trash", false),
        ("power.show_battery_percent", true),
    ] {
        apply_setting(&mut d, key, &SettingValue::Flag(on));
    }
    apply_setting(&mut d, "bar.icon_alignment", &text("start"));
    let p = &d.prefs;
    assert!(p.clock.seconds && p.clock.hijri && !p.show_trash && p.battery_percent);
    assert!(p.icons_start);
    assert_eq!(p.dock_size, 56, "the standard dock until said");
    apply_setting(&mut d, "dock.size", &SettingValue::Integer(80));
    assert_eq!(d.prefs.dock_size, 80);
    apply_setting(&mut d, "dock.size", &SettingValue::Integer(4000));
    assert_eq!(d.prefs.dock_size, 96, "never outside the schema's range");
    apply_setting(&mut d, "dock.size", &text("big"));
    assert_eq!(d.prefs.dock_size, 96, "another type changes nothing");
    assert!(FOLLOWED.contains(&"dock.size"));
    assert!(!d.prefs.autohide, "the bar is always shown until said");
    apply_setting(&mut d, "bar.autohide", &text("yes"));
    assert!(!d.prefs.autohide, "another type changes nothing");
    apply_setting(&mut d, "bar.autohide", &SettingValue::Flag(true));
    assert!(d.prefs.autohide && FOLLOWED.contains(&"bar.autohide"));
    // every followed key is a key of the schema's shape (area.name…)
    assert!(FOLLOWED.iter().all(|k| k.contains('.')));
}

#[test]
fn without_a_file_history_no_opened_file_is_remembered() {
    use crate::model::history::Record;
    let mut d = Desktop::new(Lang::En);
    let app = Record::App("org.ultar.files".into());
    d.overview.history.record(app.clone());
    let file = Record::File("files://documents/a.txt".into(), "a.txt".into());
    d.overview.history.record(file);
    assert!(FOLLOWED.contains(&"privacy.file_history"));
    let key = "privacy.file_history";
    apply_setting(&mut d, key, &SettingValue::Flag(true));
    assert_eq!(d.overview.history.entries.len(), 2);
    apply_setting(&mut d, key, &SettingValue::Flag(false));
    assert_eq!(d.overview.history.entries, [app]);
    assert!(
        d.overview.history.take_unsaved(),
        "the list beside the shell follows"
    );
    assert!(d.overview.sources.history, "searches are still remembered");
}

#[test]
fn dates_times_and_numbers_are_written_as_the_person_reads_them() {
    use crate::model::{calendar, time};
    let mut d = Desktop::new(Lang::Ar);
    let ar = Translator::new(Lang::Ar);
    let february = calendar::Month {
        year: 2026,
        month: 2,
    };
    let day = Date::new(2026, 2, 3).unwrap();
    assert!(!time::hijri_line(day, &ar).is_empty());
    for (key, word) in [
        ("region.month_names", "alternative"),
        ("region.calendar", "gregorian"),
        ("region.format.numbers", "comma"),
        ("datetime.clock_format", "h12"),
    ] {
        assert!(FOLLOWED.contains(&key), "{key} is read at the start");
        apply_setting(&mut d, key, &SettingValue::Text(word.into()));
    }
    let title = calendar::title(february, &crate::i18n::translator_or_keys(Lang::Ar));
    assert!(title.contains("فبراير"), "{title}");
    assert_eq!(time::hijri_line(day, &ar), "");
    assert_eq!(ultar_i18n::numbers::format_int(12_345, Lang::Ar), "12.345");
    let said = session::clock(16 * 60 + 5, &Translator::new(Lang::En));
    assert!(said.starts_with("4:05"), "{said}");
    // a word the schema does not have changes nothing
    apply_setting(
        &mut d,
        "datetime.clock_format",
        &SettingValue::Text("h25".into()),
    );
    assert_eq!(d.prefs.clock.style, ClockStyle::H12);
}

/// S07 (shell side): dark -> light -> auto (settingsd resolves it, here: night) -> dark;
/// every announcement of the theme in effect reaches the shell's state, the bar's tile
/// follows, the choice itself is never read.
#[test]
fn s07_the_shell_follows_the_theme_in_effect() {
    let mut d = Desktop::new(Lang::Ar);
    let text = |t: &str| SettingValue::Text(t.into());
    let mut seen = Vec::new();
    for (choice, effect) in [
        ("dark", "dark"),
        ("light", "light"),
        ("auto", "dark"),
        ("dark", "dark"),
    ] {
        apply_setting(&mut d, keys::THEME, &text(choice));
        apply_setting(&mut d, keys::THEME_EFFECTIVE, &text(effect));
        seen.push((d.theme, d.values.dark));
    }
    assert_eq!(
        seen,
        [
            (ThemeKind::Dark, true),
            (ThemeKind::Light, false),
            (ThemeKind::Dark, true),
            (ThemeKind::Dark, true),
        ]
    );
    assert!(FOLLOWED.contains(&keys::THEME_EFFECTIVE));
    assert!(
        !FOLLOWED.contains(&keys::THEME),
        "the choice is not followed"
    );
}

#[test]
fn settings_reach_the_state() {
    let mut d = Desktop::new(Lang::Ar);
    apply_setting(
        &mut d,
        keys::THEME_EFFECTIVE,
        &SettingValue::Text("light".into()),
    );
    assert_eq!(d.theme, ThemeKind::Light);
    assert!(!d.values.dark, "the quick tile shows the theme in effect");
    // the choice alone changes nothing: settingsd announces the effect
    apply_setting(&mut d, keys::THEME, &SettingValue::Text("dark".into()));
    assert_eq!(d.theme, ThemeKind::Light);
    apply_setting(
        &mut d,
        "notifications.do_not_disturb",
        &SettingValue::Flag(true),
    );
    apply_setting(
        &mut d,
        "display.night_light.enabled",
        &SettingValue::Flag(true),
    );
    apply_setting(&mut d, "power.mode", &SettingValue::Text("saver".into()));
    assert!(d.values.dnd && d.values.night && d.values.power == PowerMode::Saver);
    d.svc.main_display = Some("edp-1".into());
    apply_setting(
        &mut d,
        "display.edp-1.brightness",
        &SettingValue::Integer(140),
    );
    assert_eq!(d.values.brightness, Some(100));
    apply_setting(&mut d, "x", &SettingValue::Flag(true));
}

#[test]
fn switching_history_off_clears_the_remembered_entries() {
    use crate::model::history::Record;
    let mut d = Desktop::new(Lang::En);
    d.overview.history.record(Record::Search("weather".into()));
    assert!(d.overview.sources.history && !d.overview.history.entries.is_empty());
    apply_setting(&mut d, "search.history", &SettingValue::Flag(false));
    assert!(!d.overview.sources.history);
    assert!(d.overview.history.entries.is_empty(), "off keeps nothing");
    // On again: storing resumes (the list starts empty).
    apply_setting(&mut d, "search.history", &SettingValue::Flag(true));
    assert!(d.overview.sources.history);
    d.overview
        .history
        .record(Record::App("org.ultar.files".into()));
    assert_eq!(d.overview.history.entries.len(), 1);
}

#[test]
fn the_double_click_time_reaches_the_state_within_its_range() {
    let mut d = Desktop::new(Lang::En);
    assert_eq!(d.values.double_click_ms, None, "not read yet");
    assert!(FOLLOWED.contains(&"accessibility.double_click_ms"));
    apply_setting(
        &mut d,
        "accessibility.double_click_ms",
        &SettingValue::Integer(700),
    );
    assert_eq!(d.values.double_click_ms, Some(700));
    // Outside the range or of the wrong type: the last good value stays.
    apply_setting(
        &mut d,
        "accessibility.double_click_ms",
        &SettingValue::Integer(5000),
    );
    apply_setting(
        &mut d,
        "accessibility.double_click_ms",
        &SettingValue::Flag(true),
    );
    assert_eq!(d.values.double_click_ms, Some(700));
}

#[test]
fn the_removable_media_setting_reaches_the_state() {
    use crate::model::quick::RemovableMedia;
    let mut d = Desktop::new(Lang::En);
    assert!(FOLLOWED.contains(&"apps.removable_media"));
    assert_eq!(d.values.removable_media, RemovableMedia::Ask);
    apply_setting(
        &mut d,
        "apps.removable_media",
        &SettingValue::Text("open_files".into()),
    );
    assert_eq!(d.values.removable_media, RemovableMedia::OpenFiles);
    apply_setting(
        &mut d,
        "apps.removable_media",
        &SettingValue::Text("nothing".into()),
    );
    assert_eq!(d.values.removable_media, RemovableMedia::Nothing);
    // an unknown word keeps the default (ask)
    apply_setting(
        &mut d,
        "apps.removable_media",
        &SettingValue::Text("nonsense".into()),
    );
    assert_eq!(d.values.removable_media, RemovableMedia::Ask);
}

#[test]
fn the_desktop_icon_settings_reach_the_state() {
    use crate::model::prefs::{DeskPrefs, IconSize};
    let mut d = Desktop::new(Lang::En);
    for key in DeskPrefs::KEYS {
        assert!(FOLLOWED.contains(&key), "{key} is not read at start");
    }
    apply_setting(
        &mut d,
        "desktop.icons.size",
        &SettingValue::Text("small".into()),
    );
    apply_setting(&mut d, "desktop.icons.enabled", &SettingValue::Flag(false));
    assert_eq!(d.prefs.desk.size, IconSize::Small);
    assert!(!d.prefs.desk.shown);
}

#[test]
fn the_search_and_motion_settings_reach_the_state() {
    let mut d = Desktop::new(Lang::En);
    assert!(d.overview.sources.apps && !d.values.reduce_motion);
    for key in crate::model::search::Sources::KEYS {
        assert!(FOLLOWED.contains(&key), "{key} is not read at start");
    }
    apply_setting(&mut d, "search.source.apps", &SettingValue::Flag(false));
    apply_setting(&mut d, "search.arabic_variants", &SettingValue::Flag(false));
    apply_setting(
        &mut d,
        "accessibility.reduce_motion",
        &SettingValue::Flag(true),
    );
    let sources = d.overview.sources;
    assert!(!sources.apps && !sources.arabic_variants && sources.settings);
    assert!(d.values.reduce_motion);
}

#[test]
fn the_store_source_switch_reaches_the_state() {
    let mut d = Desktop::new(Lang::En);
    assert!(
        d.overview.sources.store,
        "on until the settings say otherwise"
    );
    assert!(FOLLOWED.contains(&"search.source.store"));
    apply_setting(&mut d, "search.source.store", &SettingValue::Flag(false));
    assert!(!d.overview.sources.store);
    apply_setting(&mut d, "search.source.store", &SettingValue::Flag(true));
    assert!(d.overview.sources.store);
    // A value of the wrong type changes nothing (the last good value stays).
    apply_setting(&mut d, "search.source.store", &SettingValue::Integer(1));
    assert!(d.overview.sources.store);
}

#[test]
fn the_visual_alert_and_bar_button_settings_reach_the_state() {
    let mut d = Desktop::new(Lang::En);
    assert!(FOLLOWED.contains(&"accessibility.visual_alert"));
    assert!(FOLLOWED.contains(&"accessibility.show_in_bar"));
    assert!(!d.notes.visual_alert && !d.values.show_in_bar);
    apply_setting(
        &mut d,
        "accessibility.visual_alert",
        &SettingValue::Flag(true),
    );
    apply_setting(
        &mut d,
        "accessibility.show_in_bar",
        &SettingValue::Flag(true),
    );
    assert!(d.notes.visual_alert && d.values.show_in_bar);
    // A wrong type changes nothing; off turns them off again.
    apply_setting(
        &mut d,
        "accessibility.visual_alert",
        &SettingValue::Integer(1),
    );
    assert!(d.notes.visual_alert);
    apply_setting(
        &mut d,
        "accessibility.visual_alert",
        &SettingValue::Flag(false),
    );
    apply_setting(
        &mut d,
        "accessibility.show_in_bar",
        &SettingValue::Flag(false),
    );
    assert!(!d.notes.visual_alert && !d.values.show_in_bar);
}

#[test]
fn a_fixed_number_of_workspaces_offers_no_new_one() {
    let mut d = Desktop::new(Lang::En);
    d.overview.workspaces = Some((0, 3));
    let tr = crate::i18n::translator(Lang::En).unwrap();
    let look = crate::view::Look::new(Lang::En, ThemeKind::Dark);
    let screen = ultar_ui::geom::Size::new(1440.0, 900.0);
    let offered = |d: &Desktop| {
        let view = crate::view::overview::build(d, look, screen, &tr).unwrap();
        view.node(&crate::view::Target::Workspace(3)).is_some()
    };
    assert!(offered(&d));
    let mode = |t: &str| SettingValue::Text(t.into());
    apply_setting(&mut d, "workspaces.mode", &mode("fixed"));
    assert!(!offered(&d));
    apply_setting(&mut d, "workspaces.mode", &mode("dynamic"));
    assert!(offered(&d));
}
