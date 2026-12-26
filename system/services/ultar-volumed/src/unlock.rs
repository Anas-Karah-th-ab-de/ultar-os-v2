//! `volumes.unlock`: an encrypted drive is opened with the password the person in front types
//! into the system dialog (`sysdialog.drive_password`) – no app ever sees it. A drive that is
//! put in while the system runs is asked for by itself, once (OFFEN-PLAN 9.9b); a partition of
//! another system in the computer only when the person wants it (9.6a), and it is mounted
//! read-only. The key derivation and the bytes are [`crate::crypt`]; both run on a helper
//! thread. What one person opened is open for nobody else: when they leave it is closed again
//! (OFFEN-PLAN 1.6).

use std::collections::BTreeSet;
use std::time::Duration;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::messages::volumes_crypt::{
    AskDrivePassword, DrivePassword, DriveSecret, Encrypted, UnlockOutcome,
};
use ultar_bus::Client;
use ultar_hal_linux::block::Drives;
use ultar_hal_linux::encrypted::EncryptedPartition;
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

use crate::crypt::{self, UnlockError};
use crate::jobs;
use crate::places::drive_of;
use crate::service::{VolumeService, CALL_TIME};
use crate::state::{kern_id, KERN};

/// Most wrong passwords in a row; then the drive has to be chosen again.
const TRIES: usize = 5;

/// The encrypted drives that are put in, and the one whose password is being asked.
#[derive(Default)]
pub(crate) struct Locked {
    /// As the kernel listed them last.
    seen: Vec<EncryptedPartition>,
    /// The id of the drive the person is being asked about.
    pub(crate) asking: Option<String>,
    /// That drive was not there at some look since: what has its id now may be another one.
    pub(crate) pulled: bool,
    /// Drives that were asked for by themselves since they were put in.
    offered: BTreeSet<String>,
    /// Somebody else is in front now: what is open is closed.
    closing: bool,
}

/// Asks the person in front for a drive's password; `None`: cancelled or nobody there.
pub(crate) fn ask(client: &Client, question: &AskDrivePassword) -> Option<Secret> {
    let time = Duration::from_millis(CALL_TIMEOUT_MS);
    let DrivePassword { password } = client.call(question, time).ok()?;
    password.filter(|p| !p.is_empty())
}

/// Asks for the password of `name` until it opens the drive, and gives its label; `None`: the
/// person gave up.
fn ask_and_open(
    client: &Client,
    drives: &Drives,
    name: &str,
    mut question: AskDrivePassword,
) -> Option<Result<String, UnlockError>> {
    for _ in 0..TRIES {
        let password = ask(client, &question)?;
        match crypt::unlock(drives, name, password.expose()) {
            Err(UnlockError::Password) => question.purpose = DriveSecret::Again,
            done => return Some(done),
        }
    }
    Some(Err(UnlockError::Password))
}

impl VolumeService {
    /// The encrypted drives for `volumes.state`: all that are put in, except the ones the
    /// person ejected (those are listed there).
    pub(crate) fn encrypted_drives(&self) -> Vec<Encrypted> {
        if self.user.is_none() {
            return Vec::new();
        }
        let disks = self.drives.kernel_disks();
        let seen = self.ejected.crypt.seen.iter();
        seen.filter(|e| e.open || !self.ejected.kernel.contains_key(&e.name))
            .map(|e| {
                let (kind, internal) = drive_of(&disks, &e.name);
                Encrypted {
                    id: kern_id(&e.name),
                    name: e.name.clone(),
                    internal,
                    kind,
                    size_bytes: e.bytes,
                    open: e.open,
                }
            })
            .collect()
    }

    /// One look at the encrypted drives: asks for the password of one that was just put in.
    pub(crate) fn look_at_encrypted(&mut self, bus: &Bus<'_, Self>) {
        self.see_encrypted();
        if let Some(name) = self.just_put_in() {
            self.ejected.crypt.offered.insert(name.clone());
            self.unlock(&kern_id(&name), bus);
        }
    }

    /// `session.state` came: when somebody else is in front than before, or nobody, what is open
    /// was opened by another person. (After a crash nobody knows by whom: it is closed as well.)
    pub(crate) fn person_told(&mut self) {
        if self.memory.person != self.user {
            self.memory.person.clone_from(&self.user);
            self.ejected.crypt.closing = true;
        }
    }

    /// Closes what the person before opened; a drive whose files are still in use is tried
    /// again with the next look.
    pub(crate) fn close_opened(&mut self, bus: &Bus<'_, Self>) {
        if !self.ejected.crypt.closing {
            return;
        }
        self.see_encrypted();
        let locked = &mut self.ejected.crypt;
        locked.closing = false;
        for drive in locked.seen.iter().filter(|e| e.open) {
            // (the next person is not asked for it by itself)
            locked.offered.insert(drive.name.clone());
            match self.drives.close_encrypted(&drive.name) {
                Ok(()) => {
                    self.memory.labels.remove(&drive.name);
                    bus.log(Record::new(Level::Info, "volumed.closed"));
                }
                Err(_) => locked.closing = true,
            }
        }
    }

    pub(crate) fn see_encrypted(&mut self) {
        let locked = &mut self.ejected.crypt;
        locked.seen = self.drives.encrypted();
        let seen = &locked.seen;
        locked.offered.retain(|n| seen.iter().any(|e| &e.name == n));
        let labels = &mut self.memory.labels;
        labels.retain(|n, _| seen.iter().any(|e| &e.name == n));
    }

    /// The encrypted drive at the place `name` is open: the file system in it is called `label`.
    pub(crate) fn opened(&mut self, name: String, label: String) {
        self.memory.labels.insert(name, label);
    }

    /// Names of the encrypted partitions that are put in (for [`crate::present`]).
    pub(crate) fn encrypted_names(&self) -> impl Iterator<Item = &str> {
        self.ejected.crypt.seen.iter().map(|e| e.name.as_str())
    }

    /// The closed drive that is asked for without the person looking for it: it can be pulled,
    /// was put in while the system runs, and drives are to be mounted by themselves.
    fn just_put_in(&self) -> Option<String> {
        let locked = &self.ejected.crypt;
        let ask = self.user.is_some() && self.settings.automount && !self.busy_with_drives();
        if !ask || locked.seen.is_empty() {
            return None;
        }
        let disks = self.drives.kernel_disks();
        // (a partition this system made on a built-in disk is written too, and never put in)
        let pulled = |e: &EncryptedPartition| !drive_of(&disks, &e.name).1;
        let wanted = |e: &&EncryptedPartition| {
            !e.open
                && pulled(e)
                && self.memory.present.plugged(&kern_id(&e.name))
                && !locked.offered.contains(&e.name)
                && !self.ejected.kernel.contains_key(&e.name)
        };
        let next = locked.seen.iter().find(wanted);
        next.map(|e| e.name.clone())
    }

    /// A drive is being formatted, a password is being asked, or a disk is being changed.
    pub(crate) fn busy_with_drives(&self) -> bool {
        let asking = self.ejected.crypt.asking.is_some();
        self.doing.formatting.is_some() || asking || self.changing()
    }

    /// `volumes.unlock`: asks for the password of the closed encrypted drive `id` and opens it.
    pub(crate) fn unlock(&mut self, id: &str, bus: &Bus<'_, Self>) -> UnlockOutcome {
        let name = id.strip_prefix(KERN).unwrap_or_default();
        let closed = |e: &&EncryptedPartition| e.name == name && !e.open;
        let drive = self.ejected.crypt.seen.iter().find(closed).cloned();
        let (Some(drive), true) = (drive, self.user.is_some()) else {
            return UnlockOutcome::Unknown;
        };
        if self.busy_with_drives() {
            return UnlockOutcome::Busy;
        }
        let question = AskDrivePassword {
            drive: String::new(),
            kind: drive_of(&self.drives.kernel_disks(), &drive.name).0,
            size_bytes: drive.bytes,
            purpose: DriveSecret::Open,
        };
        let (drives, asker) = (self.drives.clone(), self.user.clone());
        let started = bus.later(move |client| {
            let ended = ask_and_open(client, &drives, &drive.name, question);
            if let Some(Err(why)) = ended {
                let _ = client.call(&jobs::unlock_post(why), CALL_TIME);
            }
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                // (who typed the password left while the key was derived)
                service.ejected.crypt.closing |= service.user != asker;
                service.unlocked(drive.name, ended, bus);
            })
        });
        if !started {
            return UnlockOutcome::Busy;
        }
        self.ejected.crypt.asking = Some(id.to_owned());
        UnlockOutcome::Asked
    }

    fn unlocked(
        &mut self,
        name: String,
        ended: Option<Result<String, UnlockError>>,
        bus: &Bus<'_, Self>,
    ) {
        self.ejected.crypt.asking = None;
        let (level, how) = match ended {
            None => (Level::Info, "cancelled"),
            Some(Ok(label)) => {
                self.opened(name, label);
                (Level::Info, "open")
            }
            Some(Err(UnlockError::Password)) => (Level::Warn, "password"),
            Some(Err(_)) => (Level::Warn, "failed"),
        };
        bus.log(Record::new(level, "volumed.unlocked").word("how", how));
        self.scan(bus);
    }
}

#[cfg(test)]
#[path = "unlock_tests.rs"]
mod tests;
