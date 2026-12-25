//! The settings of the schema nothing follows, and why. Their rows are not shown (only with the
//! developer option, disabled: [`crate::wired::SHOW_PLANNED`]). Every setting is either followed
//! ([`crate::wired::WIRED`]) or stands here – there is no third kind: a row that only stores a
//! value (`tools/settings-e2e/tests/every_setting.rs`). A key that ends in `.` stands for
//! everything below it.

/// Key and reason.
pub const NOT_OFFERED: &[(&str, &str)] = &[
    // look
    (
        ultar_look::keys::ICON_SIZE,
        "desktop.icons.size and dock.size say it already",
    ),
    (ultar_look::keys::WALLPAPER_PICTURE, "one system picture"),
    (
        ultar_look::keys::WALLPAPER_CUSTOM_PATH,
        "Pictures hands the picture itself to the shell",
    ),
    (
        ultar_look::keys::WALLPAPER_SLIDESHOW_FOLDER,
        "the shell shows one picture, not a series",
    ),
    (
        ultar_look::keys::WALLPAPER_SLIDESHOW_MINUTES,
        "the shell shows one picture, not a series",
    ),
    (
        "colour.profile",
        "each display has its own on the Displays page",
    ),
    (
        "colour.intent",
        "a profile of a matrix and curves knows only one way",
    ),
    (
        "colour.calibration_reminder_days",
        "no measuring device is supported",
    ),
    // displays
    (
        "display.auto_brightness",
        "the kernel reports no light sensor",
    ),
    (
        "display.lid_close_with_external",
        "the kernel reports no lid and cannot put the device to sleep",
    ),
    (
        "display.<id>.variable_refresh",
        "no display driver changes the rate from frame to frame",
    ),
    (
        "display.<id>.hdr",
        "the picture has eight bits per colour; its row says so",
    ),
    (
        "display.<id>.overscan",
        "every display shows the whole picture",
    ),
    // bar and windows
    ("dock.position", "no upright dock"),
    // region
    (
        "region.format.currency",
        "no program of the system writes amounts of money",
    ),
    (
        "region.format.measurement",
        "no program of the system writes lengths or weights",
    ),
    ("region.format.paper", "printers.paper says it"),
    (
        "datetime.timezone.automatic",
        "the device does not know where it is",
    ),
    // power
    (
        "power.suspend_after_ac",
        "the kernel cannot put the device to sleep",
    ),
    (
        "power.suspend_after_battery",
        "the kernel cannot put the device to sleep",
    ),
    (
        "privacy.lock.on_suspend",
        "the kernel cannot put the device to sleep",
    ),
    (
        "power.charge_limit.",
        "no driver reaches the charge controller",
    ),
    ("power.lid_action", "the kernel reports no lid"),
    ("power.button_action", "the power button reaches no program"),
    (
        "emergency.power_presses",
        "the power button reaches no program",
    ),
    (
        "emergency.key_escape",
        "the power and volume keys reach no program as a pair",
    ),
    // privacy
    (
        "privacy.network",
        "airplane mode and the rules of each app switch the ways out",
    ),
    ("privacy.sensors", "no service hands sensors to apps"),
    (
        "privacy.tracker_blocking",
        "the browser has its own switch; no list for the rest",
    ),
    (
        "privacy.diagnostics",
        "nothing is sent, so there is nothing to switch off",
    ),
    (
        "privacy.allow_unsigned_packages",
        "a package without a signature is never installed",
    ),
    // devices
    (
        "pointer.touchpad.",
        "the kernel does not tell touchpads apart",
    ),
    (
        "printers.discover",
        "only the person adds a printer; the print dialog searches",
    ),
    ("printers.scan_resolution", "no service reaches a scanner"),
    (
        "mobile.",
        "no modem on the Ultar kernel; the calls of the modem service are the page's",
    ),
    // sharing with others: the person's own devices are the mesh page's
    (
        "sharing.device_name",
        "nothing announces the device to strangers",
    ),
    (
        "sharing.visible",
        "nothing announces the device to strangers",
    ),
    ("sharing.networks", "nothing is shared in the home network"),
    ("sharing.files", "no file server is shipped"),
    ("sharing.files.", "no file server is shipped"),
    ("sharing.media", "no media server is shipped"),
    ("sharing.screen", "no remote desktop server is shipped"),
    (
        "mesh.",
        "the mesh page asks the device service itself (mesh.set_enabled, mesh.set_rights)",
    ),
    // people
    (
        "users.guest",
        "one person at a time: a guest would sit in somebody's files",
    ),
    (
        "users.auto_login",
        "each person's own switch on the Users page replaced it",
    ),
    // storage and backup
    (
        "storage.trim",
        "the kernel's file systems cannot discard blocks",
    ),
    (
        "storage.clean_old_updates",
        "the updater keeps only the version to go back to",
    ),
    (
        "backup.target",
        "the app Backup asks for the drive when a backup is set up; no share, no account",
    ),
    (
        "backup.target_path",
        "the app Backup makes its own folder on the drive",
    ),
    ("backup.folders", "the app Backup lists what is backed up"),
    ("backup.encrypted", "a backup is always encrypted"),
    // apps and helper
    (
        "apps.install_selection",
        "the installer's; later apps come from the Store",
    ),
    (
        "apps.right.",
        "each app's page asks the launcher itself (launcher.grant, launcher.revoke)",
    ),
    (
        "assistant.voice",
        "the voice page asks the voice service itself (voice.*)",
    ),
    (
        "assistant.wake_word",
        "the voice page asks the voice service itself (voice.*)",
    ),
    (
        "assistant.wake_phrase",
        "the voice page asks the voice service itself (voice.*)",
    ),
    ("cells.", "cells for other systems are set up by the Store"),
];

/// Why the setting `key` is not offered (`None`: it is).
pub fn why(key: &str) -> Option<&'static str> {
    let named = |entry: &str| match entry.ends_with('.') {
        true => key.starts_with(entry),
        false => key == entry,
    };
    NOT_OFFERED
        .iter()
        .find(|(entry, _)| named(entry))
        .map(|(_, why)| *why)
}
