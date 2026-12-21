//! `volumes.state`: the drives of the person in front – what kind each is, its label and
//! size, and whether it was put in while the system was running – and the drives they
//! ejected that are still put in.

use ultar_bus::messages::volumes::{Ejected, Mounted, VolumesState};
use ultar_hal_linux::medium::Medium;

use crate::present::kind;
use crate::service::{space_of, VolumeService};

/// The id of a drive the Ultar kernel mounted itself as `/media/<name>`.
pub(crate) fn kern_id(name: &str) -> String {
    format!("kern:{name}")
}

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
                plugged: self.present.plugged(id),
            })
            .collect();
        // under the Ultar kernel the drives are the kernel's own read-only mounts below
        // /media (the launcher binds that folder into the cells as the drives area); the
        // kernel has no `removable` file, the bus is read from the mount's name
        if self.user.is_some() {
            mounted.extend(self.drives.kernel_mounts().into_iter().map(|name| {
                let id = kern_id(&name);
                Mounted {
                    uri: format!("file:///media/{name}"),
                    internal: true,
                    kind: kind(Medium::of_kernel_mount(&name)),
                    label: String::new(),
                    size_bytes: space_of(&self.root.join("media").join(&name))
                        .map_or(0, |(total, _)| total),
                    plugged: self.present.plugged(&id),
                    id,
                    name,
                }
            }));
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
            .collect()
    }
}
