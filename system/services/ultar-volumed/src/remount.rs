//! `volumes.mount`: a drive the person in front ejected is mounted again – the Drives app's
//! "Mount" beside a drive that is still put in. Only a drive this service ejected itself for
//! that person and that is still there; it goes to the same place as when it was put in
//! ([`VolumeService::mount_one`], with the same options). Anything else is `Unknown`.

use ultar_bus::messages::volumes::MountOutcome;
use ultar_hal_linux::block::Volume;
use ultar_svckit::Bus;

use crate::service::VolumeService;

impl VolumeService {
    /// The drive `id` as it is put in now, when the person in front ejected it and it was not
    /// pulled out since; `None` for every other id (a drive that is mounted, another person's,
    /// one that failed or is offered, the kernel's own mounts, one that is gone).
    pub(crate) fn ejected_volume(&self, id: &str) -> Option<Volume> {
        let ejected = self.ejected.own.get(id)?;
        if Some(&ejected.owner) != self.user.as_ref() {
            return None;
        }
        // as it is now, read again from the disk: never a path or a name from the caller
        let mut present = self.drives.volumes();
        present.extend(self.drives.fixed_volumes_beside(Some(&self.media)));
        present
            .into_iter()
            .find(|v| v.device == id && v.fixed == ejected.volume.fixed)
    }

    /// Mounts the ejected drive `id` again for the person in front.
    pub(crate) fn mount_again(&mut self, id: &str, bus: &Bus<'_, Self>) -> MountOutcome {
        let Some(volume) = self.ejected_volume(id) else {
            return MountOutcome::Unknown;
        };
        if self.mount_one(&volume, bus) {
            self.ejected.own.remove(id);
            MountOutcome::Done
        } else {
            // it stays in the list and can be tried again; a scan does not take it up
            self.failed.retain(|d| d != id);
            MountOutcome::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::service::{folder, Mount, VolumeService};
    use ultar_bus::messages::volumes::{DriveKind, Ejected};
    use ultar_hal_linux::block::{FsKind, Volume};

    /// A kernel tree with one removable FAT drive `sdz1` labelled `STICK`.
    fn tree(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("volumed-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut fat = vec![0u8; 2048];
        fat[71..76].copy_from_slice(b"STICK");
        fat[82..87].copy_from_slice(b"FAT32");
        fat[510] = 0x55;
        fat[511] = 0xAA;
        std::fs::create_dir_all(root.join("sys/block/sdz/sdz1")).unwrap();
        std::fs::write(root.join("sys/block/sdz/removable"), "1").unwrap();
        std::fs::write(root.join("sys/block/sdz/sdz1/partition"), "1").unwrap();
        std::fs::create_dir_all(root.join("dev")).unwrap();
        std::fs::write(root.join("dev/sdz1"), &fat).unwrap();
        root
    }

    fn ejected_by(s: &mut VolumeService, owner: &str) {
        let volume = Volume {
            device: "sdz1".into(),
            fs: FsKind::Vfat,
            label: "STICK".into(),
            fixed: false,
        };
        let mount = Mount {
            target: s.media.join(owner).join(folder("STICK", "sdz1")),
            volume,
            owner: owner.into(),
        };
        s.ejected.own.insert("sdz1".into(), mount);
    }

    #[test]
    fn only_a_drive_the_person_ejected_and_still_put_in_is_mounted_again() {
        let root = tree("remount");
        let mut s = VolumeService::new(root.clone(), "/run/ultar/media".into());
        s.user = Some("amal".into());
        // put in but never ejected (failed, offered or simply named): not this call's
        assert!(s.ejected_volume("sdz1").is_none());
        assert!(s.ejected_volume("../sdz1").is_none());
        assert!(s.ejected_volume("kern:usb0-0").is_none());
        ejected_by(&mut s, "amal");
        let volume = s.ejected_volume("sdz1").expect("ejected and put in");
        assert_eq!((volume.label.as_str(), volume.fixed), ("STICK", false));
        // the state lists it for its person, with nothing mounted
        let state = s.state();
        assert!(state.mounted.is_empty());
        assert_eq!(
            state.ejected,
            [Ejected {
                id: "sdz1".into(),
                name: "STICK".into(),
                kind: DriveKind::Usb,
                label: "STICK".into(),
                ..Ejected::default()
            }]
        );
        // another person in front neither sees nor mounts it
        s.user = Some("omar".into());
        assert!(s.ejected_volume("sdz1").is_none());
        assert!(s.state().ejected.is_empty());
        s.user = None;
        assert!(s.ejected_volume("sdz1").is_none());
        // pulled out: gone, even before the next scan forgets it
        s.user = Some("amal".into());
        std::fs::remove_dir_all(root.join("sys/block/sdz")).unwrap();
        assert!(s.ejected_volume("sdz1").is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
