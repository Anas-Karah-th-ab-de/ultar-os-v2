//! `volumes.format`: the drive is unmounted, erased and formatted on a helper thread, then
//! found again by the next scan and mounted with its new, empty file system. A notification
//! says how it went. Only removable drives of the person in front; never a built-in disk.
//!
//! A drive the Ultar kernel mounts itself (`kern:<name>`) goes the same way: its place below
//! `/media` is unmounted, then the kernel shows the partition as `/dev/ultar/wechsel/<name>` to
//! this service alone (`kernel/ultar-kern/src/rawpart/wechsel.rs`), and mounts it again when the
//! work is done.
//!
//! With `encrypt` the person is asked for the new password first (system dialog), before anything
//! is touched; the new file system then lies in a LUKS2 volume ([`crate::crypt::Sealed`]). The keys
//! of a drive that was encrypted are destroyed in every case: nobody reads its old content again.

use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::volumes::{DriveKind, FileSystem, Format, FormatOutcome, Formatting};
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DriveSecret};
use ultar_hal::HalError;
use ultar_hal_linux::block::Drives;
use ultar_hal_linux::discard::{discard_all, Discarded};
use ultar_luks::Params;
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Poster};

use crate::crypt::{self, Sealed};
use crate::format::{erase, erase_and_format, FormatError};
use crate::jobs;
use crate::service::{VolumeService, CALL_TIME};
use crate::state::KERN;

/// What came of it: whether the drive dropped its blocks itself, and the label of the new file
/// system where it was opened with its key.
type Made = (Discarded, Option<String>);

/// One drive to erase and format.
struct Work {
    /// The drive's raw node.
    node: PathBuf,
    /// The place of a drive the kernel mounts (`kern:<name>`).
    name: Option<String>,
    label: String,
    wipe: bool,
    fs: FileSystem,
    /// The new drive's password; `None`: it is not encrypted.
    password: Option<Secret>,
}

impl Work {
    /// Opens the drive's node for reading and writing, erases and formats it; `progress` gets the
    /// per cent done. (The drive is asked to drop its blocks only with `wipe`.)
    fn run(&self, drives: &Drives, progress: &mut dyn FnMut(u8)) -> Result<Made, FormatError> {
        let mut drive = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.node)
            .map_err(|_| FormatError::Io)?;
        let size = drive.seek(SeekFrom::End(0)).map_err(|_| FormatError::Io)?;
        if self.password.is_some() && size < crypt::MIN_SIZE {
            return Err(FormatError::TooSmall);
        }
        crypt::destroy(&mut drive, size).map_err(|_| FormatError::Io)?;
        // first the drive's own erase, where it has one: only that reaches the spare blocks of a
        // flash drive. The overwrite below follows in every case.
        let dropped = if self.wipe {
            discard_all(&drive, size)
        } else {
            Discarded::No
        };
        let Some(password) = &self.password else {
            let (label, wipe) = (self.label.as_str(), self.wipe);
            erase_and_format(&mut drive, size, label, wipe, self.fs, progress)?;
            drive.sync_all().map_err(|_| FormatError::Io)?;
            return Ok((dropped, None));
        };
        if self.wipe {
            erase(&mut drive, size, progress)?;
        }
        let sealed = Sealed::new(&mut drive, size, password.expose(), &Params::INSTALL);
        let mut sealed = sealed.map_err(|_| FormatError::Io)?;
        let size = sealed.size();
        erase_and_format(&mut sealed, size, &self.label, false, self.fs, &mut |_| {})?;
        let key = sealed.finish().map_err(|_| FormatError::Io)?;
        // the kernel opens no volume whose node is open
        drop(drive);
        let open = |name: &String| crypt::open_new(drives, name, &key);
        let label = self.name.as_ref().map(open).transpose();
        let label = label.map_err(|_| FormatError::Format)?;
        progress(100);
        Ok((dropped, label))
    }
}

/// What the service does with the node of a drive that is not encrypted, without the bus
/// (`examples/formatieren.rs`).
pub fn run(node: &Path, label: &str, wipe: bool, fs: FileSystem) -> Result<Discarded, FormatError> {
    let work = Work {
        node: node.to_owned(),
        name: None,
        label: label.to_owned(),
        wipe,
        fs,
        password: None,
    };
    let made = work.run(&Drives::new("/"), &mut |_| {});
    made.map(|(dropped, _)| dropped)
}

/// Hands the per cent done to the service's loop, which publishes them in `volumes.state`.
fn tell(poster: &Poster<VolumeService>, percent: u8) {
    let _ = poster.post(Box::new(
        move |service: &mut VolumeService, bus: &Bus<'_, VolumeService>| {
            if let Some(f) = service.doing.formatting.as_mut() {
                f.percent = percent;
            }
            service.publish(bus);
        },
    ));
}

impl VolumeService {
    /// Takes a format request: checks it, unmounts the drive and starts the work; for an
    /// encrypted drive the person is asked for its password before.
    pub(crate) fn format(&mut self, request: &Format, bus: &Bus<'_, Self>) -> FormatOutcome {
        if !request.encrypt {
            return self.format_now(request, None, bus);
        }
        if let Err(outcome) = self.may_format(&request.id) {
            return outcome;
        }
        let shown = self.shown_as(&request.id);
        let question = AskDrivePassword {
            drive: crate::format::kept_label(request.fs, &request.label),
            kind: shown.0,
            size_bytes: shown.1,
            purpose: DriveSecret::New,
        };
        let wanted = request.clone();
        let started = bus.later(move |client| {
            let password = crate::unlock::ask(client, &question);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.ejected.crypt.asking = None;
                let Some(password) = password else {
                    return;
                };
                // (pulled out while the person typed: another drive has its name now)
                service.see_encrypted();
                let same = !service.ejected.crypt.pulled && service.shown_as(&wanted.id) == shown;
                let done = match same {
                    true => service.format_now(&wanted, Some(password), bus),
                    false => FormatOutcome::Unknown,
                };
                if done != FormatOutcome::Started {
                    let _ = bus.call(&jobs::format_post(&wanted.label, false), CALL_TIME);
                }
            })
        });
        if !started {
            return FormatOutcome::Busy;
        }
        let asked = &mut self.ejected.crypt;
        (asked.asking, asked.pulled) = (Some(request.id.clone()), false);
        FormatOutcome::Started
    }

    fn format_now(
        &mut self,
        request: &Format,
        password: Option<Secret>,
        bus: &Bus<'_, Self>,
    ) -> FormatOutcome {
        let kernel = request.id.strip_prefix(KERN);
        let ready = match kernel {
            Some(name) => self.ready_kernel(request, name),
            None => self.ready_own(request),
        };
        let (node, label) = match ready {
            Ok(r) => r,
            Err(outcome) => return outcome,
        };
        let work = Work {
            node,
            name: kernel.map(str::to_owned),
            label,
            wipe: request.wipe,
            fs: request.fs,
            password,
        };
        self.start_format(&request.id, work, bus)
    }

    /// What the drive `id` is, how big and how it is called: for the question, and to see that it
    /// is the same one afterwards.
    fn shown_as(&self, id: &str) -> (DriveKind, u64, String) {
        let state = self.state();
        if let Some(e) = state.encrypted.into_iter().find(|e| e.id == id) {
            return (e.kind, e.size_bytes, String::new());
        }
        let mounted = state.mounted.into_iter().find(|m| m.id == id);
        mounted.map_or_else(Default::default, |m| (m.kind, m.size_bytes, m.label))
    }

    /// Whether the drive `id` may be formatted for the person in front: one that can be pulled,
    /// and nothing else is being done with a drive.
    fn may_format(&self, id: &str) -> Result<(), FormatOutcome> {
        let state = self.state();
        let mounted = state.mounted.iter().map(|m| (&m.id, m.internal));
        let encrypted = state.encrypted.iter().map(|e| (&e.id, e.internal));
        // (nobody in front: the state lists nothing)
        let found = mounted.chain(encrypted).find(|(i, _)| *i == id);
        match found {
            None => Err(FormatOutcome::Unknown),
            Some((_, true)) => Err(FormatOutcome::Fixed),
            Some(_) if self.busy_with_drives() => Err(FormatOutcome::Busy),
            Some(_) => Ok(()),
        }
    }

    /// The node to write and the new name of a drive the kernel had mounted; it is unmounted now.
    pub(crate) fn ready_kernel(
        &mut self,
        request: &Format,
        name: &str,
    ) -> Result<(PathBuf, String), FormatOutcome> {
        self.may_format(&request.id)?;
        let state = self.state();
        let shown = state.mounted.into_iter().find(|m| m.id == request.id);
        // an encrypted drive that is closed is not mounted: there is nothing to unmount
        if shown.is_some() {
            match self.drives.unmount(&self.root.join("media").join(name)) {
                Ok(()) => {}
                Err(HalError::Busy) => return Err(FormatOutcome::Busy),
                Err(_) => return Err(FormatOutcome::Failed),
            }
        }
        let node = self.root.join("dev/ultar/wechsel").join(name);
        // (a kernel without these nodes: mounted again, nothing happened)
        if !node.exists() {
            let _ = self.drives.mount_by_kernel(name);
            return Err(FormatOutcome::Failed);
        }
        // (no name: the drive has none then, and is shown as what it is and how big)
        Ok((node, request.label.trim().to_owned()))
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
        if self.doing.formatting.is_some() {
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

    /// Starts the work on the unmounted drive `id`.
    fn start_format(&mut self, id: &str, work: Work, bus: &Bus<'_, Self>) -> FormatOutcome {
        self.doing.formatting = Some(Formatting {
            id: id.to_owned(),
            label: crate::format::kept_label(work.fs, &work.label),
            fs: work.fs,
            wipe: work.wipe,
            percent: 0,
        });
        // the per cent go to the service's loop, which publishes them in `volumes.state`
        let (poster, drives, drive) = (bus.poster(), self.drives.clone(), id.to_owned());
        let started = bus.later(move |client| {
            let result = work.run(&drives, &mut |p| tell(&poster, p));
            let _ = client.call(&jobs::format_post(&work.label, result.is_ok()), CALL_TIME);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.formatted(&drive, result, bus);
            })
        });
        if !started {
            self.formatted(id, Err(FormatError::Io), bus);
            return FormatOutcome::Busy;
        }
        self.publish(bus);
        FormatOutcome::Started
    }

    /// The work ended: the drive may be mounted again (with whatever is on it now).
    pub(crate) fn formatted(
        &mut self,
        id: &str,
        result: Result<Made, FormatError>,
        bus: &Bus<'_, Self>,
    ) {
        self.doing.formatting = None;
        self.failed.retain(|d| d != id);
        self.learn_places_anew();
        if let Some(name) = id.strip_prefix(KERN) {
            // (pulled out meanwhile, or nothing on it the kernel knows: no such place then)
            let _ = self.drives.mount_by_kernel(name);
            if let Ok((_, Some(label))) = &result {
                self.opened(name.to_owned(), label.clone());
            }
        }
        let level = if result.is_ok() {
            Level::Info
        } else {
            Level::Warn
        };
        // (what the drive itself did before the overwrite: its erase, a note, nothing)
        let dropped = match &result {
            Ok((Discarded::Secure, _)) => "erased",
            Ok((Discarded::Plain, _)) => "told",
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
            fs: FileSystem::ExFat,
            ..Format::default()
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
        s.doing.formatting = Some(Formatting {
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
