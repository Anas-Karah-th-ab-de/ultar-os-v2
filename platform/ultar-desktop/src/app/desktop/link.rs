//! The desktop's bus connection: ports and the topics it follows (settings, notifications,
//! power, device capabilities). Without a bus every service part stays disabled.

use crate::model::quick::{PowerMode, RemovableMedia};
use crate::model::Desktop;
use crate::ports::bus::BusPorts;
use crate::ports::SettingsPort;
use std::path::Path;
use ultar_bus::messages::devices::{Availability, Capabilities};
use ultar_bus::messages::launcher::LocalesChanged;
use ultar_bus::messages::notify::Posted;
use ultar_bus::messages::power::PowerState;
use ultar_bus::messages::settings::{Changed, SettingValue};
use ultar_bus::messages::shell::ShellWindows;
use ultar_bus::{Client, ClientOptions, Kept, TypedSubscription};
use ultar_i18n::datefmt::ClockStyle;
use ultar_look::keys;
use ultar_surface::proto::ShellWindow;
use ultar_ui::ui::{MAX_DOUBLE_CLICK_MS, MIN_DOUBLE_CLICK_MS};

/// The setting that puts the bar at the bottom (standard) or at the top with a dock.
/// (`bar.layout` of the settings schema: `bottom_bar` | `top_bar_dock`, panel "Desktop bar").
pub const BAR_POSITION: &str = "bar.layout";

/// The setting of the dock's height (`dock.size`, points; shape "top bar and dock").
pub const DOCK_SIZE: &str = "dock.size";

/// Settings the bar follows.
pub const FOLLOWED: [&str; 45] = [
    "region.language",
    "region.first_weekday",
    keys::THEME_EFFECTIVE,
    keys::THEME_PACK,
    keys::ACCENT,
    keys::FONT_SIZE,
    "datetime.clock_format",
    "datetime.timezone.name",
    "bar.clock.show_seconds",
    "bar.clock.show_weekday",
    "bar.clock.show_date",
    "bar.clock.show_hijri",
    "bar.icon_alignment",
    "bar.show_trash",
    "bar.show_volumes",
    "bar.autohide",
    "dock.size",
    "power.show_battery_percent",
    "accessibility.high_contrast",
    "accessibility.large_text",
    "accessibility.reduce_motion",
    "accessibility.double_click_ms",
    "accessibility.visual_alert",
    "accessibility.show_in_bar",
    "search.source.apps",
    "search.source.store",
    "search.source.settings",
    "search.source.files",
    "search.source.calculator",
    "search.source.commands",
    "search.source.characters",
    "search.history",
    "search.arabic_variants",
    "notifications.do_not_disturb",
    "display.night_light.enabled",
    "power.mode",
    "apps.removable_media",
    "desktop.icons.enabled",
    "desktop.icons.size",
    "desktop.icons.start_corner",
    "desktop.metrics.enabled",
    "assistant.incognito",
    "assistant.act",
    "assistant.figure",
    crate::model::signs::UNSIGNED,
];

/// The setting of the theme pack in use.
pub const THEME_PACK: &str = keys::THEME_PACK;

/// The bar's place a pack's arrangement asks for (`None`: it leaves that to the setting).
pub fn pack_bar(layout: ultar_ui::pack::Layout) -> Option<crate::model::BarPlace> {
    use ultar_ui::pack::BarEdge;
    layout.desktop_bar.map(|edge| match edge {
        BarEdge::Bottom => crate::model::BarPlace::Bottom,
        BarEdge::Top => crate::model::BarPlace::Top,
    })
}

/// Ports and subscriptions.
pub struct Link {
    /// The ports.
    pub ports: BusPorts,
    changed: Option<TypedSubscription<Changed>>,
    posted: Option<TypedSubscription<Posted>>,
    power: Option<TypedSubscription<PowerState>>,
    caps: Option<TypedSubscription<Capabilities>>,
    /// `launcher.locales`: a language pack came or went (OFFEN-PLAN 1.10).
    locales: Option<TypedSubscription<LocalesChanged>>,
    services: super::topics::ServiceTopics,
    /// `shell.windows` as last told: the apps that show a window (the launcher's light sleep).
    shown: Kept<ShellWindows>,
}

impl Link {
    /// Connects as `name` (the socket decides the identity).
    pub fn connect(path: &Path, name: &str) -> Option<Link> {
        let client = Client::connect(path, ClientOptions::named(name)).ok()?;
        Some(Link {
            changed: client.subscribe::<Changed>().ok(),
            posted: client.subscribe::<Posted>().ok(),
            power: client.subscribe::<PowerState>().ok(),
            caps: client.subscribe::<Capabilities>().ok(),
            locales: client.subscribe::<LocalesChanged>().ok(),
            services: super::topics::ServiceTopics::subscribe(&client),
            ports: BusPorts::new(client),
            shown: Kept::default(),
        })
    }

    /// The compositor's window list changed: tells the launcher which apps show a window
    /// (`shell.windows`), only when that set changed – a focus or a title changes nothing.
    pub fn show(&mut self, windows: &[ShellWindow]) {
        let apps = crate::ports::bus::shown_apps(windows);
        self.shown.set(self.ports.client(), apps);
    }

    /// Tells the set again where the broker does not have it (it was restarted, or there
    /// was no connection when the set changed). One comparison while nothing is due.
    pub fn keep_told(&mut self) {
        self.shown.flush(self.ports.client());
    }

    /// Reads the followed settings once (and learns whether the service answers).
    pub fn read_settings(&self, d: &mut Desktop) {
        d.presence.settings = false;
        for key in FOLLOWED {
            if let Ok(value) = self.ports.get(key) {
                d.presence.settings = true;
                apply_setting(d, key, &value);
            }
        }
    }

    /// Where the bar goes: a theme pack in use that names the place decides (its
    /// `[layout] desktop_bar`), else the setting (`None`: not set, or no answer).
    pub fn bar_place(&self) -> Option<crate::model::BarPlace> {
        if let Some(place) = pack_bar(ultar_ui::pack::layout()) {
            return Some(place);
        }
        match self.ports.get(BAR_POSITION) {
            Ok(SettingValue::Text(word)) => crate::model::BarPlace::from_setting(&word),
            _ => None,
        }
    }

    /// Takes what arrived; returns the changed setting keys, whether anything changed and
    /// whether the calendar's day must be asked for again. `now` is when the notifications
    /// arrive (their banners start then).
    pub fn poll(&self, d: &mut Desktop, now: u64) -> (Vec<String>, bool, bool) {
        let mut keys = Vec::new();
        let (mut any, calendar) = self.services.poll(d, now);
        while let Some(Ok(Some(c))) = self.changed.as_ref().map(|s| s.try_recv()) {
            d.presence.settings = true;
            apply_setting(d, &c.key, &c.value);
            keys.push(c.key);
            any = true;
        }
        while let Some(Ok(Some(p))) = self.posted.as_ref().map(|s| s.try_recv()) {
            let id = p.id;
            d.notes.add(p);
            // A banner unless "do not disturb" is on or the notifications are open anyway.
            if !d.values.dnd && d.open != crate::model::Open::Calendar {
                d.notes.show_banner(id, now);
            }
            any = true;
        }
        while let Some(Ok(Some(p))) = self.power.as_ref().map(|s| s.try_recv()) {
            d.values.battery = p.battery_percent.map(|b| (b.min(100), p.charging));
            any = true;
        }
        while let Some(Ok(Some(c))) = self.caps.as_ref().map(|s| s.try_recv()) {
            let present = |id: &str| {
                c.get(id)
                    .map(|cap| cap.availability != Availability::Unavailable)
            };
            d.presence.wifi = present("wifi");
            d.presence.bluetooth = present("bluetooth");
            any = true;
        }
        while let Some(Ok(Some(_))) = self.locales.as_ref().map(|s| s.try_recv()) {
            // the rebuild switches every text when the language in use is gone
            d.lang = lang_after_packs_changed(d.lang);
            any = true;
        }
        (keys, any, calendar)
    }
}

/// The language to show after a language pack came or went: the packs are read again, and a
/// language whose pack is gone falls back to English (Arabic and English are built in).
pub fn lang_after_packs_changed(lang: ultar_i18n::Lang) -> ultar_i18n::Lang {
    ultar_i18n::registry::rescan();
    lang.or_fallback()
}

/// Puts a setting's value into the state.
pub fn apply_setting(d: &mut Desktop, key: &str, value: &SettingValue) {
    if apply_look(d, key, value) || apply_pref(d, key, value) {
        return;
    }
    match (key, value) {
        ("notifications.do_not_disturb", SettingValue::Flag(on)) => d.values.dnd = *on,
        ("assistant.incognito", SettingValue::Flag(on)) => d.overview.helper.incognito = *on,
        ("assistant.act", SettingValue::Flag(on)) => d.overview.helper.acts = Some(*on),
        ("assistant.figure", SettingValue::Flag(on)) => d.overview.helper.figure_hidden = !*on,
        (crate::model::signs::UNSIGNED, SettingValue::Flag(on)) => d.svc.signs.unsigned = Some(*on),
        ("accessibility.high_contrast", SettingValue::Flag(on)) => d.values.high_contrast = *on,
        ("accessibility.large_text", SettingValue::Flag(on)) => d.values.large_text = *on,
        ("accessibility.reduce_motion", SettingValue::Flag(on)) => d.values.reduce_motion = *on,
        ("accessibility.visual_alert", SettingValue::Flag(on)) => d.notes.visual_alert = *on,
        ("accessibility.show_in_bar", SettingValue::Flag(on)) => d.values.show_in_bar = *on,
        // Off keeps nothing: the remembered entries go (the file is deleted by the app).
        ("search.history", SettingValue::Flag(on)) => {
            d.overview.sources.history = *on;
            if !on {
                d.overview.history.clear();
            }
        }
        ("accessibility.double_click_ms", SettingValue::Integer(v))
            if (i64::from(MIN_DOUBLE_CLICK_MS)..=i64::from(MAX_DOUBLE_CLICK_MS)).contains(v) =>
        {
            d.values.double_click_ms = Some(*v as u16);
        }
        (k, SettingValue::Flag(on)) if d.overview.sources.set(k, *on) => {}
        ("display.night_light.enabled", SettingValue::Flag(on)) => d.values.night = *on,
        ("power.mode", SettingValue::Text(t)) => {
            if let Some(m) = PowerMode::parse(t) {
                d.values.power = m;
            }
        }
        ("apps.removable_media", SettingValue::Text(t)) => {
            d.values.removable_media = RemovableMedia::parse(t);
        }
        (k, SettingValue::Integer(v)) if Some(k) == brightness_key(d).as_deref() => {
            d.values.brightness = Some((*v).clamp(0, 100) as u8);
        }
        _ => {}
    }
}

/// The look (`ultar-look`: theme in effect, accent, text size, theme pack); `true` when the key
/// was one of them. A new theme pack holds from the next frame on.
fn apply_look(d: &mut Desktop, key: &str, value: &SettingValue) -> bool {
    if !keys::is_followed(key) {
        return false;
    }
    let mut look = ultar_look::Look::from_kinds(d.theme, d.prefs.accent, d.prefs.font_percent);
    if look.apply(key, value) {
        if key == keys::THEME_PACK {
            look.switch_pack(&ultar_ui::pack::DIRS);
        }
        d.theme = look.theme_kind();
        d.values.dark = !look.is_light();
        d.prefs.accent = look.accent_kind();
        d.prefs.font_percent = look.font_percent;
    }
    true
}

/// The language, the look and the bar's clock and icons (`model::prefs`); `true` when the
/// key was one of them.
fn apply_pref(d: &mut Desktop, key: &str, value: &SettingValue) -> bool {
    let p = &mut d.prefs;
    match (key, value) {
        ("region.language", SettingValue::Text(t)) => {
            if let Some(lang) = ultar_i18n::Lang::parse(t) {
                d.lang = lang;
            }
        }
        ("datetime.clock_format", SettingValue::Text(t)) => {
            p.clock.style = if t == "h12" {
                ClockStyle::H12
            } else {
                ClockStyle::H24
            };
        }
        ("datetime.timezone.name", SettingValue::Text(t)) => {
            p.zone = ultar_i18n::tz::valid(t).then(|| t.clone());
        }
        ("region.first_weekday", SettingValue::Text(t)) => {
            p.week_start = ultar_i18n::calendar::WeekStart::parse(t);
        }
        ("bar.clock.show_seconds", SettingValue::Flag(on)) => p.clock.seconds = *on,
        ("bar.clock.show_weekday", SettingValue::Flag(on)) => p.clock.weekday = *on,
        ("bar.clock.show_date", SettingValue::Flag(on)) => p.clock.date = *on,
        ("bar.clock.show_hijri", SettingValue::Flag(on)) => p.clock.hijri = *on,
        ("bar.icon_alignment", SettingValue::Text(t)) => p.icons_start = t == "start",
        ("bar.show_trash", SettingValue::Flag(on)) => p.show_trash = *on,
        ("bar.show_volumes", SettingValue::Flag(on)) => p.show_volumes = *on,
        ("bar.autohide", SettingValue::Flag(on)) => p.autohide = *on,
        ("dock.size", SettingValue::Integer(v)) => p.set_dock_size(*v),
        ("power.show_battery_percent", SettingValue::Flag(on)) => p.battery_percent = *on,
        (k, v) if k.starts_with("desktop.") => return p.desk.apply(k, v),
        _ => return false,
    }
    true
}

/// `display.<id>.brightness` of the main display.
pub fn brightness_key(d: &Desktop) -> Option<String> {
    d.svc
        .main_display
        .as_ref()
        .map(|id| format!("display.{id}.brightness"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;
    use ultar_ui::tokens::ThemeKind;

    /// A removed pack of the language in use: the shell falls back to English at once; a
    /// pack that is still there keeps its language (counter-check).
    #[test]
    fn a_removed_language_pack_falls_back_at_once() {
        let root = std::env::temp_dir().join(format!("ultar-desk-pack-{}", std::process::id()));
        let dir = root.join("ps");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("lang.toml"),
            "tag = \"ps\"\nname = \"پښتو\"\ndirection = \"rtl\"\nscript = \"Arab\"\nplural = \"en\"\n",
        )
        .unwrap();
        let pashto = ultar_i18n::registry::register_dir(&dir).unwrap();
        assert_eq!(lang_after_packs_changed(pashto), pashto);
        assert_eq!(lang_after_packs_changed(Lang::Ar), Lang::Ar);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(lang_after_packs_changed(pashto), Lang::En);
    }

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
    fn a_pack_that_names_the_bar_place_decides_it() {
        use ultar_ui::pack::{BarEdge, Layout};
        let mut layout = Layout::default();
        assert_eq!(pack_bar(layout), None, "left to the setting");
        layout.desktop_bar = Some(BarEdge::Top);
        assert_eq!(pack_bar(layout), Some(crate::model::BarPlace::Top));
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
}
