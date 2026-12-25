//! `volumes.state`: the drives of the person in front – what kind each is, its label and
//! size, and whether it was put in while the system was running – and the drives they
//! ejected that are still put in.

use ultar_bus::messages::volumes::{Ejected, Mounted, VolumesState};
use ultar_hal_linux::medium::Medium;

use crate::present::kind;
use crate::service::{space_of, VolumeService};

/// The id of a drive the Ultar kernel mounted itself as `/media/<name>`.
pub(crate) fn kern_id(name: &str) -> String {
    format!("{KERN}{name}")
}

/// What such an id begins with.
pub(crate) const KERN: &str = "kern:";

impl VolumeService {
    /// The drives mounted for the person in front.
    pub(crate) fn state(&self) -> VolumesState {
        let mut mounted: Vec<Mounted> = self
            .mounts
            .iter()
            .filter(|(_, m)| Some(&m.owner) == self.user.as_ref())
            .map(|(id, m)| Mounted {
                id: id.clone(),
                name: if m.volume.label.is_empty() {
                    id.clone()
                } else {
                    m.volume.label.clone()
                },
                uri: format!("file://{}", m.target.display()),
                internal: m.volume.fixed,
                kind: kind(Medium::of_linux(&m.volume.device, m.volume.fixed)),
                label: m.volume.label.clone(),
                size_bytes: space_of(&m.target).map_or(0, |(total, _)| total),
                plugged: self.memory.present.plugged(id),
            })
            .collect();
        // under the Ultar kernel the drives are the kernel's own mounts below /media (the
        // launcher binds that folder into the cells as the drives area): a removable drive
        // writable (`rw` in its table, OFFEN-PLAN 9.9d), other systems' disks read-only; the
        // kernel has no `removable` file, the bus is read from the mount's name (a writable
        // one behind a driver process is a USB drive: the kernel writes only those and cards)
        if self.user.is_some() {
            let mut labels = self.drives.kernel_labels();
            mounted.extend(
                self.drives
                    .kernel_mount_modes()
                    .into_iter()
                    .map(|(name, rw)| {
                        let id = kern_id(&name);
                        let medium = match Medium::of_kernel_mount(&name) {
                            Medium::Fixed if rw => Medium::Usb,
                            m => m,
                        };
                        // (its folder is named after the disk, the person knows it by its label)
                        let label = labels.remove(&name).unwrap_or_default();
                        Mounted {
                            uri: format!("file:///media/{name}"),
                            internal: !rw,
                            kind: kind(medium),
                            size_bytes: space_of(&self.root.join("media").join(&name))
                                .map_or(0, |(total, _)| total),
                            plugged: self.memory.present.plugged(&id),
                            id,
                            name: if label.is_empty() { name } else { label.clone() },
                            label,
                        }
                    }),
            );
        }
        VolumesState {
            mounted,
            ejected: self.ejected_drives(),
            formatting: self.formatting.iter().cloned().collect(),
        }
    }

    /// The drives the person in front ejected that are still put in.
    fn ejected_drives(&self) -> Vec<Ejected> {
        self.ejected
            .own
            .iter()
            .filter(|(_, m)| Some(&m.owner) == self.user.as_ref())
            .map(|(id, m)| Ejected {
                id: id.clone(),
                name: if m.volume.label.is_empty() {
                    id.clone()
                } else {
                    m.volume.label.clone()
                },
                internal: m.volume.fixed,
                kind: kind(Medium::of_linux(&m.volume.device, m.volume.fixed)),
            })
            .chain(self.taken_drives())
            .collect()
    }
}
