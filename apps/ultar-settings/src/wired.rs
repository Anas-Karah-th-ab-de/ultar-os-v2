//! Which settings of the panels added for DESKTOP-SPEC §8/§12.3 a service puts into effect
//! today. A row whose setting nothing follows yet is not shown (UI-UMBAU B4, rule R2): only
//! with the developer option [`SHOW_PLANNED`] on does it appear, disabled with the note "not
//! yet available in this version" (docs/integration/settings-wiring.md lists every one and
//! what it waits for).

use ultar_bus::messages::settings::{ItemInfo, ItemKind, PanelInfo, SettingValue};

/// The developer option (Sharing, beside the developer access) that also lists the planned
/// settings nothing follows yet.
pub const SHOW_PLANNED: &str = "developer.show_planned_settings";

/// The panels this rule applies to. Of the ten panels of the first seed, the displays and
/// the account are followed by the display service and the account service as a whole; the
/// other eight are checked row by row since 28.11.2026 (many of their rows only stored a
/// value before – now each row either takes effect at once or says that it waits).
pub const CHECKED_PANELS: [&str; 26] = [
    "network",
    "appearance",
    "date_time",
    "desktop_bar",
    "region",
    "power",
    "windows",
    "notifications",
    "privacy",
    "mobile",
    "search",
    "apps",
    "pointer",
    "keyboard",
    "printers",
    "colour",
    "accessibility",
    "sharing",
    "users",
    "storage",
    "updates",
    "backup",
    "mesh",
    "assistant",
    "cells",
    "emergency",
];

/// What the settings of one app about its notifications begin with: they have a page of their
/// own for each app and are no rows of the panel's page.
const PER_APP: &str = "notifications.app.";

/// Settings of those panels with an effect: who follows them.
pub const WIRED: &[(&str, &str)] = &[
    // the developer access (ultar-sshd) refuses its screen, pointer and key commands without it
    ("sharing.remote_control", "ultar-sshd"),
    // the developer access itself: `ultar-sshd schalter` (rootfs services/sshd.toml) follows it
    // and asks in the system dialog before it starts the server
    ("sharing.ssh", "ultar-sshd"),
    // The look of the whole system, at once and without a new start: the shell (bar,
    // sheets, background), the lock screen, the system dialogs and the on-screen keyboard
    // follow these; the launcher hands them to every app it starts (ULTAR_LANG, ULTAR_THEME,
    // ULTAR_ACCENT, ULTAR_FONT_SIZE); this window follows them itself; displayd tells the
    // compositor (title bars, `Request::ConfigureLook`) the language and the theme.
    (
        "region.language",
        "shell + lock + dialogs + launcher + compositor + settings",
    ),
    // The theme: settingsd resolves `auto` and announces the theme in effect
    // (`appearance.theme.effective`), which every program follows through `ultar-look`.
    (
        ultar_look::keys::THEME,
        "settingsd + shell + lock + dialogs + launcher + compositor + settings + apps",
    ),
    (
        ultar_look::keys::ACCENT,
        "shell + lock + dialogs + launcher + settings + apps",
    ),
    (
        ultar_look::keys::FONT_SIZE,
        "shell + lock + dialogs + launcher + settings + apps",
    ),
    // The colours and the arrangement of an installed theme pack: the shell, the small
    // system programs, this window and the open apps follow at once, the launcher hands the
    // pack to every app it starts.
    (
        ultar_look::keys::THEME_PACK,
        "shell + dialogs + launcher + settings + apps",
    ),
    // Incognito of the helper: nothing of the requests is kept, the screen is not seen.
    ("assistant.incognito", "ultar-agentd + shell"),
    // The input languages of the sign-in and the bar (the compositor's layouts).
    ("region.keyboard.layouts", "shell + lock"),
    ("region.keyboard.active", "shell + lock"),
    // The clock of the bar and of the lock screen: the zone (with summer time), 12/24 h,
    // seconds, weekday, date and the Hijri date.
    // … and handed to every app as ULTAR_ZONE: file names of the camera, dates in Files
    ("datetime.timezone.name", "shell + lock + launcher"),
    ("datetime.clock_format", "shell + lock"),
    ("bar.clock.show_seconds", "shell"),
    // the calendar sheet of the bar starts its weeks on this day
    ("region.first_weekday", "shell"),
    // The order of day, month and year in dates written in digits: the launcher hands it
    // to every app it starts (ULTAR_DATE_ORDER); Files writes its "Modified" dates in it.
    // The shell itself writes its dates out (weekday, day, month name).
    ("region.format.date", "launcher + files"),
    ("bar.clock.show_weekday", "shell"),
    ("bar.clock.show_date", "shell"),
    ("bar.clock.show_hijri", "shell"),
    // The bar: bottom or top with a dock, the tiles centred or at the start, the trash and
    // the drives, the battery level beside the status icons.
    ("bar.layout", "shell"),
    ("bar.icon_alignment", "shell"),
    ("bar.show_trash", "shell"),
    ("bar.show_volumes", "shell"),
    // the bar hides when the pointer has left it (the compositor hides the panel in place)
    ("bar.autohide", "shell"),
    ("dock.size", "shell"),
    ("power.show_battery_percent", "shell"),
    // The app shortcuts on the desktop background: shown, their size, their corner.
    ("desktop.icons.enabled", "shell"),
    ("desktop.icons.size", "shell"),
    ("desktop.icons.start_corner", "shell"),
    // The background: the system's picture or the person's own, which the picture viewer hands
    // to the shell ("As background"; `shell.wallpaper`).
    ("appearance.wallpaper.mode", "shell"),
    // The system display on the desktop background (processor, memory, GPU, network).
    ("desktop.metrics.enabled", "shell"),
    // The screens go dark after this long without input (displayd tells the compositor,
    // `Request::ConfigureIdle`); the next key or pointer event lights them again.
    ("power.screen_off_after", "displayd + compositor"),
    // Before that the picture is dimmed, and the session is locked after its own time – not
    // while a film can be seen (`Request::KeepAwake`).
    ("power.screen_dim_after", "displayd + compositor"),
    ("privacy.lock.after", "displayd + compositor"),
    // How windows and workspaces behave (`Request::ConfigureWindows`): docking at the edges,
    // the window under the pointer, the hot corner, Alt+Tab, the number of workspaces and
    // the other displays.
    ("windows.edge_snap", "displayd + compositor"),
    ("windows.focus_mode", "displayd + compositor"),
    ("windows.hot_corner", "displayd + compositor"),
    ("windows.switch_current_workspace_only", "displayd + compositor"),
    ("workspaces.mode", "displayd + compositor + shell"),
    ("workspaces.count", "displayd + compositor"),
    ("workspaces.primary_display_only", "displayd + compositor"),
    // The clock from the network: the network service asks a time server once the internet
    // is reached and every six hours, and sets the clock when it is off.
    ("datetime.automatic", "netd"),
    // IPv6 on or off: the network service switches the kernel (`ultar-netd` `ipv6.rs`).
    ("network.ipv6", "netd"),
    // The power mode (quick settings), followed by displayd and the updater as well.
    ("power.mode", "shell + displayd + updated"),
    // The notification service decides for each notification how it is shown and whether it is
    // heard (`ultar-notifyd` `rules.rs`), "do not disturb" by hand and by the clock included;
    // the shells and the lock screens follow what it says.
    ("notifications.do_not_disturb", "notifyd + shell"),
    ("notifications.dnd_schedule.enabled", "notifyd"),
    ("notifications.dnd_schedule.start", "notifyd"),
    ("notifications.dnd_schedule.end", "notifyd"),
    ("notifications.lock_screen.show", "notifyd + lock"),
    ("notifications.lock_screen.show_content", "notifyd + lock"),
    // for each app on its own page ([`crate::view::notify_app`]), never as a row of the panel
    ("notifications.app.<id>.enabled", "notifyd"),
    ("notifications.app.<id>.banner", "notifyd + shell"),
    ("notifications.app.<id>.sound", "notifyd"),
    ("notifications.app.<id>.lock_screen", "notifyd + lock"),
    ("notifications.app.<id>.important", "notifyd"),
    // The phone shell follows the location switch (the desktop has no location source).
    ("privacy.location", "phone shell"),
    // the camera service: off, no app gets pictures and `camera.prepare` says there is no
    // camera; on, the person's per-app answers decide again (OFFEN-PLAN 11.12)
    ("privacy.camera", "ultar-camerad"),
    // the sound server: off, nobody records, a call sends silence (OFFEN-PLAN 11.12)
    ("privacy.microphone", "ultar-audiod"),
    // The on-screen keyboard (ultar-osk) follows these: when it appears (automatic without
    // a hardware keyboard, always, never; the accessibility switch shows it always), word
    // suggestions and autocorrect.
    ("keyboard.on_screen", "osk"),
    ("keyboard.suggestions", "osk"),
    ("keyboard.autocorrect", "osk"),
    ("accessibility.on_screen_keyboard", "osk"),
    // ultar-llm-bus starts and stops the model service with it (`init.switch`) and lets
    // the largest installed model of the chosen size answer (`assistant.model`).
    ("assistant.enabled", "llm-bus"),
    ("assistant.model", "llm-bus"),
    // ultar-llm-bus checks the folder and passes it to the model service, which reads it
    // with every model search (`/run/ultar/llmbus/model-place`).
    ("assistant.model_place", "llm-bus + llm"),
    // The helper (ultar-agentd) follows these: whether it acts, which areas it reaches,
    // how long the list of what it did is kept, whether it may see the screen when asked
    // (with the person's consent in the system dialog, through the capture service), and
    // whether suspicious links in the model's answers are warned about.
    ("assistant.act", "agentd + shell"),
    ("assistant.see_screen", "agentd"),
    // the helper's figure over every window (HL-1)
    ("assistant.figure", "shell"),
    ("assistant.glow", "shell"),
    ("assistant.suggest", "agentd"),
    ("assistant.check_links", "agentd"),
    ("assistant.reach.apps", "agentd"),
    ("assistant.reach.settings", "agentd"),
    ("assistant.reach.network", "agentd"),
    ("assistant.reach.sound", "agentd"),
    ("assistant.reach.screen", "agentd"),
    ("assistant.reach.notifications", "agentd"),
    ("assistant.reach.storage", "agentd"),
    ("assistant.reach.documents", "agentd"),
    ("assistant.reach.devices", "agentd"),
    ("assistant.reach.power", "agentd"),
    ("assistant.history_days", "agentd"),
    // displayd passes these to the compositor (`Request::ConfigurePointer`,
    // `Request::ConfigureKeyRepeat`).
    ("pointer.speed", "compositor"),
    ("pointer.natural_scroll", "compositor"),
    // displayd passes these to the compositor too (`Request::ConfigurePointer`): the
    // button swap, the acceleration profile, the cursor size (a large pointer forces at
    // least `large`) and the double-click time, which the shell and this window follow
    // in their own widgets as well.
    ("pointer.primary_button", "compositor"),
    ("pointer.acceleration", "compositor"),
    ("pointer.size", "compositor"),
    ("accessibility.large_pointer", "compositor"),
    ("accessibility.double_click_ms", "compositor"),
    // displayd passes the accessibility view to the compositor as well
    // (`Request::ConfigureVisual`): the magnifier scales the output around the
    // pointer, the colour filter is a final colour matrix over every pixel.
    ("accessibility.zoom", "compositor"),
    ("accessibility.zoom_percent", "compositor"),
    ("accessibility.colour_filter", "compositor"),
    // the sound server ultar-audiod reads it at start and on `settings.changed`; its mixer puts
    // both channels into every speaker, for every stream (browser, calls, prompts).
    ("accessibility.mono_audio", "audiod"),
    ("keyboard.repeat.enabled", "compositor"),
    ("keyboard.repeat.delay_ms", "compositor"),
    ("keyboard.repeat.per_second", "compositor"),
    // displayd passes the keyboard helpers and the compose key to the compositor too
    // (`Request::ConfigureKeyHelpers`): sticky, slow, bounce and mouse keys and the compose
    // key in the compositor's key input path.
    ("accessibility.sticky_keys", "compositor"),
    ("accessibility.slow_keys", "compositor"),
    ("accessibility.bounce_keys", "compositor"),
    ("accessibility.mouse_keys", "compositor"),
    ("keyboard.compose_key", "compositor"),
    // A resting pointer clicks (`Request::ConfigureDwell`).
    ("accessibility.dwell_click", "displayd + compositor"),
    // displayd passes these to the compositor too (`Request::ConfigureKeyboard`): the keys
    // that switch the input language and whether every window keeps its own.
    ("keyboard.switch_shortcut", "compositor"),
    ("keyboard.per_window", "compositor"),
    // The shell gives the compositor the input languages of the Keyboard page (they win
    // over the region's layouts when there are any); the sign-in reads the same list.
    ("keyboard.input_languages", "shell"),
    // The shell (bar, sheets, lock screen) and this window follow these.
    ("accessibility.large_text", "shell"),
    ("accessibility.high_contrast", "shell"),
    ("accessibility.reduce_motion", "shell"),
    // The shell flashes the screen when a notification alerts (visual_alert,
    // through the compositor's `Request::VisualAlert`) and keeps an accessibility
    // button in the quick settings that opens this page (show_in_bar).
    ("accessibility.visual_alert", "shell"),
    ("accessibility.show_in_bar", "shell"),
    // The screen reader reads whatever has the keys, at this speed.
    ("accessibility.screen_reader", "reader"),
    ("accessibility.reader_rate", "reader"),
    // The search of the shell's overview (model/search.rs `Sources`, read at start and on
    // settings.changed); the characters come from the shell's own table (model/characters.rs),
    // the history is kept beside the shell per person (model/history.rs); off deletes it.
    ("search.source.apps", "shell"),
    ("search.source.settings", "shell"),
    ("search.source.calculator", "shell"),
    ("search.source.commands", "shell"),
    ("search.source.characters", "shell"),
    // The names of the files in the person's areas (model/file_search.rs): walked on a worker
    // with the files group the shell reads the desktop folder with, bounded in names, depth
    // and time; off forgets them. `search.file_places`: only the chosen folders of those areas.
    ("search.source.files", "shell"),
    ("search.file_places", "shell"),
    // Store results: the Store publishes its verified catalogue in its publish directory
    // (launcher `publishers`), the shell reads it and checks the signature again.
    ("search.source.store", "shell + Store"),
    ("search.history", "shell"),
    ("search.arabic_variants", "shell"),
    // The Store (apps/ultar-store) follows updates.auto_apps: it installs available app
    // updates by itself under the shared updates.metered / updates.window.* rules (the
    // system updater installs only system images). Off = only offer updates.
    ("updates.auto_apps", "store"),
    // The update service (ultar-updated) maps these onto its policy under the ceiling of
    // /etc/ultar/update.conf, notifies through notifyd and offers updates from a plugged-in
    // drive.
    ("updates.auto_system", "updated"),
    ("updates.window.from", "updated"),
    ("updates.window.until", "updated"),
    ("updates.channel", "updated"),
    ("updates.metered", "updated"),
    ("updates.offline_usb", "updated"),
    ("updates.notify", "updated"),
    // The launcher resolves a link/file through the default apps (and offers the installed
    // apps that declare each kind as the choices); it starts the autostart list after sign-in.
    ("apps.default.web", "launcher"),
    ("apps.default.mail", "launcher"),
    ("apps.default.calendar", "launcher"),
    ("apps.default.music", "launcher"),
    ("apps.default.video", "launcher"),
    ("apps.default.photos", "launcher"),
    ("apps.default.documents", "launcher"),
    ("apps.autostart", "launcher"),
    // The shell asks, opens Files, or does nothing when a drive with media is plugged in.
    ("apps.removable_media", "shell"),
    // The volume service (ultar-volumed) follows these: it warns once when the data
    // partition runs low and offers a drive with a "Mount" button when automount is off.
    ("storage.low_space_percent", "volumed"),
    ("storage.automount", "volumed"),
    // The launcher owns the person's file areas and cleans their downloads folder once a
    // day (the volume service handles untrusted USB file systems and must not reach them).
    ("storage.clean_downloads", "launcher"),
    ("storage.clean_downloads_days", "launcher"),
    // The lock screen (ultar-lock) follows these: the user list at the sign-in,
    // automatic sign-in at a fresh start, the parental time window (the session
    // service ends open sessions at its end), and the emergency panel on the cover
    // with its call (the call service dials the number itself) and SOS light.
    ("users.list_on_login", "lock"),
    ("users.parental", "lock + sessiond"),
    ("users.parental.from", "lock + sessiond"),
    ("users.parental.until", "lock + sessiond"),
    ("emergency.on_lock_screen", "lock"),
    ("emergency.contact_name", "lock"),
    ("emergency.contact_phone", "lock"),
    ("emergency.medical", "lock"),
    ("emergency.number", "calld + lock"),
    ("emergency.sos_light", "lock"),
    // The Users page of this app proposes the configured kind when adding a user.
    ("users.new_kind", "settings"),
    // This app lists the planned settings too while it is on.
    (SHOW_PLANNED, "settings"),
];

/// Choices of a row that takes effect which nothing follows yet: they are not offered.
const NOT_OFFERED: &[(&str, &str)] = &[("appearance.wallpaper.mode", "slideshow")];

/// Leaves out of `panels` the choices nothing follows ([`NOT_OFFERED`]).
pub fn offer_what_works(panels: &mut [PanelInfo]) {
    for item in panels.iter_mut().flat_map(|p| p.items.iter_mut()) {
        let key = item.key.clone();
        if let ItemKind::Choice { choices } = &mut item.kind {
            choices.retain(|c| !NOT_OFFERED.contains(&(key.as_str(), c.id.as_str())));
        }
    }
}

/// `true` when changing `key` of `panel` has an effect in this version.
pub fn takes_effect(panel: &str, key: &str) -> bool {
    !CHECKED_PANELS.contains(&panel) || WIRED.iter().any(|(wired, _)| *wired == key)
}

/// Whether the developer option [`SHOW_PLANNED`] is on in the listed `panels`.
pub fn show_planned(panels: &[PanelInfo]) -> bool {
    panels
        .iter()
        .flat_map(|p| p.items.iter())
        .any(|i| i.key == SHOW_PLANNED && i.value == SettingValue::Flag(true))
}

/// The rows of `panel` a page shows, with their index in the panel: every row that takes
/// effect, and with `planned` also those nothing follows yet (never templates).
pub fn shown_rows(panel: &PanelInfo, planned: bool) -> Vec<(usize, &ItemInfo)> {
    panel
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| !i.template && !i.key.starts_with(PER_APP))
        .filter(|(_, i)| planned || takes_effect(&panel.id, &i.key))
        .collect()
}

#[cfg(test)]
mod tests {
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
            "printers.paper",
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
        ] {
            assert!(takes_effect(panel(key), key), "{key}");
        }
        // nothing follows these yet: the row says so instead of only storing a value
        for key in [
            // one system picture; the own one comes from the picture viewer; no single meaning
            "appearance.wallpaper.picture",
            "appearance.wallpaper.custom_path",
            "appearance.icon_size",
            "region.format.numbers",
            "power.lid_action",
            "windows.snap_suggest",
            "dock.position",
            "datetime.timezone.automatic",
        ] {
            assert!(!takes_effect(panel(key), key), "{key}");
        }
        // the displays and the account are followed as a whole
        assert!(takes_effect("display", "display.night_light.schedule"));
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
}
