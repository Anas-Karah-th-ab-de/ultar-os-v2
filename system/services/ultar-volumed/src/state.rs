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
                read_only: m.volume.fixed,
            })
            .collect();
        // under the Ultar kernel the drives are the kernel's own mounts below /media (the
        // launcher binds that folder into the cells as the drives area)
        let mut boot = Vec::new();
        if self.user.is_some() {
            let (mine, start) = self.kernel_state();
            mounted.extend(mine);
            boot = start;
        }
        VolumesState {
            mounted,
            boot,
            ejected: self.ejected_drives(),
            formatting: self.doing.formatting.iter().cloned().collect(),
            encrypted: self.encrypted_drives(),
            work: self.doing.change.clone().filter(|_| self.user.is_some()),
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
                label: m.volume.label.clone(),
                size_bytes: 0,
            })
            .chain(self.taken_drives())
            .collect()
    }
}
