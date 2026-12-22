//! The history's part of the service: keeping changes of settings, taking one back,
//! `history.record` from the system services, and writing the history to disk a moment after
//! it changed (a burst of changes – a slider – is one write).

use crate::access::Caller;
use crate::core::Core;
use crate::error::SettingsError;
use crate::history::History;
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::settings_history::{Record, RecordReply, UndoOutcome, UndoReply};

/// The name `history.record` is served under.
pub const SERVICE: &str = "history";
/// How long after a change the history is written (changes in between are written with it).
pub const SAVE_AFTER: Duration = Duration::from_secs(1);
/// Longest name of a caller kept.
const MAX_BY: usize = 128;

/// Keeps a change that happened (`old`: the value before, `None` when nothing changed).
pub fn remember(
    history: &mut History,
    core: &Core,
    caller: &Caller,
    key: &str,
    old: Option<crate::value::Value>,
) {
    let (Some(old), Ok(new)) = (old, core.get(key)) else {
        return;
    };
    let at = crate::history::wall_seconds();
    history.record_for(at, key, old, new, &caller.identity, core.owner_of(key));
}

/// Sets the value from before change `id` again, with the caller's rights – only while the
/// setting still has the value that change gave it (else a newer change would be lost). Only
/// a setting is taken back here: a right is taken back where it is managed, an app is
/// removed only by the person.
pub fn undo(
    history: &mut History,
    core: &mut Core,
    caller: &Caller,
    id: u64,
) -> Result<UndoReply, SettingsError> {
    let change = history
        .get_for(id, core.person())
        .filter(|c| c.subject == ultar_bus::messages::settings_history::Subject::Setting)
        .cloned();
    let Some(change) = change else {
        return Ok(UndoReply {
            outcome: UndoOutcome::Unknown,
        });
    };
    if core.get(&change.key)? != change.new {
        return Ok(UndoReply {
            outcome: UndoOutcome::Stale,
        });
    }
    let changed = core.set(caller, &change.key, change.old.clone())?;
    remember(
        history,
        core,
        caller,
        &change.key,
        changed.then_some(change.new),
    );
    Ok(UndoReply {
        outcome: UndoOutcome::Done,
    })
}

/// `history.record`: only a system service may report (the bus policy names them; this is
/// the second lock). Who asked it is kept when it names a valid identity, else the service.
pub fn record(
    history: &mut History,
    caller: &Caller,
    call: Record,
) -> Result<RecordReply, SettingsError> {
    if !caller.identity.starts_with("system.") {
        return Err(SettingsError::NotPermitted);
    }
    let valid = |by: &str| by.len() <= MAX_BY && ultar_bus::Identity::new(by).is_ok();
    let by = if valid(&call.by) {
        call.by
    } else {
        caller.identity.clone()
    };
    let at = crate::history::wall_seconds();
    Ok(RecordReply {
        id: history.record_event(at, call.what, &by),
    })
}

/// Writes the history a moment after it changed.
#[derive(Default)]
pub struct Saver {
    /// When the first unsaved change was seen.
    since: Option<Instant>,
}

impl Saver {
    /// How long until the history is due to be written (`None`: nothing to write).
    pub fn due_in(&mut self, history: &History, now: Instant) -> Option<Duration> {
        if !history.is_dirty() {
            self.since = None;
            return None;
        }
        let since = *self.since.get_or_insert(now);
        Some(SAVE_AFTER.saturating_sub(now.duration_since(since)))
    }

    /// The shorter of two waits.
    pub fn sooner(a: Option<Duration>, b: Option<Duration>) -> Option<Duration> {
        match (a, b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Writes the history when it is due.
    pub fn save_due(&mut self, history: &mut History, dir: &Path, now: Instant) {
        if self.due_in(history, now) == Some(Duration::ZERO) {
            self.save_now(history, dir);
        }
    }

    /// Writes the history now if it changed (at the end of the service).
    pub fn save_now(&mut self, history: &mut History, dir: &Path) {
        if history.is_dirty() && crate::history_store::save(dir, history).is_ok() {
            history.saved();
            self.since = None;
        }
    }
}
