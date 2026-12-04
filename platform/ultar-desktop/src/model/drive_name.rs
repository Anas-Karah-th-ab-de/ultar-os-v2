//! The name the shell shows for a drive (desktop icon, dock tile, notice): the file
//! system's label; without one what it is and how big ("USB drive 28.9 GB"), never the
//! kernel's name of the partition (`usb0-0`, `nvme0n1-2048`).

use ultar_bus::messages::volumes::{DriveKind, Mounted};
use ultar_i18n::units::format_size;
use ultar_i18n::{Arg, Translator};

/// The shown name of `drive` in the translator's language.
pub fn drive_name(drive: &Mounted, tr: &Translator) -> String {
    let label = drive.label.trim();
    if !label.is_empty() {
        return label.to_owned();
    }
    let (key, plain) = match drive.kind {
        DriveKind::Usb => ("desk.drive.usb", "desk.drive.usb.plain"),
        DriveKind::Card => ("desk.drive.card", "desk.drive.card.plain"),
        DriveKind::Disk => ("desk.drive.disk", "desk.drive.disk.plain"),
    };
    if drive.size_bytes == 0 {
        return tr.t(plain).into_owned();
    }
    let size = format_size(drive.size_bytes, tr);
    tr.t_args(key, &[("size", Arg::Str(&size))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    fn drive(kind: DriveKind, label: &str, size_bytes: u64) -> Mounted {
        Mounted {
            id: "kern:usb0-0".into(),
            name: "usb0-0".into(),
            uri: "file:///media/usb0-0".into(),
            kind,
            label: label.into(),
            size_bytes,
            ..Mounted::default()
        }
    }

    #[test]
    fn the_label_comes_first() {
        let tr = crate::i18n::translator_or_keys(Lang::Ar);
        assert_eq!(
            drive_name(&drive(DriveKind::Usb, "STICK", 1 << 30), &tr),
            "STICK"
        );
    }

    #[test]
    fn without_a_label_kind_and_size_in_each_language() {
        let stick = drive(DriveKind::Usb, "", 32 << 30);
        let card = drive(DriveKind::Card, " ", 0);
        let tr = |lang| crate::i18n::translator_or_keys(lang);
        assert_eq!(
            drive_name(&stick, &tr(Lang::Ar)),
            "ذاكرة USB بسعة 32.0 غيغابايت"
        );
        assert_eq!(drive_name(&stick, &tr(Lang::En)), "USB drive 32.0 GB");
        assert_eq!(drive_name(&stick, &tr(Lang::De)), "USB-Speicher 32,0 GB");
        assert_eq!(drive_name(&card, &tr(Lang::Ar)), "بطاقة ذاكرة");
        assert_eq!(drive_name(&card, &tr(Lang::En)), "Memory card");
        assert_eq!(drive_name(&card, &tr(Lang::De)), "Speicherkarte");
        // never the kernel's partition name
        assert!(!drive_name(&stick, &tr(Lang::En)).contains("usb0"));
    }
}
