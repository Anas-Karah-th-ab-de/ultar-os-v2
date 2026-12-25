//! `volumes.format`: the drive is unmounted, erased and formatted on a helper thread, then
//! found again by the next scan and mounted with its new, empty file system. A notification
//! says how it went. Only removable drives of the person in front; never a built-in disk.
//!
//! A drive the Ultar kernel mounts itself (`kern:<name>`) goes the same way: its place below `/media` is
//! unmounted, then the kernel shows the partition as `/dev/ultar/wechsel/<name>` to this service alone
//! (`kernel/ultar-kern/src/rawpart/wechsel.rs`), and mounts it again when the work is done.

use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
use ultar_bus::messages::volumes::{FileSystem, Format, FormatOutcome, Formatting};
use ultar_hal::HalError;
use ultar_hal_linux::discard::{discard_all, Discarded};
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Poster};

use crate::format::{erase_and_format, FormatError};
use crate::jobs;
use crate::service::{VolumeService, CALL_TIME};
use crate::state::KERN;

/// Opens the drive's node for reading and writing, erases and formats it; `progress` gets the
/// per cent done. Says whether the drive dropped its blocks itself (asked only with `wipe`).
pub fn run(
    node: &Path,
    label: &str,
    wipe: bool,
    fs: FileSystem,
    progress: &mut dyn FnMut(u8),
) -> Result<Discarded, FormatError> {
    let mut drive = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(node)
        .map_err(|_| FormatError::Io)?;
    let size = drive.seek(SeekFrom::End(0)).map_err(|_| FormatError::Io)?;
    // first the drive's own erase, where it has one: only that reaches the spare blocks of a
    // flash drive. The overwrite below follows in every case.
    let dropped = if wipe {
        discard_all(&drive, size)
    } else {
        Discarded::No
    };
    erase_and_format(&mut drive, size, label, wipe, fs, progress)?;
    drive.sync_all().map_err(|_| FormatError::Io)?;
    Ok(dropped)
}

/// Hands the per cent done to the service's loop, which publishes them in `volumes.state`.
fn tell(poster: &Poster<VolumeService>, percent: u8) {
    let _ = poster.post(Box::new(
        move |service: &mut VolumeService, bus: &Bus<'_, VolumeService>| {
            if let Some(f) = service.formatting.as_mut() {
                f.percent = percent;
            }
            service.publish(bus);
        },
    ));
}

impl VolumeService {
    /// Takes a format request: checks it, unmounts the drive and starts the work.
    pub(crate) fn format(&mut self, request: &Format, bus: &Bus<'_, Self>) -> FormatOutcome {
        let ready = match request.id.strip_prefix(KERN) {
            Some(name) => self.ready_kernel(request, name),
            None => self.ready_own(request),
        };
        let (node, name) = match ready {
            Ok(r) => r,
            Err(outcome) => return outcome,
        };
        self.start_format(request, node, name, bus)
    }

    /// The node to write and the new name of a drive the kernel had mounted; it is unmounted now.
    pub(crate) fn ready_kernel(
        &mut self,
        request: &Format,
        name: &str,
    ) -> Result<(PathBuf, String), FormatOutcome> {
        let shown = self.state().mounted;
        // (nobody in front: the state lists nothing)
        let shown = shown
            .into_iter()
            .find(|m| m.id == request.id)
            .ok_or(FormatOutcome::Unknown)?;
        if shown.internal {
            return Err(FormatOutcome::Fixed);
        }
        if self.formatting.is_some() {
            return Err(FormatOutcome::Busy);
        }
        match self.drives.unmount(&self.root.join("media").join(name)) {
            Ok(()) => {}
            Err(HalError::Busy) => return Err(FormatOutcome::Busy),
            Err(_) => return Err(FormatOutcome::Failed),
        }
        let node = self.root.join("dev/ultar/wechsel").join(name);
        // (a kernel without these nodes: mounted again, nothing happened)
        if !node.exists() {
            let _ = self.drives.mount_by_kernel(name);
            return Err(FormatOutcome::Failed);
        }
        let label = request.label.trim();
        let label = if label.is_empty() { &shown.name } else { label };
        Ok((node, label.to_owned()))
    }

    /// The same for a drive this service mounted.
    fn ready_own(&mut self, request: &Format) -> Result<(PathBuf, String), FormatOutcome> {
        let Some(mount) = self.mounts.get(&request.id) else {
            return Err(FormatOutcome::Unknown);
        };
        if Some(&mount.owner) != self.user.as_ref() {
            return Err(FormatOutcome::Unknown);
        }
        if mount.volume.fixed {
            return Err(FormatOutcome::Fixed);
        }
        if self.formatting.is_some() {
            return Err(FormatOutcome::Busy);
        }
        match self.drives.unmount(&mount.target) {
            Ok(()) => {}
            Err(HalError::Busy) => return Err(FormatOutcome::Busy),
            Err(_) => return Err(FormatOutcome::Failed),
        }
        let _ = std::fs::remove_dir(&mount.target);
        let name = if request.label.trim().is_empty() {
            mount.volume.label.clone()
        } else {
            request.label.clone()
        };
        self.mounts.remove(&request.id);
        // not mounted again by a scan while it is being written
        self.failed.push(request.id.clone());
        Ok((self.root.join("dev").join(&request.id), name))
    }

    /// Starts the work on the unmounted drive.
    fn start_format(
        &mut self,
        request: &Format,
        node: PathBuf,
        name: String,
        bus: &Bus<'_, Self>,
    ) -> FormatOutcome {
        let id = request.id.clone();
        let (wipe, fs) = (request.wipe, request.fs);
        self.formatting = Some(Formatting {
            id: id.clone(),
            label: crate::format::kept_label(fs, &name),
            fs,
            wipe,
            percent: 0,
        });
        // the per cent go to the service's loop, which publishes them in `volumes.state`
        let poster = bus.poster();
        let started = bus.later(move |client| {
            let result = run(&node, &name, wipe, fs, &mut |p| tell(&poster, p));
            let _ = client.call(&jobs::format_post(&name, result.is_ok()), CALL_TIME);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.formatted(&id, result, bus);
            })
        });
        if !started {
            self.formatted(&request.id, Err(FormatError::Io), bus);
            return FormatOutcome::Busy;
        }
        self.publish(bus);
        FormatOutcome::Started
    }

    /// The work ended: the drive may be mounted again (with whatever is on it now).
    pub(crate) fn formatted(
        &mut self,
        id: &str,
        result: Result<Discarded, FormatError>,
        bus: &Bus<'_, Self>,
    ) {
        self.formatting = None;
        self.failed.retain(|d| d != id);
        if let Some(name) = id.strip_prefix(KERN) {
            // (pulled out meanwhile, or nothing on it the kernel knows: there is no such place then)
            let _ = self.drives.mount_by_kernel(name);
        }
        let level = if result.is_ok() {
            Level::Info
        } else {
            Level::Warn
        };
        // (what the drive itself did before the overwrite: its erase, a note, nothing)
        let dropped = match result {
            Ok(Discarded::Secure) => "erased",
            Ok(Discarded::Plain) => "told",
            _ => "no",
        };
        bus.log(
            Record::new(level, "volumed.formatted")
                .word("ok", if result.is_ok() { "yes" } else { "no" })
                .word("drive", dropped),
        );
        self.scan(bus);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str) -> Format {
        Format {
            id: id.into(),
            label: "NEU".into(),
            wipe: false,
            fs: FileSystem::ExFat,
        }
    }

    #[test]
    fn only_a_writable_drive_the_kernel_mounted_is_taken() {
        let root = std::env::temp_dir().join(format!("volumed-kern-format-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("proc")).unwrap();
        std::fs::create_dir_all(root.join("media/usb0-0")).unwrap();
        let table = "ultar /media/usb0-0 vfat rw 0 0\nultar /media/nvme0-2048 ntfs ro 0 0\n";
        std::fs::write(root.join("proc/mounts"), table).unwrap();
        let mut s = VolumeService::new(root.clone(), "/run/ultar/media".into());
        let ready = |s: &mut VolumeService, id: &str| {
            let r = request(id);
            s.ready_kernel(&r, r.id.strip_prefix(KERN).unwrap())
        };
        // nobody in front
        assert_eq!(ready(&mut s, "kern:usb0-0"), Err(FormatOutcome::Unknown));
        s.user = Some("amal".into());
        for id in ["kern:usb9-0", "kern:../usb0-0", "kern:", "kern:usb0-0/x"] {
            assert_eq!(ready(&mut s, id), Err(FormatOutcome::Unknown), "{id}");
        }
        assert_eq!(ready(&mut s, "kern:nvme0-2048"), Err(FormatOutcome::Fixed));
        // nothing is mounted at that place here: the unmount fails and nothing is written
        assert_eq!(ready(&mut s, "kern:usb0-0"), Err(FormatOutcome::Failed));
        s.formatting = Some(Formatting {
            id: "kern:usb1-0".into(),
            label: String::new(),
            fs: FileSystem::Fat32,
            wipe: false,
            percent: 0,
        });
        assert_eq!(ready(&mut s, "kern:usb0-0"), Err(FormatOutcome::Busy));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
