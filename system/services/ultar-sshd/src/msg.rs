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
    "rechtsklick",
    "wischen",
    "swipe",
    "text",
    "taste",
    "key",
    "oeffne",
    "öffne",
    "open",
    "helfer",
    "rollen",
    "scroll",
    "zustand",
    "state",
    "lesen",
];
/// The shell's bus socket: the remote control acts with the shell's identity (`system.shell`).
pub const BUS_OBERFLAECHE: &str = "/run/ultar/bus/desktop.sock";
/// The service manager's control socket (the table of `ultar-ctl status`).
pub const DIENSTE: &str = "/run/ultar/ctl.sock";
/// Fixed place of every screenshot of `bildschirm` (the answer names it with the size).
pub const FOTO_FEST: &str = "/tmp/bildschirm.png";
/// Marks an answer that went through the input devices (Ultar kernel), not the surface remote.
pub const EINGABEGERAET: &str = " (Eingabegerät)";
/// Answer of `oeffne`.
pub const GEOEFFNET: &str = "geöffnet:";
/// Neither the surface remote, the phone surface nor the shell's bus is there.
pub const OBERFLAECHE_FEHLT: &str = "Oberfläche läuft nicht";
/// `helfer` without the surface remote.
pub const HELFER_FEHLT: &str = "Fernbedienung der Oberfläche nicht erreichbar";
/// A character that no keyboard layout of the device can type (followed by its code point).
pub const KEIN_WEG: &str = "kein Tastenweg für das Zeichen";
/// Unknown key name (followed by the name).
pub const TASTATUR_HINWEIS: &str = "unbekannte Taste (enter, zurueck, loeschen, lauter, leiser, tab, hoch, runter, links, rechts, home, ein, f1–f12, entf, ende, bildauf, bildab, leer; Kombination mit strg/alt/altgr/umschalt/super und „+“, z. B. strg+alt+t, alt+links, super):";
/// The German spelling of `oeffne`.
pub const OEFFNE: &str = "öffne";
