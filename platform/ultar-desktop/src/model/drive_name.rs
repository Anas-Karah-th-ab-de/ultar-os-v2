//! The name the shell shows for a drive (desktop icon, dock tile, notice): the one every app shows
//! (`ultar_i18n::units::drive_name`), never the kernel's name of the partition.

use ultar_bus::messages::volumes::Mounted;
use ultar_i18n::{units, Translator};

/// The shown name of `drive` in the translator's language.
pub fn drive_name(drive: &Mounted, tr: &Translator) -> String {
    units::drive_name(drive.kind.word(), &drive.label, drive.size_bytes, tr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::volumes::DriveKind;
    use ultar_i18n::Lang;

    #[test]
    fn never_the_kernels_name_of_the_partition() {
        let drive = |label: &str| Mounted {
            id: "kern:usb0-0".into(),
            name: "usb0-0".into(),
            kind: DriveKind::Usb,
            label: label.into(),
            size_bytes: 32 << 30,
            ..Mounted::default()
        };
        for lang in [Lang::Ar, Lang::De, Lang::En] {
            let tr = crate::i18n::translator_or_keys(lang);
            let name = drive_name(&drive(""), &tr);
            assert!(name.contains("USB") && name.contains("32"), "{name}");
            assert!(!name.contains("usb0") && !name.contains("drive."), "{name}");
            assert_eq!(drive_name(&drive("STICK"), &tr), "STICK");
        }
    }
}
