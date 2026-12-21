//! `volumes.format`: the drive is unmounted, erased and formatted on a helper thread, then
//! found again by the next scan and mounted with its new, empty file system. A notification
//! says how it went. Only removable drives of the person in front; never a built-in disk.

use std::io::{Seek, SeekFrom};
use std::path::Path;
use ultar_bus::messages::volumes::{FileSystem, Format, FormatOutcome, Formatting};
use ultar_hal::HalError;
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Poster};

use crate::format::{erase_and_format, FormatError};
use crate::jobs;
use crate::service::{VolumeService, CALL_TIME};

/// Opens the drive's node for reading and writing, erases and formats it; `progress` gets the
/// per cent done.
fn run(
    node: &Path,
    label: &str,
    wipe: bool,
    fs: FileSystem,
    progress: &mut dyn FnMut(u8),
) -> Result<(), FormatError> {
    let mut drive = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(node)
        .map_err(|_| FormatError::Io)?;
    let size = drive.seek(SeekFrom::End(0)).map_err(|_| FormatError::Io)?;
    if wipe {
        // first the drive's own erase, where it has one: only that reaches the spare blocks
        // of a flash drive. The overwrite below follows in every case.
        let _ = ultar_hal_linux::discard::discard_all(&drive, size);
    }
    erase_and_format(&mut drive, size, label, wipe, fs, progress)?;
    drive.sync_all().map_err(|_| FormatError::Io)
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
        let Some(mount) = self.mounts.get(&request.id) else {
            return FormatOutcome::Unknown;
        };
        if Some(&mount.owner) != self.user.as_ref() {
            return FormatOutcome::Unknown;
        }
        if mount.volume.fixed {
            return FormatOutcome::Fixed;
        }
        if self.formatting.is_some() {
            return FormatOutcome::Busy;
        }
        match self.drives.unmount(&mount.target) {
            Ok(()) => {}
            Err(HalError::Busy) => return FormatOutcome::Busy,
            Err(_) => return FormatOutcome::Failed,
        }
        let _ = std::fs::remove_dir(&mount.target);
        let id = request.id.clone();
        let name = if request.label.trim().is_empty() {
            mount.volume.label.clone()
        } else {
            request.label.clone()
        };
        self.mounts.remove(&id);
        // not mounted again by a scan while it is being written
        self.failed.push(id.clone());
        let node = self.root.join("dev").join(&id);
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
        result: Result<(), FormatError>,
        bus: &Bus<'_, Self>,
    ) {
        self.formatting = None;
        self.failed.retain(|d| d != id);
        let level = if result.is_ok() {
            Level::Info
        } else {
            Level::Warn
        };
        bus.log(
            Record::new(level, "volumed.formatted")
                .word("ok", if result.is_ok() { "yes" } else { "no" }),
        );
        self.scan(bus);
    }
}
