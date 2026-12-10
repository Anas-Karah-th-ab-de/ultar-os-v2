//! The parts of [`super::AgentService`] that decide what one request may: where it came from
//! and whether anybody is at the device ([`crate::origin`], SECURITY-AUDIT S-05).

use super::AgentService;
use crate::audit::{self, Audit};
use crate::origin::Origin;
use crate::tools::Limits;
use ultar_bus::messages::agent::AskMode;
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::RawEvent;

/// What guards the helper's changes.
#[derive(Default)]
pub(super) struct Guard {
    /// The audit log in the system log service (P6.8): every step, also while incognito.
    pub(super) audit: Audit,
    /// The session is locked (`lock.state`; `None`: the lock screen has not told yet).
    device_locked: Option<bool>,
}

impl Guard {
    pub(super) fn new(audit: Audit) -> Self {
        Self {
            audit,
            device_locked: None,
        }
    }
}

impl AgentService {
    /// Starts a request of `origin`: its number, written to the audit log as it starts (also
    /// while incognito, P6.8) with its origin and what it may (S-05), and what is open for it –
    /// the lock, data from outside, "answer only" and incognito close more than the person's
    /// own limits ([`crate::origin`]).
    pub(super) fn begin(&mut self, origin: Origin, mode: AskMode) -> (u64, Limits) {
        let quiet = self.incognito.on;
        let limits = origin.limits(&self.limits, self.guard.device_locked, mode, quiet);
        self.next += 1;
        let brain = self.state().brain;
        let acts = !limits.read_only;
        let record = audit::request_record(self.next, origin.word(), &brain, mode, acts, quiet)
            .flag("locked", limits.locked)
            .flag("outside", limits.from_outside);
        self.guard.audit.write(record);
        (self.next, limits)
    }

    /// `lock.state`: the lock screen told whether the session is locked. A value that cannot
    /// be read leaves the state as it was (unknown at first).
    pub(super) fn follow_lock(&mut self, event: &RawEvent) {
        if let Ok(status) = event.decode::<LockStatus>() {
            self.guard.device_locked = Some(status.locked);
        }
    }
}
