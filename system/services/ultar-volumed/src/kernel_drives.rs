//! The drives the Ultar kernel mounts itself below `/media`
//! (`docs/archiv/integration/kernel-fat-schreiben.md`): ejecting one takes the mount away (everything is
//! on the medium, `Busy` while a file on it is open), `volumes.mount` brings it back while it is
//! still put in (OFFEN-PLAN 9.9d). Only the drives the kernel writes – sticks and cards; the disks
//! of other systems beside this one stay.

use crate::service::{Mount, VolumeService};
use crate::state::KERN;
use crate::unlock::Locked;
use std::collections::BTreeMap;
use ultar_bus::messages::volumes::{EjectOutcome, Ejected, MountOutcome};
use ultar_hal::HalError;

/// A drive of the kernel's that a person ejected.
pub(crate) struct Taken {
    /// Who ejected it.
    owner: String,
    /// The drive as the state shows it.
    shown: Ejected,
}

/// The drives that are put in and not mounted: the person ejected them, or they are encrypted.
#[derive(Default)]
pub(crate) struct Gone {
    /// As this service had mounted them.
    pub(crate) own: BTreeMap<String, Mount>,
    /// The kernel's own drives, by the name of their folder below `/media`.
    pub(crate) kernel: BTreeMap<String, Taken>,
    /// The encrypted ones ([`crate::unlock`]).
    pub(crate) crypt: Locked,
}

impl VolumeService {
    /// `volumes.eject` for a drive of the kernel's; `None`: the id is none of those.
    pub(crate) fn eject_kernel(&mut self, id: &str) -> Option<EjectOutcome> {
        let name = id.strip_prefix(KERN)?;
        let owner = self.user.clone();
        let shown = self.state().mounted.into_iter().find(|m| m.id == id);
        let (Some(owner), Some(m)) = (owner, shown.filter(|m| !m.internal)) else {
            return Some(EjectOutcome::Unknown);
        };
        let at = self.root.join("media").join(name);
        let outcome = match self.drives.unmount(&at) {
            // a kernel that knows no such call answers without doing it: never "can be pulled out"
            Ok(()) if self.drives.kernel_mounts().iter().any(|n| n == name) => EjectOutcome::Failed,
            Ok(()) => {
                let shown = Ejected {
                    id: m.id,
                    name: m.name,
                    internal: false,
                    kind: m.kind,
                    label: m.label,
                    size_bytes: m.size_bytes,
                };
                self.ejected
                    .kernel
                    .insert(name.to_owned(), Taken { owner, shown });
                EjectOutcome::Done
            }
            Err(HalError::Busy) => EjectOutcome::Busy,
            Err(_) => EjectOutcome::Failed,
        };
        Some(outcome)
    }

    /// `volumes.mount` for a drive of the kernel's; `None`: the id is none of those.
    pub(crate) fn mount_kernel(&mut self, id: &str) -> Option<MountOutcome> {
        let name = id.strip_prefix(KERN)?;
        let mine =
            self.ejected.kernel.get(name).map(|t| Some(&t.owner)) == Some(self.user.as_ref());
        if !mine {
            return Some(MountOutcome::Unknown);
        }
        // its password is being asked for or tried: the kernel refuses, its node is open
        if self.ejected.crypt.asking.as_deref() == Some(id) {
            return Some(MountOutcome::Asked);
        }
        Some(match self.drives.mount_by_kernel(name) {
            Ok(()) => {
                self.ejected.kernel.remove(name);
                MountOutcome::Done
            }
            // encrypted: it opens with its password only
            Err(HalError::Rejected) => MountOutcome::Asked,
            // pulled out meanwhile
            Err(HalError::NotSupported) => {
                self.ejected.kernel.remove(name);
                MountOutcome::Unknown
            }
            Err(_) => MountOutcome::Failed,
        })
    }

    /// The kernel's drives the person in front ejected.
    pub(crate) fn taken_drives(&self) -> impl Iterator<Item = Ejected> + '_ {
        let mine = |t: &&Taken| Some(&t.owner) == self.user.as_ref();
        self.ejected
            .kernel
            .values()
            .filter(mine)
            .map(|t| t.shown.clone())
    }

    /// Drives that are mounted again without this service, or were pulled out, are no longer
    /// ejected.
    pub(crate) fn look_at_taken(&mut self, mounted: &[(String, bool)]) {
        let put_in = self.drives.kernel_ejected();
        self.ejected.kernel.retain(|name, _| {
            !mounted.iter().any(|(mounted, _)| mounted == name)
                && put_in.as_ref().is_none_or(|names| names.contains(name))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::volumes::DriveKind;

    /// The stick `usb0-0` as it is noted after amal ejected it; what is shown for it.
    fn taken_by_amal(s: &mut VolumeService) -> Ejected {
        let shown = Ejected {
            id: "kern:usb0-0".into(),
            name: "usb0-0".into(),
            kind: DriveKind::Usb,
            ..Ejected::default()
        };
        let taken = Taken {
            owner: "amal".into(),
            shown: shown.clone(),
        };
        s.ejected.kernel.insert("usb0-0".into(), taken);
        shown
    }

    #[test]
    fn only_the_persons_sticks_are_ejected_and_only_what_was_ejected_is_shown_for_it() {
        let root = std::env::temp_dir().join(format!("volumed-taken-{}", std::process::id()));
        std::fs::create_dir_all(root.join("proc")).unwrap();
        std::fs::create_dir_all(root.join("media/usb0-0")).unwrap();
        let table = "ultar /media/usb0-0 vfat rw 0 0\nultar /media/nvme0-2048 ntfs ro 0 0\n";
        std::fs::write(root.join("proc/mounts"), table).unwrap();
        let mut s = VolumeService::new(root.clone(), "/run/ultar/media".into());
        assert_eq!(s.eject_kernel("sdz1"), None, "not the kernel's");
        assert_eq!(
            s.eject_kernel("kern:usb0-0"),
            Some(EjectOutcome::Unknown),
            "nobody"
        );
        s.user = Some("amal".into());
        for id in ["kern:nvme0-2048", "kern:usb9-0", "kern:../usb0-0", "kern:"] {
            assert_eq!(s.eject_kernel(id), Some(EjectOutcome::Unknown), "{id}");
            assert_eq!(s.mount_kernel(id), Some(MountOutcome::Unknown), "{id}");
        }
        // nothing is mounted at that place here: refused, and never said to be ejected
        assert_eq!(s.eject_kernel("kern:usb0-0"), Some(EjectOutcome::Failed));
        let state = s.state();
        assert_eq!((state.mounted.len(), state.ejected.len()), (2, 0));

        // as after an ejection
        std::fs::write(root.join("proc/mounts"), "").unwrap();
        let shown = taken_by_amal(&mut s);
        assert_eq!(s.state().ejected, [shown]);
        s.user = Some("omar".into());
        assert!(s.state().ejected.is_empty(), "another person");
        assert_eq!(s.mount_kernel("kern:usb0-0"), Some(MountOutcome::Unknown));
        s.user = Some("amal".into());
        std::fs::create_dir_all(root.join("proc/ultar")).unwrap();
        std::fs::write(root.join("proc/ultar/ausgeworfen"), "usb0-0\n").unwrap();
        s.look_at_taken(&[]);
        assert_eq!(s.state().ejected.len(), 1, "still put in");
        std::fs::write(root.join("proc/ultar/ausgeworfen"), "usb1-0\n").unwrap();
        s.look_at_taken(&[]);
        assert!(s.state().ejected.is_empty(), "pulled out");
        std::fs::remove_file(root.join("proc/ultar/ausgeworfen")).unwrap();
        taken_by_amal(&mut s);
        s.look_at_taken(&[("usb0-0".to_owned(), true)]);
        assert!(s.state().ejected.is_empty(), "mounted again");
        // wanted once more while its password is being tried: it is not said to be broken
        taken_by_amal(&mut s);
        s.ejected.crypt.asking = Some("kern:usb0-0".into());
        assert_eq!(s.mount_kernel("kern:usb0-0"), Some(MountOutcome::Asked));
        assert_eq!(s.state().ejected.len(), 1);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
