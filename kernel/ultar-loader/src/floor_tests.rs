//! The rollback floor of the loader (P3.3): reading the variable, admitting, raising.

use super::*;

fn bytes(v: u64) -> [u8; 8] {
    v.to_le_bytes()
}

#[test]
fn a_missing_variable_is_floor_zero() {
    let f = interpret(Read::NotFound);
    assert_eq!(f.floor, Floor::Known(0));
    assert!(!f.foreign);
}

#[test]
fn only_the_boot_services_variable_counts() {
    let b = bytes(7);
    let ours = interpret(Read::Found {
        attrs: ATTRS,
        data: &b,
    });
    assert_eq!(ours.floor, Floor::Known(7));
    assert!(!ours.foreign);
    // made by the running system (runtime attribute): not taken, deleted before the next write
    let rt = interpret(Read::Found {
        attrs: ATTRS | ATTR_RT,
        data: &bytes(u64::MAX),
    });
    assert_eq!(rt.floor, Floor::Known(0));
    assert!(rt.foreign);
    let rt_only = interpret(Read::Found {
        attrs: ATTR_BS | ATTR_RT,
        data: &b,
    });
    assert!(rt_only.foreign);
}

#[test]
fn a_damaged_variable_refuses_instead_of_assuming_zero() {
    for read in [
        Read::Found {
            attrs: ATTRS,
            data: &[1, 2, 3],
        },
        Read::Found {
            attrs: ATTRS,
            data: &[0; 9],
        },
        // volatile: only boot-time code could make it; not the floor
        Read::Found {
            attrs: ATTR_BS,
            data: &bytes(3),
        },
        Read::Error,
    ] {
        assert_eq!(interpret(read).floor, Floor::Unreadable, "{read:?}");
    }
}

fn run(
    floor: &mut Floor,
    version: u64,
    confirmed: bool,
    store_ok: bool,
) -> (Result<Gate, ImageError>, Vec<u64>) {
    let mut written = Vec::new();
    let r = gate(floor, version, confirmed, &mut |v| {
        written.push(v);
        store_ok
    });
    (r, written)
}

#[test]
fn older_kernels_are_refused_equal_and_newer_start() {
    let mut f = Floor::Known(7);
    assert_eq!(
        run(&mut f, 6, true, true),
        (Err(ImageError::Rollback), vec![])
    );
    assert_eq!(
        run(&mut f, 0, false, true),
        (Err(ImageError::Rollback), vec![])
    );
    assert_eq!(run(&mut f, 7, true, true), (Ok(Gate::Admitted), vec![]));
    assert_eq!(f, Floor::Known(7));
    assert!(ImageError::Rollback.is_rollback());
    assert_eq!(ImageError::Rollback.text(), "older-than-floor");
}

#[test]
fn only_a_confirmed_start_raises_the_floor() {
    let mut f = Floor::Known(7);
    // a trial of a newer release starts, the floor stays: the old slot is still the fallback
    assert_eq!(run(&mut f, 9, false, true), (Ok(Gate::Admitted), vec![]));
    assert_eq!(f, Floor::Known(7));
    // confirmed: raised and written once
    assert_eq!(run(&mut f, 9, true, true), (Ok(Gate::Raised(9)), vec![9]));
    assert_eq!(f, Floor::Known(9));
    // from now on the old release is refused
    assert_eq!(
        run(&mut f, 7, true, true),
        (Err(ImageError::Rollback), vec![])
    );
    // nothing written when the version equals the floor
    assert_eq!(run(&mut f, 9, true, true), (Ok(Gate::Admitted), vec![]));
}

#[test]
fn a_failed_write_starts_the_kernel_and_keeps_the_floor() {
    let mut f = Floor::Known(0);
    assert_eq!(
        run(&mut f, 5, true, false),
        (Ok(Gate::RaiseFailed(5)), vec![5])
    );
    assert_eq!(f, Floor::Known(0));
}

#[test]
fn an_unreadable_floor_starts_no_kernel() {
    let mut f = Floor::Unreadable;
    for (v, c) in [(0, false), (u64::MAX, true)] {
        assert_eq!(
            run(&mut f, v, c, true),
            (Err(ImageError::FloorUnreadable), vec![])
        );
    }
    assert!(ImageError::FloorUnreadable.is_rollback());
}

#[test]
fn decimal_digits() {
    let mut b = [0u8; 20];
    assert_eq!(decimal(0, &mut b), "0");
    assert_eq!(decimal(1_002_003, &mut b), "1002003");
    assert_eq!(decimal(u64::MAX, &mut b), "18446744073709551615");
}
