//! The parts of [`super::AgentService`] that decide what one request may: where it came from
//! and whether anybody is at the device ([`crate::origin`], SECURITY-AUDIT S-05), and taking
//! the changes of a request back ([`crate::undo`], S-13).

use super::AgentService;
use crate::audit::{self, Audit};
use crate::origin::Origin;
use crate::toolbox::BusTools;
use crate::tools::Limits;
use crate::undo::{self, Journal};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use ultar_bus::messages::agent::{AskMode, Undo, UndoOutcome, UndoStep, Undone};
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::{ErrorCode, IncomingRequest, RawEvent, Text, TextArg};
use ultar_svckit::Bus;

// what it keeps for the person: Settings' calls about it, reminders (OFFEN-PLAN 5.3a)
#[path = "service_memory.rs"]
mod memory_side;

/// What guards the helper's changes.
#[derive(Default)]
pub(super) struct Guard {
    /// The audit log in the system log service (P6.8): every step, also while incognito.
    pub(super) audit: Audit,
    /// The session is locked (`lock.state`; `None`: the lock screen has not told yet).
    device_locked: Option<bool>,
    /// The ways back of the latest requests' changes (in memory only).
    pub(super) undo: Journal,
}

impl Guard {
    pub(super) fn new(audit: Audit) -> Self {
        Self {
            audit,
            ..Self::default()
        }
    }

    /// The lock screen told that the session is open (not locked, not unknown).
    pub(super) fn session_open(&self) -> bool {
        self.device_locked == Some(false)
    }
}

/// The answer about `request`'s `steps`: how many of them were taken back, of all.
fn undone(request: u64, steps: Vec<UndoStep>) -> Undone {
    let done = steps
        .iter()
        .filter(|s| s.outcome == UndoOutcome::Undone)
        .count();
    let count = |n: usize| TextArg::Number(i64::try_from(n).unwrap_or(i64::MAX));
    let text = match request {
        0 => Text::key("agent.undo.nothing"),
        _ => Text::key("agent.undo.done")
            .with(count(done))
            .with(count(steps.len())),
    };
    Undone {
        request,
        steps,
        text,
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
        // a request that may change something: its record stands before its steps' records
        if acts {
            self.guard.audit.write_ordered(record);
        } else {
            self.guard.audit.write(record);
        }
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

impl AgentService {
    /// `agent.undo` (the shell, Settings): lists or takes back the changes of one request. The
    /// ways back run as a request of their own (origin `undo` in the audit log), in a worker:
    /// a way back may wait for the person in the system dialog.
    pub(super) fn undo(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(asked) = request.decode::<Undo>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let journal = self.guard.undo.clone();
        if asked.look {
            let (of, changes) = journal.look(asked.request).unwrap_or_default();
            let mut reply = undone(of, undo::looked(&changes));
            if reply
                .steps
                .iter()
                .any(|s| s.outcome == UndoOutcome::Undoable)
            {
                reply.text = Text::key("agent.undo.button");
            }
            let _ = request.reply(&reply);
            return;
        }
        let (id, limits) = self.begin(Origin::Undo, AskMode::Act);
        let (audit_log, reach) = (self.guard.audit.clone(), self.reach_words());
        let _ = bus.later(move |client| {
            let tools = BusTools {
                client,
                reach,
                lately: String::new(),
                id,
                shown: String::new(),
                limits: limits.clone(),
                flows: None,
                memory: None,
                stop: Arc::new(AtomicBool::new(false)),
                audit: audit_log,
                undo: None,
                vain: Default::default(),
            };
            let (of, changes) = journal.take(asked.request).unwrap_or_default();
            let _ = request.reply(&undone(of, tools.take_back(&changes, &limits)));
            Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
        });
    }
}
