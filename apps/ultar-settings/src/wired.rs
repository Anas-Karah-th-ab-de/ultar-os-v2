//! Which settings of the panels added for DESKTOP-SPEC §8/§12.3 a service puts into effect
//! today. A row whose setting nothing follows yet is not shown (UI-UMBAU B4, rule R2): only
//! with the developer option [`SHOW_PLANNED`] on does it appear, disabled with the note "not
//! yet available in this version"; why it waits stands in [`crate::not_offered`]
//! (docs/archiv/integration/settings-wiring.md).

use ultar_bus::messages::settings::{ItemInfo, ItemKind, PanelInfo, SettingValue};

/// The developer option (Sharing, beside the developer access) that also lists the planned
/// settings nothing follows yet.
pub const SHOW_PLANNED: &str = "developer.show_planned_settings";

/// The panels this rule applies to. Of the ten panels of the first seed, the account is
/// followed by the account service as a whole; the other nine are checked row by row (many of
/// their rows only stored a value before – now each row either takes effect at once or says
/// that it waits).
pub const CHECKED_PANELS: [&str; 27] = [
    "network",
    "display",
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
    // what the person's other devices call this one: the mesh follows it and tells them at once
    ("sharing.device_name", "ultar-mesh"),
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
    // The clock of the bar and of the lock screen: the zone (with summer time), seconds,
    // weekday, date and the Hijri date.
    // … and handed to every app as ULTAR_ZONE: file names of the camera, dates in Files
    ("datetime.timezone.name", "shell + lock + launcher"),
    ("bar.clock.show_seconds", "shell"),
    // How the person reads dates, times and numbers (`ultar_i18n::session`): 12 or 24 hours, the
    // first day of the week, the order of day, month and year, the names of the months, the
    // Hijri date and the signs in numbers. The shells, the lock screens and this window follow
    // at once, the launcher hands it to every app it starts.
    (
        "datetime.clock_format",
        "shell + lock + launcher + settings",
    ),
    ("region.first_weekday", "shell + launcher"),
    ("region.format.date", "launcher + settings"),
    ("region.month_names", "shell + lock + launcher + settings"),
    ("region.calendar", "shell + lock + launcher"),
    ("region.format.numbers", "shell + launcher + settings"),
    // A clock chip that keeps the local time for another system on the device: the network
    // service puts the clock right once per start (`ultar-netd` `chip.rs`).
    ("datetime.hardware_clock", "netd"),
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
    (ultar_look::keys::WALLPAPER_MODE, "shell"),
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
    (
        "windows.snap_suggest",
        "displayd + compositor, desktop shell",
    ),
    ("windows.focus_mode", "displayd + compositor"),
    ("windows.hot_corner", "displayd + compositor"),
    (
        "windows.switch_current_workspace_only",
        "displayd + compositor",
    ),
    ("workspaces.mode", "displayd + compositor + shell"),
    ("workspaces.count", "displayd + compositor"),
    ("workspaces.primary_display_only", "displayd + compositor"),
    // The clock from the network: the network service asks a time server once the internet
    // is reached and every six hours, and sets the clock when it is off.
    ("datetime.automatic", "netd"),
    // IPv6 on or off: the network service switches the kernel (`ultar-netd` `ipv6.rs`).
    ("network.ipv6", "netd"),
    // The Wi-Fi card may be an access point of the hotspot (`ultar-netd` `hotspot/air.rs`).
    ("developer.wifi_hotspot", "netd"),
    // A connection moves on to a better access point of its network (`ultar-netd` `wifi/roam.rs`).
    ("developer.wifi_roaming", "netd"),
    // The Wi-Fi card saves power, keeps to the rules of the country (`ultar-netd` `wifi/care.rs`).
    ("developer.wifi_power_save", "netd"),
    ("developer.wifi_country", "netd"),
    // The energy mode: the power service puts the profile in effect into `power.state` (the
    // network service weighs its ways with it) and has init tell the kernel what the
    // processor's cores prefer. At a low battery it saves by itself.
    ("power.mode", "powerd + init + netd + shell"),
    ("power.auto_saver.enabled", "powerd + shell"),
    ("power.auto_saver.percent", "powerd"),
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
    // least `large`) and the double-click time, which the shell and every window follow
    // in their own widgets as well (`Request::ConfigureAppEase`).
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
    // The shell (bar, sheets, lock screen), this window and every app window follow these
    // (displayd: `Request::ConfigureAppLook` and `ConfigureAppEase`).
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
    // Videos show their captions by themselves (the launcher tells the media player).
    ("accessibility.captions", "launcher + media"),
    // The files opened lately: the shell's search and start surface, the start page of Files, the
    // PDF reader's list. Off forgets them.
    ("privacy.file_history", "shell + launcher + files + pdf"),
    ("privacy.clipboard_history", "shell"),
    // The provider of time stamps for digital signatures: the signing service asks it for each
    // signature the person makes in the PDF reader.
    ("privacy.time_stamp", "docsignd + stampd"),
    ("bar.displays", "shell"),
    // the profile of each display (`display.<id>.color_profile`) is used or not
    ("colour.management", "displayd + compositor"),
    // The arrangement of the displays, each one's picture, the night light; the compositor puts
    // the windows back on a display that comes again (`state/homes.rs`).
    ("display.mode", "displayd"),
    ("display.mirror_displays", "displayd"),
    ("display.single_display", "displayd"),
    ("display.primary", "displayd"),
    ("display.<id>.position_x", "displayd"),
    ("display.<id>.position_y", "displayd"),
    ("display.<id>.resolution", "displayd"),
    ("display.<id>.scale", "displayd"),
    ("display.<id>.refresh_rate", "displayd"),
    ("display.<id>.orientation", "displayd"),
    ("display.<id>.color_profile", "displayd + compositor"),
    ("display.<id>.brightness", "displayd + compositor"),
    ("display.night_light.enabled", "displayd + shell"),
    ("display.night_light.schedule", "displayd"),
    ("display.night_light.start", "displayd"),
    ("display.night_light.end", "displayd"),
    ("display.night_light.temperature", "displayd"),
    ("display.remember_window_positions", "displayd + compositor"),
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
    // when the files are backed up by themselves (the app Backup's background program)
    ("backup.enabled", "ultar-backup"),
    ("backup.schedule", "ultar-backup"),
    ("backup.time", "ultar-backup"),
    ("backup.keep_versions", "ultar-backup"),
    ("storage.low_space_percent", "volumed"),
    ("storage.automount", "volumed"),
    // The launcher owns the person's file areas and cleans their downloads folder once a
    // day (the volume service handles untrusted USB file systems and must not reach them).
    ("storage.clean_downloads", "launcher"),
    ("storage.clean_downloads_days", "launcher"),
    // the trash and the caches of the apps that do not run, the same way (`autoclean.rs`)
    ("privacy.auto_clean.trash", "launcher"),
    ("privacy.auto_clean.temp", "launcher"),
    ("privacy.auto_clean.after_days", "launcher"),
    // The print dialog starts with the printer, the sides and the colour; the printer hears the
    // paper and the quality (`ultar-print` `wishes.rs`).
    ("printers.default", "printd + print dialog"),
    ("printers.duplex", "printd + print dialog"),
    ("printers.greyscale", "printd + print dialog"),
    ("printers.paper", "printd"),
    ("printers.quality", "printd"),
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
const WAITING: &[(&str, &str)] = &[(ultar_look::keys::WALLPAPER_MODE, "slideshow")];

/// Leaves out of `panels` the choices nothing follows ([`WAITING`]).
pub fn offer_what_works(panels: &mut [PanelInfo]) {
    for item in panels.iter_mut().flat_map(|p| p.items.iter_mut()) {
        let key = item.key.clone();
        if let ItemKind::Choice { choices } = &mut item.kind {
            choices.retain(|c| !WAITING.contains(&(key.as_str(), c.id.as_str())));
        }
    }
}

/// `true` when changing `key` of `panel` has an effect in this version. (`display.<id>.scale` is
/// the scale of every display.)
pub fn takes_effect(panel: &str, key: &str) -> bool {
    let named = |wired: &str| match wired.split_once("<id>") {
        Some((before, after)) => key.starts_with(before) && key.ends_with(after),
        None => key == wired,
    };
    !CHECKED_PANELS.contains(&panel) || WIRED.iter().any(|(wired, _)| named(wired))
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
#[path = "wired_tests.rs"]
mod tests;
