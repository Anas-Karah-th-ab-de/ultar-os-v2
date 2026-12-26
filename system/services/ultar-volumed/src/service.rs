//! The bus side of the removable-drive service: the drives themselves (mount, eject,
//! pull, usage) and the `Service` loop. The Storage settings it follows live in
//! [`crate::follow`], the drive offers of automount-off in [`crate::offer`], mounting an
//! ejected drive again in [`crate::remount`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::account_local::LocalUsers;
use ultar_bus::messages::notify::InvokedHint;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::Changed;
use ultar_bus::messages::volumes::{
    DriveKind, Eject, EjectOutcome, EjectReply, Format, FormatReply, Mount as MountCall,
    MountOutcome, MountReply, Space, Usage, UsageReply, VolumesState, INTERNAL, MAX_USAGE, SERVICE,
};
use ultar_bus::messages::volumes_crypt::{Unlock, UnlockReply};
use ultar_bus::messages::volumes_disks::{ChangeDisk, ChangeReply, Disks, DisksReply};
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_hal::HalError;
use ultar_hal_linux::block::{Drives, Volume};
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Service};

use crate::disk_job::Doing;
use crate::offer::Offer;
use crate::rest::Memory;
use crate::settings::StorageSettings;
use crate::state::KERN;

/// How often the drives are looked at.
pub const TICK: Duration = Duration::from_secs(2);
/// Timeout of a call to another service (settings, notifications).
pub(crate) const CALL_TIME: Duration = Duration::from_secs(2);

/// One mounted drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mount {
    pub volume: Volume,
    pub target: PathBuf,
    pub owner: String,
}

/// The removable-drive service.
pub struct VolumeService {
    pub(crate) drives: Drives,
    pub(crate) root: PathBuf,
    pub(crate) media: PathBuf,
    pub(crate) user: Option<String>,
    pub(crate) uids: BTreeMap<String, u32>,
    pub(crate) mounts: BTreeMap<String, Mount>,
    /// Drives that failed to mount (not tried again until they are pulled).
    pub(crate) failed: Vec<String>,
    /// Drives the person ejected, as they were mounted: not mounted again by a scan until
    /// they are pulled, only by `volumes.mount` ([`crate::remount`]).
    pub(crate) ejected: crate::kernel_drives::Gone,
    /// Drives offered with a "Mount" button while automount is off.
    pub(crate) offered: BTreeMap<String, Offer>,
    pub(crate) last: Option<VolumesState>,
    /// What the next run must still know.
    pub(crate) memory: Memory,
    pub(crate) settings: StorageSettings,
    /// How often the settings service was asked in vain; `None`: it answered (until then the
    /// schema defaults are used).
    pub(crate) unanswered: Option<u32>,
    /// What is being done with a drive or a disk (one thing at a time).
    pub(crate) doing: Doing,
}

/// Answers the call `C` with what `how` makes of it; one that cannot be read is said to be so.
fn answer<C: Call>(request: IncomingRequest, how: impl FnOnce(&C) -> C::Reply) {
    let _ = match request.decode::<C>() {
        Ok(call) => request.reply(&how(&call)),
        Err(_) => request.fail(ErrorCode::BadPayload),
    };
}

/// What a file `.space` at `path` says of it, two numbers. Only a debug build looks: no test can
/// fill the disk it runs on.
#[cfg(debug_assertions)]
fn space_said(path: &Path) -> Option<(u64, u64)> {
    let said = std::fs::read_to_string(path.join(".space")).ok()?;
    let (total, free) = said.trim().split_once(' ')?;
    Some((total.parse().ok()?, free.parse().ok()?))
}

/// Size and free bytes (for a person without special rights) of the file system at `path`.
pub fn space_of(path: &Path) -> Option<(u64, u64)> {
    #[cfg(debug_assertions)]
    if let Some(said) = space_said(path) {
        return Some(said);
    }
    let stat = rustix::fs::statvfs(path).ok()?;
    let block = stat.f_frsize;
    Some((
        stat.f_blocks.saturating_mul(block),
        stat.f_bavail.saturating_mul(block),
    ))
}

/// Whether nothing can be stored on the file system at `path`.
pub fn only_read(path: &Path) -> bool {
    // (no test can make the disk it runs on take nothing)
    #[cfg(debug_assertions)]
    if path.join(".only-read").exists() {
        return true;
    }
    rustix::fs::statvfs(path)
        .is_ok_and(|stat| stat.f_flag.contains(rustix::fs::StatVfsMountFlags::RDONLY))
}

/// A label as a folder name: letters, digits, `-` and `_` only, never empty.
pub fn folder(label: &str, device: &str) -> String {
    let clean: String = label
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    if clean.is_empty() {
        device.to_owned()
    } else {
        clean
    }
}

pub(crate) fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

impl VolumeService {
    /// Drives below `root`, mounted below `media`.
    pub fn new(root: PathBuf, media: PathBuf) -> Self {
        Self {
            drives: Drives::new(root.clone()),
            root,
            media,
            user: None,
            uids: BTreeMap::new(),
            mounts: BTreeMap::new(),
            failed: Vec::new(),
            ejected: crate::kernel_drives::Gone::default(),
            offered: BTreeMap::new(),
            last: None,
            memory: Memory::default(),
            settings: StorageSettings::default(),
            unanswered: Some(0),
            doing: Doing::default(),
        }
    }

    /// Goes on with what the last run left in `dir`, and leaves it there for the next one.
    #[must_use]
    pub fn with_run_dir(mut self, dir: &Path) -> Self {
        self.memory = Memory::open(dir);
        self
    }

    /// Where the person's own files of this device are kept: the data partition when the
    /// system has one, the root file system otherwise.
    pub(crate) fn internal(&self) -> PathBuf {
        let data = self.root.join("data");
        if data.is_dir() {
            data
        } else {
            self.root.clone()
        }
    }

    /// `volumes.usage`: the device's own storage, then the drives of the person in front.
    pub fn usage(&self) -> UsageReply {
        let place = |id: &str, name: &str, kind: DriveKind, path: &Path| {
            space_of(path).map(|(total_bytes, free_bytes)| Space {
                id: id.to_owned(),
                name: name.to_owned(),
                total_bytes,
                free_bytes,
                kind,
            })
        };
        let own = place(INTERNAL, "", DriveKind::Disk, &self.internal());
        let mut places: Vec<Space> = own.into_iter().collect();
        for m in self.state().mounted {
            // (the kernel's own mounts lie below this service's root, the others where it says)
            let at = match m.id.strip_prefix(KERN) {
                Some(name) => self.root.join("media").join(name),
                None => m.uri.trim_start_matches("file://").into(),
            };
            places.extend(place(&m.id, &m.label, m.kind, &at));
        }
        places.truncate(MAX_USAGE);
        UsageReply { places }
    }

    pub(crate) fn publish(&mut self, bus: &Bus<'_, Self>) {
        let now = self.state();
        if self.last.as_ref() != Some(&now) {
            bus.retain(&now);
            self.last = Some(now);
        }
    }

    /// Mounts one drive for the person in front; `false` (and a note in `failed`) when the
    /// kernel refuses it. Without a person or their id nothing is tried.
    pub(crate) fn mount_one(&mut self, volume: &Volume, bus: &Bus<'_, Self>) -> bool {
        let Some(user) = self.user.clone() else {
            return false;
        };
        let Some(uid) = self.uids.get(&user).copied() else {
            return false;
        };
        let target = self
            .media
            .join(&user)
            .join(folder(&volume.label, &volume.device));
        let made = std::fs::create_dir_all(&target);
        match made
            .map_err(|_| HalError::Io(0))
            .and_then(|()| self.drives.mount(volume, &target, uid))
        {
            Ok(()) => {
                bus.log(Record::new(Level::Info, "volumed.mounted").word("fs", volume.fs.name()));
                let mount = Mount {
                    volume: volume.clone(),
                    target,
                    owner: user,
                };
                self.mounts.insert(volume.device.clone(), mount);
                true
            }
            Err(_) => {
                let _ = std::fs::remove_dir(&target);
                bus.log(
                    Record::new(Level::Warn, "volumed.mount_failed").word("fs", volume.fs.name()),
                );
                self.failed.push(volume.device.clone());
                false
            }
        }
    }

    pub(crate) fn mount_new(&mut self, present: &[Volume], bus: &Bus<'_, Self>) {
        if self.user.is_none() {
            return;
        }
        for volume in present {
            let id = &volume.device;
            if self.mounts.contains_key(id)
                || self.failed.contains(id)
                || self.ejected.own.contains_key(id)
                || self.offered.contains_key(id)
            {
                continue;
            }
            // a built-in disk is not "put in": it is mounted (read-only) without asking
            if self.settings.automount || volume.fixed {
                self.mount_one(volume, bus);
            } else {
                self.offer(volume, bus);
            }
        }
    }

    pub(crate) fn scan(&mut self, bus: &Bus<'_, Self>) {
        self.close_opened(bus);
        self.look_at_disks(bus);
        // the drives that can be pulled, and the partitions of other systems on the built-in
        // disks (read-only)
        let mut present = self.drives.volumes();
        present.extend(self.drives.fixed_volumes_beside(Some(&self.media)));
        let kernel = self.drives.kernel_mount_modes();
        self.look_at_taken(&kernel);
        self.see_encrypted();
        self.look(&present, &kernel);
        // Pulled out: detach what is left of them, withdraw their offers.
        let gone: Vec<String> = self
            .mounts
            .keys()
            .chain(self.offered.keys())
            .filter(|id| !present.iter().any(|v| &&v.device == id))
            .cloned()
            .collect();
        for id in gone {
            if let Some(m) = self.mounts.remove(&id) {
                let _ = rustix::mount::unmount(&m.target, rustix::mount::UnmountFlags::DETACH);
                let _ = std::fs::remove_dir(&m.target);
                bus.log(Record::new(Level::Info, "volumed.pulled"));
            }
            if let Some(o) = self.offered.remove(&id) {
                o.withdraw(bus);
            }
        }
        self.failed
            .retain(|id| present.iter().any(|v| &v.device == id));
        // an ejected drive that was pulled is mounted by itself again when it is put back
        self.ejected
            .own
            .retain(|id, _| present.iter().any(|v| &v.device == id));
        self.mount_new(&present, bus);
        self.look_at_encrypted(bus);
        self.publish(bus);
    }

    /// `volumes.mount`; an encrypted drive is asked for its password.
    fn mount_wanted(&mut self, id: &str, bus: &Bus<'_, Self>) -> MountOutcome {
        let kernel = self.mount_kernel(id);
        let outcome = kernel.unwrap_or_else(|| self.mount_again(id, bus));
        if outcome == MountOutcome::Asked {
            self.unlock(id, bus);
        }
        outcome
    }

    /// `volumes.disks`, answered by a helper thread: a disk that sleeps takes seconds.
    fn tell_disks(&self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.decode::<Disks>().is_err() {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        }
        let (someone, drives) = (self.user.is_some(), self.drives.clone());
        // (no helper is free: the caller's call ends with its time)
        let _ = bus.later(move |_| {
            let disks = match someone {
                true => crate::disks::list(&drives),
                false => Vec::new(),
            };
            let _ = request.reply(&DisksReply { disks });
            Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
        });
    }

    pub(crate) fn eject(&mut self, id: &str) -> EjectOutcome {
        if let Some(outcome) = self.eject_kernel(id) {
            return outcome;
        }
        let Some(m) = self.mounts.get(id) else {
            return EjectOutcome::Unknown;
        };
        if Some(&m.owner) != self.user.as_ref() {
            return EjectOutcome::Unknown;
        }
        match self.drives.unmount(&m.target) {
            Ok(()) => {
                let _ = std::fs::remove_dir(&m.target);
                // Not mounted again by a scan until it is pulled and put back; the person
                // can mount it again (`volumes.mount`).
                if let Some(m) = self.mounts.remove(id) {
                    self.ejected.own.insert(id.to_owned(), m);
                }
                EjectOutcome::Done
            }
            Err(HalError::Busy) => EjectOutcome::Busy,
            Err(_) => EjectOutcome::Failed,
        }
    }
}

impl Service for VolumeService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![
            SessionState::TOPIC,
            LocalUsers::TOPIC,
            Changed::TOPIC,
            InvokedHint::TOPIC,
        ]
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(TICK)
    }

    /// The settings first: a drive that woke the service must not be mounted by the defaults.
    /// The first look follows with what the topics already said (who is in front), or with the
    /// first tick – until then the state of the last run stands.
    fn start(&mut self, bus: &Bus<'_, Self>) {
        if let Some(values) = crate::follow::settings_of(bus.client()) {
            self.take_settings(&values, bus);
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            Usage::METHOD => answer(request, |_: &Usage| self.usage()),
            Format::METHOD => answer(request, |f: &Format| FormatReply {
                outcome: self.format(f, bus),
            }),
            Unlock::METHOD => answer(request, |u: &Unlock| UnlockReply {
                outcome: self.unlock(&u.id, bus),
            }),
            MountCall::METHOD => {
                answer(request, |m: &MountCall| MountReply {
                    outcome: self.mount_wanted(&m.id, bus),
                });
                self.publish(bus);
            }
            Eject::METHOD => {
                answer(request, |e: &Eject| EjectReply {
                    outcome: self.eject(&e.id),
                });
                self.publish(bus);
            }
            Disks::METHOD => self.tell_disks(request, bus),
            ChangeDisk::METHOD => {
                let who = request.caller().to_owned();
                answer(request, |c: &ChangeDisk| ChangeReply {
                    outcome: self.change_disk(c, &who, bus),
                });
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if event.topic == Changed::TOPIC {
            if let Ok(changed) = event.decode::<Changed>() {
                self.apply_setting(&changed.key, &changed.value, bus);
            }
            return;
        }
        if event.topic == InvokedHint::TOPIC {
            if let Ok(hint) = event.decode::<InvokedHint>() {
                if hint.sender == bus.client().identity() {
                    self.invoked(bus);
                }
            }
            return;
        }
        if let Ok(state) = event.decode::<SessionState>() {
            self.user = state.user.filter(|u| plain(u));
            self.person_told();
        } else if let Ok(users) = event.decode::<LocalUsers>() {
            self.uids = users.users.into_iter().map(|u| (u.name, u.uid)).collect();
        }
        self.scan(bus);
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        self.read_settings(bus);
        self.scan(bus);
        self.run_jobs(bus);
    }

    /// Something can be pulled out or was ejected and is still put in, a partition is mounted
    /// by this service or offered, or something is being done with a drive or a disk.
    fn in_use(&self) -> bool {
        self.memory.removable
            || !(self.mounts.is_empty() && self.offered.is_empty())
            || !(self.ejected.own.is_empty() && self.ejected.kernel.is_empty())
            || self.busy_with_drives()
    }

    fn leaving(&mut self) {
        self.memory.keep();
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
