//! The TPM anchor of the rollback floor: every combination of variable and TPM.

use super::*;
use crate::floor::{interpret, Read, ATTRS, ATTR_RT};
use Index::*;

fn found(counter: Index, base: Index) -> Tpm {
    Tpm::Found { counter, base }
}

#[test]
fn the_variable_as_the_anchor_sees_it() {
    assert_eq!(Var::of(interpret(Read::NotFound)), Var::Missing);
    let b = 7u64.to_le_bytes();
    let ours = Read::Found {
        attrs: ATTRS,
        data: &b,
    };
    assert_eq!(Var::of(interpret(ours)), Var::Value(7));
    let zero = 0u64.to_le_bytes();
    let stored_zero = Read::Found {
        attrs: ATTRS,
        data: &zero,
    };
    // a stored 0 is a value, not a missing variable
    assert_eq!(Var::of(interpret(stored_zero)), Var::Value(0));
    let runtime = Read::Found {
        attrs: ATTRS | ATTR_RT,
        data: &b,
    };
    assert_eq!(Var::of(interpret(runtime)), Var::Missing);
    assert_eq!(Var::of(interpret(Read::Error)), Var::Unreadable);
}

#[test]
fn without_a_tpm_the_variable_alone_decides() {
    let p = decide(Var::Value(7), Tpm::Absent);
    assert_eq!(
        (p.floor, p.write_var, p.action, p.note),
        (Floor::Known(7), None, Action::None, Note::NoTpm)
    );
    assert_eq!(decide(Var::Missing, Tpm::Absent).floor, Floor::Known(0));
    assert_eq!(
        decide(Var::Unreadable, Tpm::Absent).floor,
        Floor::Unreadable
    );
}

#[test]
fn both_there_the_higher_wins_and_the_lower_catches_up() {
    // counter − base = 9 − 2 = 7
    let p = decide(Var::Value(7), found(Value(9), Value(2)));
    assert_eq!(
        (p.floor, p.write_var, p.action, p.note),
        (Floor::Known(7), None, Action::None, Note::None)
    );
    // variable behind (an older copy of the store): written from the TPM
    let p = decide(Var::Value(5), found(Value(9), Value(2)));
    assert_eq!(
        (p.floor, p.write_var, p.action, p.note),
        (Floor::Known(7), Some(7), Action::None, Note::Restored(7))
    );
    // TPM behind (the last start ran out of increments, or a raise failed there): caught up
    let p = decide(Var::Value(9), found(Value(9), Value(2)));
    assert_eq!(
        (p.floor, p.write_var, p.action),
        (Floor::Known(9), None, Action::Raise(9))
    );
    // wrapping: a base above the counter
    let p = decide(Var::Value(3), found(Value(1), Value(u64::MAX - 1)));
    assert_eq!(p.floor, Floor::Known(3));
    assert_eq!(p.action, Action::None);
}

#[test]
fn a_cleared_variable_store_does_not_lower_the_floor() {
    let p = decide(Var::Missing, found(Value(9), Value(2)));
    assert_eq!(
        (p.floor, p.write_var, p.action, p.note),
        (Floor::Known(7), Some(7), Action::None, Note::Restored(7))
    );
}

#[test]
fn removed_tpm_indices_are_made_again_from_the_variable() {
    let p = decide(Var::Value(7), found(Missing, Missing));
    assert_eq!(p.floor, Floor::Known(7));
    assert_eq!(p.write_var, None);
    assert_eq!(p.note, Note::Anchored(7));
    assert_eq!(
        p.action,
        Action::Provision(Provision {
            floor: 7,
            undefine_counter: false,
            define_counter: true,
            increment: true,
            undefine_base: false,
            define_base: true,
        })
    );
}

#[test]
fn a_new_device_writes_the_variable_before_the_tpm() {
    let p = decide(Var::Missing, found(Missing, Missing));
    assert_eq!(p.floor, Floor::Known(0));
    assert_eq!(p.write_var, Some(0));
    assert!(matches!(
        p.action,
        Action::Provision(Provision { floor: 0, .. })
    ));
}

#[test]
fn half_an_anchor_is_repaired_only_while_the_variable_is_there() {
    let cases = [
        // counter there, base never written (a cut while provisioning): write + lock the base
        (Value(4), Open, (false, false, false, false, false)),
        (Value(4), Missing, (false, false, false, false, true)),
        // counter never incremented
        (Unwritten, Missing, (false, false, true, false, true)),
        (Unwritten, Open, (false, false, true, false, false)),
        // a locked base without its counter can only be replaced
        (Missing, Value(4), (false, true, true, true, true)),
        (Unwritten, Value(4), (false, false, true, true, true)),
        // foreign indices in our places
        (Foreign, Value(4), (true, true, true, true, true)),
        (Value(4), Foreign, (false, false, false, true, true)),
    ];
    for (counter, base, (uc, dc, inc, ub, db)) in cases {
        let p = decide(Var::Value(3), found(counter, base));
        assert_eq!(p.floor, Floor::Known(3), "{counter:?} {base:?}");
        assert_eq!(
            p.action,
            Action::Provision(Provision {
                floor: 3,
                undefine_counter: uc,
                define_counter: dc,
                increment: inc,
                undefine_base: ub,
                define_base: db,
            }),
            "{counter:?} {base:?}"
        );
        // the same TPM without the variable: no kernel starts
        let p = decide(Var::Missing, found(counter, base));
        assert_eq!(
            (p.floor, p.action, p.note),
            (Floor::Unreadable, Action::None, Note::Damaged),
            "{counter:?} {base:?}"
        );
    }
}

#[test]
fn a_failing_tpm_never_lowers_the_floor() {
    let p = decide(Var::Value(7), Tpm::Error);
    assert_eq!(
        (p.floor, p.action, p.note),
        (Floor::Known(7), Action::None, Note::TpmError)
    );
    // no variable and a TPM that cannot be read: not 0
    let p = decide(Var::Missing, Tpm::Error);
    assert_eq!((p.floor, p.note), (Floor::Unreadable, Note::TpmError));
}

#[test]
fn a_damaged_variable_stays_unreadable() {
    for tpm in [
        found(Value(9), Value(2)),
        found(Missing, Missing),
        found(Value(1), Open),
        Tpm::Error,
    ] {
        let p = decide(Var::Unreadable, tpm);
        assert_eq!(
            (p.floor, p.write_var, p.action),
            (Floor::Unreadable, None, Action::None)
        );
    }
}

#[test]
fn increments_per_start_are_bounded() {
    assert_eq!(increments(12, 5, 9, MAX_INCREMENTS), 2);
    assert_eq!(increments(12, 5, 7, MAX_INCREMENTS), 0);
    assert_eq!(increments(12, 5, 3, MAX_INCREMENTS), 0);
    assert_eq!(increments(0, 0, 1000, MAX_INCREMENTS), 64);
    // the next start goes on from where this one stopped
    assert_eq!(increments(64, 0, 1000, MAX_INCREMENTS), 64);
    assert_eq!(increments(960, 0, 1000, MAX_INCREMENTS), 40);
    // wrapping base
    assert_eq!(increments(1, u64::MAX, 5, MAX_INCREMENTS), 3);
}

/// What the machine keeps over a power cut: the variable and the TPM's two indices.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Machine {
    var: Var,
    counter: Index,
    base: Index,
    /// The highest value any counter of this TPM ever had; a new counter goes on from there.
    highest: u64,
}

/// The power goes.
#[derive(Debug, PartialEq)]
struct Cut;

impl Machine {
    fn new() -> Self {
        Machine {
            var: Var::Missing,
            counter: Missing,
            base: Missing,
            highest: 0,
        }
    }

    fn tpm_floor(&self) -> Option<u64> {
        match (self.counter, self.base) {
            (Value(c), Value(b)) => Some(c.wrapping_sub(b)),
            _ => None,
        }
    }

    fn provision(&mut self, p: Provision, left: &mut u32) -> Result<(), Cut> {
        let mut written = 0;
        for step in p.steps() {
            tick(left)?;
            match step {
                Step::UndefineCounter => self.counter = Missing,
                Step::UndefineBase => self.base = Missing,
                Step::DefineCounter => self.counter = Unwritten,
                Step::Increment => {
                    self.highest += 1;
                    self.counter = Value(self.highest);
                }
                Step::DefineBase => self.base = Open,
                Step::WriteBase => {
                    let Value(c) = self.counter else {
                        panic!("base written without a counter: {self:?}")
                    };
                    written = c.wrapping_sub(p.floor);
                }
                Step::LockBase => self.base = Value(written),
            }
        }
        Ok(())
    }

    fn raise(&mut self, target: u64, left: &mut u32) -> Result<(), Cut> {
        let (Value(c), Value(b)) = (self.counter, self.base) else {
            return Ok(());
        };
        match raise(c, b, target, true) {
            Raise::Nothing => Ok(()),
            Raise::Anew(p) => self.provision(p, left),
            Raise::Increment(n) => {
                for i in 1..=n {
                    tick(left)?;
                    self.counter = Value(c + i);
                    self.highest = self.highest.max(c + i);
                }
                Ok(())
            }
        }
    }

    /// One start (`nvfloor::start`, then `floor::gate` for a confirmed kernel `version`) that is cut after
    /// `left` commands: the floor in force at its end.
    fn start(&mut self, version: Option<u64>, left: &mut u32) -> Result<Floor, Cut> {
        let plan = decide(self.var, found(self.counter, self.base));
        if let Some(v) = plan.write_var {
            tick(left)?;
            self.var = Var::Value(v);
        }
        match plan.action {
            Action::None => {}
            Action::Raise(target) => self.raise(target, left)?,
            Action::Provision(p) => self.provision(p, left)?,
        }
        let mut floor = plan.floor;
        if let (Floor::Known(now), Some(v)) = (floor, version) {
            if v > now {
                tick(left)?;
                self.var = Var::Value(v);
                floor = Floor::Known(v);
                self.raise(v, left)?;
            }
        }
        Ok(floor)
    }
}

fn tick(left: &mut u32) -> Result<(), Cut> {
    *left = left.checked_sub(1).ok_or(Cut)?;
    Ok(())
}

/// Cuts the start that confirms `version` after every command, and the start after that one again.
fn cut_everywhere(before: Machine, version: u64) {
    let floor_before = match { before }.start(None, &mut 1000) {
        Ok(Floor::Known(v)) => v,
        other => panic!("{before:?}: {other:?}"),
    };
    for first in 0..1000 {
        let mut m = before;
        let done = m.start(Some(version), &mut { first }).is_ok();
        for second in 0..1000 {
            let mut m = m;
            let done = m.start(None, &mut { second }).is_ok();
            // a third start, undisturbed: a floor that never fell, then the confirmed release again
            let Ok(Floor::Known(now)) = m.start(None, &mut 1000) else {
                panic!("cut {first}/{second}: no floor in {m:?}");
            };
            assert!(now >= floor_before, "cut {first}/{second}: {now} {m:?}");
            assert_eq!(m.tpm_floor(), Some(now), "cut {first}/{second}: {m:?}");
            assert_eq!(m.start(Some(version), &mut 1000), Ok(Floor::Known(version)));
            assert_eq!(m.tpm_floor(), Some(version), "cut {first}/{second}: {m:?}");
            // now the variable store may be cleared: the TPM alone holds the floor
            m.var = Var::Missing;
            assert_eq!(m.start(None, &mut 1000), Ok(Floor::Known(version)));
            if done {
                break;
            }
        }
        if done {
            return;
        }
    }
    panic!("the start never ended");
}

#[test]
fn a_cut_between_any_two_commands_never_lowers_or_loses_the_floor() {
    let mut used = Machine::new();
    used.start(Some(9010), &mut 1000).unwrap();
    // a new device; the next release; a jump too far for increments
    cut_everywhere(Machine::new(), 7);
    cut_everywhere(Machine::new(), 9010);
    cut_everywhere(used, 9011);
    cut_everywhere(used, 9500);
    // parts of the anchor lost or not ours, the variable there
    for (counter, base) in [(Missing, used.base), (Foreign, Foreign), (used.counter, Open)] {
        cut_everywhere(Machine { counter, base, ..used }, 9012);
    }
    // the variable store cleared
    cut_everywhere(Machine { var: Var::Missing, ..used }, 9012);
}

#[test]
fn a_new_device_has_the_whole_floor_in_the_tpm_after_its_first_start() {
    let mut m = Machine::new();
    assert_eq!(m.start(Some(9010), &mut 1000), Ok(Floor::Known(9010)));
    assert_eq!(m.tpm_floor(), Some(9010));
    // a device whose TPM lags behind (an older loader counted up 64 per start) catches up at once
    let mut old = Machine {
        var: Var::Value(9010),
        counter: Value(65),
        base: Value(1),
        highest: 65,
    };
    assert_eq!(old.start(None, &mut 1000), Ok(Floor::Known(9010)));
    assert_eq!(old.tpm_floor(), Some(9010));
}

#[test]
fn the_base_is_only_replaced_when_the_variable_holds_the_floor() {
    assert_eq!(raise(10, 0, 1000, false), Raise::Increment(64));
    assert!(matches!(raise(10, 0, 1000, true), Raise::Anew(_)));
    assert_eq!(raise(10, 0, 74, true), Raise::Increment(64));
    assert_eq!(raise(10, 0, 10, true), Raise::Nothing);
}
