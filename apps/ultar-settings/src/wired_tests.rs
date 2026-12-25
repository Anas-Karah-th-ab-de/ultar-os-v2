//! Which settings take effect (`wired.rs`, `not_offered.rs`).

use super::*;

/// The panel of a key: its first word (`pointer` for the mouse page), with the panels
/// whose id differs from the words of their keys.
fn panel(key: &str) -> &str {
    match key.split('.').next().unwrap_or_default() {
        "datetime" => "date_time",
        "bar" | "dock" | "desktop" => "desktop_bar",
        "workspaces" => "windows",
        "developer" => "sharing",
        word => word,
    }
}

#[test]
fn old_panels_are_untouched_and_wired_keys_belong_to_checked_panels() {
    // The ten panels of the first seed are followed as before.
    assert!(takes_effect("power", "power.mode"));
    for (key, _) in WIRED {
        assert!(CHECKED_PANELS.contains(&panel(key)), "{key}");
        assert!(takes_effect(panel(key), key), "{key}");
    }
}

/// Settings of the checked panels whose service follows them.
const TAKING_EFFECT: &[&str] = &[
    "pointer.speed",
    "pointer.primary_button",
    "pointer.acceleration",
    "pointer.size",
    "accessibility.large_pointer",
    "accessibility.double_click_ms",
    "accessibility.high_contrast",
    "accessibility.reduce_motion",
    // the keyboard helpers reach the compositor's key input path
    "accessibility.sticky_keys",
    "accessibility.slow_keys",
    "accessibility.bounce_keys",
    "accessibility.mouse_keys",
    // the accessibility view: magnifier and colour filter in the compositor,
    // the visual alert and the bar button in the shell
    "accessibility.zoom",
    "accessibility.zoom_percent",
    "accessibility.colour_filter",
    "accessibility.mono_audio",
    "accessibility.visual_alert",
    "accessibility.show_in_bar",
    "accessibility.screen_reader",
    "accessibility.reader_rate",
    "keyboard.repeat.delay_ms",
    "keyboard.compose_key",
    // the on-screen keyboard
    "keyboard.on_screen",
    "keyboard.suggestions",
    "keyboard.autocorrect",
    "accessibility.on_screen_keyboard",
    "search.source.apps",
    "search.source.characters",
    "search.source.store",
    "search.source.files",
    "search.history",
    // the Store installs app updates by itself
    "updates.auto_apps",
    "updates.auto_system",
    "updates.window.from",
    "updates.window.until",
    "updates.channel",
    "updates.metered",
    "updates.offline_usb",
    "updates.notify",
    "apps.default.web",
    "apps.default.documents",
    "apps.removable_media",
    "apps.autostart",
    // volumed: low-space warning and automount; the launcher: the downloads clean-up
    "storage.low_space_percent",
    "storage.automount",
    "storage.clean_downloads",
    "storage.clean_downloads_days",
    // the mesh: what the person's other devices call this one
    "sharing.device_name",
    // the lock screen, the account, session and call services and this app
    "users.list_on_login",
    "users.new_kind",
    "users.parental",
    "users.parental.from",
    "users.parental.until",
    "emergency.on_lock_screen",
    "emergency.contact_name",
    "emergency.contact_phone",
    "emergency.medical",
    "emergency.number",
    "emergency.sos_light",
];

#[test]
fn these_settings_take_effect() {
    for key in TAKING_EFFECT {
        assert!(takes_effect(panel(key), key), "{key}");
    }
}

#[test]
fn these_still_wait_and_say_so() {
    for key in [
        "sharing.files",
        "sharing.screen",
        "printers.scan_resolution",
        // an input layer that tells touchpads apart
        "pointer.touchpad.gestures",
        "pointer.touchpad.tap_to_click",
        "pointer.touchpad.natural_scroll",
        // no FITRIM in the kernel; the updater keeps no superseded images
        "storage.trim",
        "storage.clean_old_updates",
        // per-user desktops (review S-1); the power and volume keys reach no handler
        "users.guest",
        // replaced by the per-user switch of the Users page (account service), which took
        // the old value over once
        "users.auto_login",
        "emergency.power_presses",
        "emergency.key_escape",
    ] {
        assert!(!takes_effect(panel(key), key), "{key}");
    }
}

#[test]
fn the_first_panels_say_which_rows_take_effect() {
    for key in [
        "region.language",
        "appearance.theme",
        "appearance.accent_color",
        "appearance.font_size",
        "datetime.timezone.name",
        "datetime.clock_format",
        "bar.clock.show_hijri",
        "bar.icon_alignment",
        "bar.autohide",
        "dock.size",
        "region.format.date",
        "power.show_battery_percent",
        "notifications.do_not_disturb",
        "notifications.dnd_schedule.enabled",
        "notifications.lock_screen.show_content",
        "desktop.icons.enabled",
        "desktop.icons.size",
        "desktop.icons.start_corner",
        "desktop.metrics.enabled",
        "appearance.wallpaper.mode",
        "windows.snap_suggest",
    ] {
        assert!(takes_effect(panel(key), key), "{key}");
    }
    // nothing follows these yet: the row says so instead of only storing a value
    for key in [
        // one system picture; the own one comes from the picture viewer; no single meaning
        "appearance.wallpaper.picture",
        "appearance.wallpaper.custom_path",
        "appearance.icon_size",
        "region.format.currency",
        "power.lid_action",
        "display.lid_close_with_external",
        "display.auto_brightness",
        "display.dell-u2422h.overscan",
        "dock.position",
        "datetime.timezone.automatic",
    ] {
        assert!(!takes_effect(panel(key), key), "{key}");
    }
    // each display has settings of its own
    assert!(takes_effect("display", "display.dell-u2422h.scale"));
    assert!(takes_effect("display", "display.night_light.schedule"));
    // the account is followed as a whole
    assert!(takes_effect("account", "account.server"));
    // the global camera switch has its consumer since 21.12.2026 (OFFEN-PLAN 11.12)
    assert!(takes_effect("privacy", "privacy.camera"));
    assert!(takes_effect("privacy", "privacy.microphone"));
    // no service hands sensors to apps
    assert!(!takes_effect("privacy", "privacy.sensors"));
}

#[test]
fn the_assistant_and_keyboard_pages_have_their_consumers() {
    assert!(takes_effect("keyboard", "keyboard.switch_shortcut"));
    assert!(takes_effect("keyboard", "keyboard.per_window"));
    assert!(takes_effect("keyboard", "keyboard.input_languages"));
    assert!(takes_effect("assistant", "assistant.model"));
    assert!(takes_effect("assistant", "assistant.see_screen"));
    assert!(takes_effect("assistant", "assistant.check_links"));
    assert!(takes_effect("assistant", "assistant.model_place"));
    // No speech component yet.
    assert!(!takes_effect("assistant", "assistant.voice"));
    assert!(!takes_effect("assistant", "assistant.wake_word"));
    assert!(!takes_effect("assistant", "assistant.wake_phrase"));
}

#[test]
fn a_setting_is_followed_or_says_why_it_is_not() {
    use crate::not_offered::{why, NOT_OFFERED};
    for (key, _) in WIRED {
        assert_eq!(why(key), None, "{key} is both");
    }
    for (key, reason) in NOT_OFFERED {
        assert!(
            !reason.is_empty() && !takes_effect(panel(key), key),
            "{key}"
        );
    }
    assert!(why("backup.folders").is_some() && why("backup").is_none());
    assert!(why("backup.schedule").is_none() && takes_effect("backup", "backup.schedule"));
    assert!(why("region.language").is_none());
}
