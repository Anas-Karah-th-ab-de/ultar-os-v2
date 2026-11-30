//! Texts and fixed places of the developer access that are not shell output of a program (the
//! message module of ultar-check).

/// Answer to a remote-control command while the switch is off.
pub const FERN_AUS: &str = "Fernsteuerung ist aus: Einstellungen › Freigabe › „Fernsteuerung für Entwickler“ einschalten (sharing.remote_control)";
/// Fernbild: the page knows no such request.
pub const FERNBILD_FEHLT: &str = "unbekannte Anfrage";
/// The system settings file of `ultar-settingsd` (the remote-control switch is read from it on every command).
pub const EINSTELLUNGEN: &str = "/data/ultar/settings/system.toml";
/// The commands that see or steer the screen (allowed only with the remote-control switch on).
pub const STEUER_BEFEHLE: &[&str] = &[
    "bildschirm",
    "foto",
    "screenshot",
    "tippen",
    "tap",
    "wischen",
    "swipe",
    "text",
    "taste",
    "key",
    "oeffne",
    "öffne",
    "open",
    "helfer",
];
