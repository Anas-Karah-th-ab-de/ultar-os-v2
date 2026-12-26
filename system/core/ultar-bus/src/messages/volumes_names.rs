//! What a drive is called where only the kernel's word for it is at hand: its folder in an address
//! (`files://removable/<folder>/…`), below an app's `/areas/removable`, in a stored path; the
//! name of a whole disk.
//!
//! `usb0-2048` says nothing to a person. They know the drive by its label, or by what it is and
//! how big – the name `ultar_i18n::units::drive_name` makes of what the drive service tells, the
//! same everywhere.

use super::volumes::{DriveKind, Mounted, Space, VolumesState};
use crate::doc_service::decoded;
use ultar_i18n::numbers::format_uint;
use ultar_i18n::units::drive_name;
use ultar_i18n::Translator;

/// What kind a whole disk is by the name its driver in the Ultar kernel gave it: `usb0`, `ext0`
/// (put in while the system ran), `sd0`; `nvme0n1`, `sata0` and every other name is built in.
fn kind_of_disk(name: &str) -> DriveKind {
    let numbered = |stem: &str| {
        let number = name.strip_prefix(stem).unwrap_or_default();
        !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
    };
    match () {
        () if numbered("usb") || numbered("ext") => DriveKind::Usb,
        () if numbered("sd") => DriveKind::Card,
        () => DriveKind::Disk,
    }
}

/// What kind the drive in `folder` is as far as the folder tells: `<disk>-<first sector>` is the
/// kernel's word for a partition. Anything else is a USB drive, that is what people put in.
pub fn kind_in(folder: &str) -> DriveKind {
    match folder.rsplit_once('-') {
        Some((disk, first)) if first.parse::<u64>().is_ok() => kind_of_disk(disk),
        _ => DriveKind::Usb,
    }
}

/// What the drive in `folder` is called when nobody tells of it: it was pulled out, or the drive
/// service has not spoken yet.
pub fn some_drive(folder: &str, tr: &Translator) -> String {
    drive_name(kind_in(folder).word(), "", 0, tr)
}

impl Mounted {
    /// The folder its files are in: the last part of [`Self::uri`], percent signs undone.
    pub fn folder(&self) -> String {
        let last = self.uri.trim_end_matches('/').rsplit('/').next();
        let last = last.unwrap_or_default();
        decoded(last).unwrap_or_else(|| last.to_owned())
    }

    /// The name it is shown with.
    pub fn called(&self, tr: &Translator) -> String {
        drive_name(self.kind.word(), &self.label, self.size_bytes, tr)
    }
}

/// The folder below `/media` in the id of a drive the Ultar kernel mounted itself.
fn folder_in(id: &str) -> Option<&str> {
    id.strip_prefix("kern:")
}

impl Space {
    /// The folder below `/media` its files are in, where the Ultar kernel mounted it itself.
    pub fn folder(&self) -> Option<&str> {
        folder_in(&self.id)
    }
}

impl VolumesState {
    /// The person's drive whose files are in `folder`.
    pub fn at(&self, folder: &str) -> Option<&Mounted> {
        self.mounted.iter().find(|drive| drive.folder() == folder)
    }

    /// Whether `folder` is a partition a computer starts from ([`VolumesState::boot`]): there is
    /// nothing of the person's in it.
    pub fn starts_from(&self, folder: &str) -> bool {
        self.boot.iter().any(|drive| drive.folder() == folder)
    }

    /// The person's drive that `which` means: its folder, or its id ([`Mounted::id`]).
    pub fn meant(&self, which: &str) -> Option<&Mounted> {
        let by_id = || self.mounted.iter().find(|drive| drive.id == which);
        self.at(which).or_else(by_id)
    }

    /// What the drive is called that `which` means (its folder or its id).
    pub fn called(&self, which: &str, tr: &Translator) -> String {
        match self.meant(which) {
            Some(drive) => drive.called(tr),
            None => some_drive(folder_in(which).unwrap_or(which), tr),
        }
    }
}

/// What the whole disks `names` are called where nothing but the kernel's names of them is known:
/// what each is, with a number when there are more of that kind; in the order of `names`.
pub fn disks_called(names: &[&str], tr: &Translator) -> Vec<String> {
    let kinds: Vec<DriveKind> = names.iter().map(|name| kind_of_disk(name)).collect();
    let count = |kinds: &[DriveKind], kind| kinds.iter().filter(|k| **k == kind).count();
    let one = |(at, kind): (usize, &DriveKind)| {
        let name = drive_name(kind.word(), "", 0, tr);
        if count(&kinds, *kind) == 1 {
            return name;
        }
        let number = count(&kinds[..=at], *kind) as u64;
        format!("{name} {}", format_uint(number, tr.lang()))
    };
    kinds.iter().enumerate().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::super::volumes::INTERNAL;
    use super::*;
    use ultar_i18n::Lang;

    fn drive(uri: &str, label: &str, kind: DriveKind) -> Mounted {
        Mounted {
            id: uri.trim_end_matches('/').replace("file:///media/", "kern:"),
            uri: uri.into(),
            label: label.into(),
            kind,
            size_bytes: 32 << 30,
            ..Mounted::default()
        }
    }

    #[test]
    fn a_folder_leads_to_the_name_the_person_knows() {
        let state = VolumesState {
            mounted: vec![
                drive("file:///media/usb0-2048", "FOTOS", DriveKind::Usb),
                drive("file:///media/sd0-8192/", "", DriveKind::Card),
                drive("file:///media/nvme0n1-2048", "", DriveKind::Disk),
            ],
            boot: vec![drive("file:///media/usb0-34", "EFI", DriveKind::Usb)],
            ..VolumesState::default()
        };
        let tr = Translator::new(Lang::En);
        let name = |which: &str| state.called(which, &tr);
        assert_eq!(name("usb0-2048"), "FOTOS");
        assert_eq!(name("sd0-8192"), "Memory card 32.0 GB");
        assert_eq!(name("nvme0n1-2048"), "Disk 32.0 GB");
        // pulled out, never told of, or nothing of the person's
        for (other, kind) in [
            ("usb7-0", "USB drive"),
            ("usb0-34", "USB drive"),
            ("sd3-8192", "Memory card"),
            ("nvme1n1-2048", "Disk"),
            ("kern:nvme1n1-2048", "Disk"),
            ("KM-USB", "USB drive"),
            ("sdb1", "USB drive"),
            ("", "USB drive"),
        ] {
            assert_eq!(name(other), kind, "{other}");
        }
        let starts = |folder: &str| state.starts_from(folder);
        assert!(starts("usb0-34") && !starts("usb0-2048") && !starts("usb7-0"));
        // the id is another word for it (`volumes.eject`)
        assert_eq!(name("kern:sd0-8192"), "Memory card 32.0 GB");
        assert!(state.meant("kern:sd0-8192").is_some() && state.at("kern:sd0-8192").is_none());
    }

    #[test]
    fn a_whole_disk_is_called_by_what_it_is() {
        let tr = Translator::new(Lang::En);
        let called = |names: &[&str]| disks_called(names, &tr);
        assert_eq!(called(&["nvme0n1", "usb0"]), ["Disk", "USB drive"]);
        let many = ["nvme0n1", "sd0", "usb0", "sata0", "ext12", "sda", "usb"];
        let expected = [
            "Disk 1",
            "Memory card",
            "USB drive 1",
            "Disk 2",
            "USB drive 2",
            "Disk 3",
            "Disk 4",
        ];
        assert_eq!(called(&many), expected);
        assert!(called(&[]).is_empty());
    }

    #[test]
    fn the_folder_is_the_last_part_of_the_address() {
        let folder = |uri: &str| drive(uri, "", DriveKind::Usb).folder();
        assert_eq!(folder("file:///run/m/Meine%20Platte/"), "Meine Platte");
        assert_eq!(folder("file:///run/m/100%"), "100%");
        assert_eq!(folder("file:///media/usb0-2048"), "usb0-2048");
        assert_eq!(folder(""), "");
        let place = |id: &str| Space {
            id: id.into(),
            ..Space::default()
        };
        assert_eq!(place("kern:usb0-2048").folder(), Some("usb0-2048"));
        assert_eq!(place("sdb1").folder(), None);
        assert_eq!(place(INTERNAL).folder(), None);
    }
}
