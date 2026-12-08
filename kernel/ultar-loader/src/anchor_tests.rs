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
