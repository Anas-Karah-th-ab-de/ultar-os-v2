//! The TPM anchor of the rollback floor (OFFEN-PLAN P3.3, audit finding B-02; `docs/archiv/integration/boot-ab.md`).
//!
//! Besides the UEFI variable ([`crate::floor`]) the floor lives in two NV indices of a TPM 2.0
//! ([`crate::tpm`]): a counter that can only grow and a base written once and locked. The TPM's floor is
//! `counter − base`; the floor in force is the higher of the two. So whoever clears only the variable
//! store (firmware setup) or only the TPM indices (root with the empty owner authorization) does not
//! lower it: the loader restores the missing half from the other. Clearing both does, and so does
//! hiding the TPM (switched off in the firmware setup) together with clearing the variable store.
//!
//! This module decides from what was read ([`decide`]); `nvfloor.rs` in the loader reads, executes the
//! plan and prints the notes. Nothing here ever makes the floor lower than the variable says: a TPM
//! that answers with an error leaves the variable in charge.

use crate::floor::{Floor, Found};

/// Most counter increments in one start. A TPM floor further behind is not counted up but anchored anew
/// ([`raise`]): release numbers begin at 9010, counted up a new device would have needed 141 starts, and
/// until then a cleared variable store would have lowered its floor.
pub const MAX_INCREMENTS: u64 = 64;

/// One NV index as found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Index {
    /// Not defined.
    Missing,
    /// The counter, defined but never incremented (it holds no value yet).
    Unwritten,
    /// The base, defined but not locked (it may still be written).
    Open,
    /// Ours and readable: the counter's value, or the locked base.
    Value(u64),
    /// Defined with other attributes or size (or a base locked without a value): not ours.
    Foreign,
}

/// What the TPM holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tpm {
    /// No TPM 2.0 (the firmware offers no `EFI_TCG2_PROTOCOL`).
    Absent,
    /// A command failed with something other than "index not defined".
    Error,
    /// Both indices as found.
    Found {
        /// [`crate::tpm::COUNTER`].
        counter: Index,
        /// [`crate::tpm::BASE`].
        base: Index,
    },
}

/// The variable as far as the anchor is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Var {
    /// Not there (or made by the running system, which is not taken).
    Missing,
    /// The stored floor.
    Value(u64),
    /// There but not readable as a floor.
    Unreadable,
}

impl Var {
    /// From what [`crate::floor::interpret`] made of the variable.
    pub fn of(found: Found) -> Self {
        match found.floor {
            Floor::Unreadable => Var::Unreadable,
            Floor::Known(_) if found.missing => Var::Missing,
            Floor::Known(v) => Var::Value(v),
        }
    }
}

/// Steps that (re)create the indices so that `counter − base = floor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provision {
    /// The TPM's floor afterwards.
    pub floor: u64,
    /// Undefine a foreign counter first.
    pub undefine_counter: bool,
    /// Define the counter.
    pub define_counter: bool,
    /// Increment it once (a new counter gets its first value from the TPM).
    pub increment: bool,
    /// Undefine a foreign or unusable base first.
    pub undefine_base: bool,
    /// Define the base. It is always written (`counter − floor`) and locked afterwards.
    pub define_base: bool,
}

/// What is done with the TPM in this start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Nothing.
    None,
    /// Increment the counter until the TPM's floor reaches this ([`raise`]).
    Raise(u64),
    /// Create or repair the indices.
    Provision(Provision),
}

/// What the loader says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// Nothing.
    None,
    /// No TPM: the floor is only in the variable.
    NoTpm,
    /// The TPM answered with an error: the variable decides.
    TpmError,
    /// The variable was missing or behind and is written from the TPM's floor.
    Restored(u64),
    /// The indices are being created or repaired with this floor.
    Anchored(u64),
    /// TPM indices damaged or foreign and the variable missing: no kernel starts.
    Damaged,
}

/// The decision of one start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// The floor in force.
    pub floor: Floor,
    /// Write the variable with this value first (the TPM step only follows when that worked).
    pub write_var: Option<u64>,
    /// The TPM step.
    pub action: Action,
    /// The line to print.
    pub note: Note,
}

/// Decides the floor of this start from the variable and the TPM.
pub fn decide(var: Var, tpm: Tpm) -> Plan {
    let plan = |floor, write_var, action, note| Plan {
        floor,
        write_var,
        action,
        note,
    };
    let unreadable = plan(Floor::Unreadable, None, Action::None, Note::None);
    let (counter, base) = match (tpm, var) {
        (_, Var::Unreadable) => return unreadable,
        (Tpm::Absent, Var::Missing) => {
            return plan(Floor::Known(0), None, Action::None, Note::NoTpm)
        }
        (Tpm::Absent, Var::Value(v)) => {
            return plan(Floor::Known(v), None, Action::None, Note::NoTpm)
        }
        (Tpm::Error, Var::Value(v)) => {
            return plan(Floor::Known(v), None, Action::None, Note::TpmError)
        }
        // the TPM is there but unreadable and the variable is gone: never assume 0
        (Tpm::Error, Var::Missing) => {
            return plan(Floor::Unreadable, None, Action::None, Note::TpmError)
        }
        (Tpm::Found { counter, base }, _) => (counter, base),
    };
    match (counter, base, var) {
        (Index::Value(c), Index::Value(b), var) => {
            let t = c.wrapping_sub(b);
            let v = if let Var::Value(v) = var { v } else { 0 };
            let f = t.max(v);
            let restore = (var == Var::Missing || v < t).then_some(t);
            // behind means: the variable holds `f`, so a cut while the base is replaced finds it
            let action = match raise(c, b, f, true) {
                Raise::Nothing => Action::None,
                Raise::Increment(_) => Action::Raise(f),
                Raise::Anew(p) => Action::Provision(p),
            };
            let note = match action {
                Action::Provision(p) => Note::Anchored(p.floor),
                _ => restore.map_or(Note::None, Note::Restored),
            };
            plan(Floor::Known(f), restore, action, note)
        }
        // new device: the variable is written first, so that a cut during provisioning finds it
        (Index::Missing, Index::Missing, Var::Missing) => plan(
            Floor::Known(0),
            Some(0),
            Action::Provision(provision(0, counter, base)),
            Note::Anchored(0),
        ),
        (_, _, Var::Value(v)) => plan(
            Floor::Known(v),
            None,
            Action::Provision(provision(v, counter, base)),
            Note::Anchored(v),
        ),
        // part of the anchor is there, the variable is not: someone removed half of each
        _ => plan(Floor::Unreadable, None, Action::None, Note::Damaged),
    }
}

/// The steps that bring `counter` and `base` to a TPM floor of `floor`.
fn provision(floor: u64, counter: Index, base: Index) -> Provision {
    let keep_counter = matches!(counter, Index::Value(_));
    Provision {
        floor,
        undefine_counter: counter == Index::Foreign,
        define_counter: matches!(counter, Index::Missing | Index::Foreign),
        increment: !keep_counter,
        // a locked base can only be replaced
        undefine_base: matches!(base, Index::Foreign | Index::Value(_)),
        define_base: base != Index::Open,
    }
}

/// One command of [`Provision`]; each is complete or not done, the power can go between any two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// `TPM2_NV_UndefineSpace` of the counter.
    UndefineCounter,
    /// `TPM2_NV_UndefineSpace` of the base.
    UndefineBase,
    /// `TPM2_NV_DefineSpace` of the counter.
    DefineCounter,
    /// `TPM2_NV_Increment`: the counter gets its first value.
    Increment,
    /// `TPM2_NV_DefineSpace` of the base.
    DefineBase,
    /// `TPM2_NV_Write` of `counter − floor` into the base.
    WriteBase,
    /// `TPM2_NV_WriteLock` of the base.
    LockBase,
}

impl Provision {
    /// The commands in the order the loader sends them.
    pub fn steps(self) -> impl Iterator<Item = Step> {
        [
            (self.undefine_counter, Step::UndefineCounter),
            (self.undefine_base, Step::UndefineBase),
            (self.define_counter, Step::DefineCounter),
            (self.increment, Step::Increment),
            (self.define_base, Step::DefineBase),
            (true, Step::WriteBase),
            (true, Step::LockBase),
        ]
        .into_iter()
        .filter_map(|(wanted, step)| wanted.then_some(step))
    }
}

/// How the TPM's floor gets up to a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raise {
    /// It is there or above.
    Nothing,
    /// This many increments.
    Increment(u64),
    /// Too far for increments: the base is replaced.
    Anew(Provision),
}

/// How a TPM with `counter` and `base` gets to the floor `target`. `stored`: the variable holds `target`.
/// Without it the base stays, whatever the distance: cut between two commands, neither half would hold a
/// floor.
pub fn raise(counter: u64, base: u64, target: u64, stored: bool) -> Raise {
    match increments(counter, base, target, u64::MAX) {
        0 => Raise::Nothing,
        n if n > MAX_INCREMENTS && stored => Raise::Anew(provision(
            target,
            Index::Value(counter),
            Index::Value(base),
        )),
        n => Raise::Increment(n.min(MAX_INCREMENTS)),
    }
}

/// How many increments bring `counter − base` up to `target` in this start (at most `max`; 0 when it
/// is already there or above).
pub fn increments(counter: u64, base: u64, target: u64, max: u64) -> u64 {
    let now = counter.wrapping_sub(base);
    if target <= now {
        0
    } else {
        (target - now).min(max)
    }
}

#[cfg(test)]
#[path = "anchor_tests.rs"]
mod tests;
