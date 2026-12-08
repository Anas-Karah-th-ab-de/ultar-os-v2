//! The rescue image's floor: the variable, admitting, raising, the fingerprint.

use super::*;
use crate::floor::ATTR_BS;

fn rec(version: u64, size: u64, b: u8) -> Record {
    Record {
        version,
        size,
        print: [b; 32],
    }
}

#[test]
fn the_record_round_trips() {
    let r = rec(7, 4_700_000, 0x5A);
    let e = r.encode();
    assert_eq!(&e[0..8], &7u64.to_le_bytes());
    assert_eq!(Record::decode(&e), Some(r));
    assert_eq!(Record::decode(&e[..47]), None);
    assert_eq!(Record::decode(&[0; 49]), None);
}

#[test]
fn only_our_variable_counts() {
    let e = rec(7, 10, 1).encode();
    assert_eq!(
        interpret(Read::Found {
            attrs: ATTRS,
            data: &e
        }),
        (State::Known(Some(rec(7, 10, 1))), false)
    );
    assert_eq!(interpret(Read::NotFound), (State::Known(None), false));
    // made at runtime: not taken, deleted
    assert_eq!(
        interpret(Read::Found {
            attrs: ATTRS | ATTR_RT,
            data: &e
        }),
        (State::Known(None), true)
    );
    for read in [
        Read::Found {
            attrs: ATTR_BS,
            data: &e,
        },
        Read::Found {
            attrs: ATTRS,
            data: &e[..8],
        },
        Read::Error,
    ] {
        assert_eq!(interpret(read), (State::Unreadable, false), "{read:?}");
    }
}

#[test]
fn an_older_rescue_image_is_refused() {
    let s = State::Known(Some(rec(7, 10, 1)));
    assert_eq!(admit(s, 6), Err(ImageError::Rollback));
    assert_eq!(admit(s, 7), Ok(()));
    assert_eq!(admit(s, 9), Ok(()));
    assert_eq!(admit(State::Known(None), 0), Ok(()));
    assert_eq!(
        admit(State::Unreadable, u64::MAX),
        Err(ImageError::FloorUnreadable)
    );
}

#[test]
fn the_file_is_checked_again_only_when_it_changed() {
    let s = State::Known(Some(rec(7, 10, 1)));
    assert!(!needs_check(s, 10, &[1; 32]));
    assert!(needs_check(s, 11, &[1; 32]));
    assert!(needs_check(s, 10, &[2; 32]));
    assert!(needs_check(State::Known(None), 10, &[1; 32]));
    assert!(!needs_check(State::Unreadable, 10, &[1; 32]));
}

#[test]
fn a_check_raises_never_lowers_and_follows_the_file() {
    let s = State::Known(Some(rec(7, 10, 1)));
    // newer signed image: raised
    assert_eq!(after_check(s, 12, [2; 32], Some(9)), Some(rec(9, 12, 2)));
    // older signed or unsigned image: the floor stays, the fingerprint follows (not read again)
    assert_eq!(after_check(s, 12, [2; 32], Some(5)), Some(rec(7, 12, 2)));
    assert_eq!(after_check(s, 12, [2; 32], None), Some(rec(7, 12, 2)));
    // nothing changed: nothing written
    assert_eq!(after_check(s, 10, [1; 32], Some(7)), None);
    // first look on a new device
    assert_eq!(
        after_check(State::Known(None), 10, [1; 32], Some(3)),
        Some(rec(3, 10, 1))
    );
    assert_eq!(
        after_check(State::Known(None), 10, [1; 32], None),
        Some(rec(0, 10, 1))
    );
    // a damaged variable is not overwritten
    assert_eq!(after_check(State::Unreadable, 10, [1; 32], Some(9)), None);
}

#[test]
fn the_fingerprint_sees_size_head_and_tail() {
    let head = [1u8; END];
    let tail = [2u8; END];
    let f = fingerprint(100_000, &head, &tail);
    assert_ne!(f, fingerprint(100_001, &head, &tail));
    let mut t2 = tail;
    t2[END - 1] ^= 1; // the signature trailer is at the very end
    assert_ne!(f, fingerprint(100_000, &head, &t2));
    let mut h2 = head;
    h2[0] ^= 1;
    assert_ne!(f, fingerprint(100_000, &h2, &tail));
    assert_eq!(f, fingerprint(100_000, &head, &tail));
}
