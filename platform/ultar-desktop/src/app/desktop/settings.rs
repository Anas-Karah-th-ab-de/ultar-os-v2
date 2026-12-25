//! The settings the shell follows and how each one reaches its state: read when the shell
//! starts, applied again whenever the settings service says that one changed.

pub use super::followed::FOLLOWED;
use crate::model::quick::{PowerMode, RemovableMedia};
use crate::model::Desktop;
use ultar_bus::messages::settings::SettingValue;
use ultar_i18n::session::{self, Reading};
use ultar_look::keys;
use ultar_ui::ui::{MAX_DOUBLE_CLICK_MS, MIN_DOUBLE_CLICK_MS};

/// The setting that puts the bar at the bottom (standard) or at the top with a dock.
/// (`bar.layout` of the settings schema: `bottom_bar` | `top_bar_dock`, panel "Desktop bar").
pub const BAR_POSITION: &str = "bar.layout";

/// The setting of the dock's height (`dock.size`, points; shape "top bar and dock").
pub const DOCK_SIZE: &str = "dock.size";

/// The setting of the theme pack in use.
pub const THEME_PACK: &str = keys::THEME_PACK;

/// Puts a setting's value into the state.
pub fn apply_setting(d: &mut Desktop, key: &str, value: &SettingValue) {
    if apply_look(d, key, value) || apply_reading(d, key, value) || apply_pref(d, key, value) {
        return;
    }
    match (key, value) {
        ("notifications.do_not_disturb", SettingValue::Flag(on)) => d.values.dnd = *on,
        ("assistant.incognito", SettingValue::Flag(on)) => d.overview.helper.incognito = *on,
        ("assistant.act", SettingValue::Flag(on)) => d.overview.helper.acts = Some(*on),
        ("assistant.figure", SettingValue::Flag(on)) => d.overview.helper.figure.hidden = !*on,
        ("assistant.glow", SettingValue::Flag(on)) => d.overview.helper.glow.set_on(*on),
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
        // Off forgets every copy, also the pinned ones (the app removes their file).
        (crate::model::clips::SETTING, SettingValue::Flag(on)) => d.overview.clips.switch(*on),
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

/// How the person reads dates, times and numbers (`ultar_i18n::session`): the whole shell
/// writes them so from the next frame on; `true` when the key was one of them.
fn apply_reading(d: &mut Desktop, key: &str, value: &SettingValue) -> bool {
    let mut reading = session::reading();
    let SettingValue::Text(word) = value else {
        return Reading::KEYS.contains(&key);
    };
    if !reading.apply(key, word) {
        return false;
    }
    session::read_as(reading);
    d.prefs.clock.style = reading.clock;
    d.prefs.week_start = reading.week;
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
        ("datetime.timezone.name", SettingValue::Text(t)) => {
            p.zone = ultar_i18n::tz::valid(t).then(|| t.clone());
        }
        ("bar.clock.show_seconds", SettingValue::Flag(on)) => p.clock.seconds = *on,
        ("bar.clock.show_weekday", SettingValue::Flag(on)) => p.clock.weekday = *on,
        ("bar.clock.show_date", SettingValue::Flag(on)) => p.clock.date = *on,
        ("bar.clock.show_hijri", SettingValue::Flag(on)) => p.clock.hijri = *on,
        ("bar.icon_alignment", SettingValue::Text(t)) => p.icons_start = t == "start",
        ("bar.show_trash", SettingValue::Flag(on)) => p.show_trash = *on,
        ("bar.show_volumes", SettingValue::Flag(on)) => p.show_volumes = *on,
        ("bar.autohide", SettingValue::Flag(on)) => p.autohide = *on,
        ("bar.displays", SettingValue::Text(which)) => p.bar_everywhere = which == "all",
        ("dock.size", SettingValue::Integer(v)) => p.set_dock_size(*v),
        ("power.show_battery_percent", SettingValue::Flag(on)) => p.battery_percent = *on,
        ("workspaces.mode", SettingValue::Text(t)) => p.workspaces_fixed = t == "fixed",
        (super::wallpaper::MODE, SettingValue::Text(t)) => {
            p.own_wallpaper = t == super::wallpaper::OWN;
        }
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
