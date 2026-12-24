//! The settings the shell follows and how each one reaches its state: read when the shell
//! starts, applied again whenever the settings service says that one changed.

use crate::model::quick::{PowerMode, RemovableMedia};
use crate::model::Desktop;
use ultar_bus::messages::settings::SettingValue;
use ultar_i18n::datefmt::ClockStyle;
use ultar_look::keys;
use ultar_ui::ui::{MAX_DOUBLE_CLICK_MS, MIN_DOUBLE_CLICK_MS};

/// The setting that puts the bar at the bottom (standard) or at the top with a dock.
/// (`bar.layout` of the settings schema: `bottom_bar` | `top_bar_dock`, panel "Desktop bar").
pub const BAR_POSITION: &str = "bar.layout";

/// The setting of the dock's height (`dock.size`, points; shape "top bar and dock").
pub const DOCK_SIZE: &str = "dock.size";

/// Settings the bar follows.
pub const FOLLOWED: [&str; 47] = [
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
    "search.file_places",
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
    "workspaces.mode",
    "assistant.incognito",
    "assistant.act",
    "assistant.figure",
    crate::model::signs::UNSIGNED,
];

/// The setting of the theme pack in use.
pub const THEME_PACK: &str = keys::THEME_PACK;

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
        (k, v) if d.overview.follow(k, v) => {}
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
        ("workspaces.mode", SettingValue::Text(t)) => p.workspaces_fixed = t == "fixed",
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
#[path = "settings_tests.rs"]
mod tests;
