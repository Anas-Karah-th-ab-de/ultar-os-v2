//! Tests of `raw.rs`.

use super::*;

#[test]
fn a_peer_outside_our_pid_namespace_is_accepted_with_its_user_id() {
    let c = parse_ucred([0, 1000, 100], 12).unwrap();
    assert_eq!((c.pid, c.uid, c.gid), (0, 1000, 100));
    assert_eq!(
        parse_ucred([0, 0, 0], 12).unwrap().uid,
        0,
        "a root peer is root"
    );
}

#[test]
fn a_short_answer_or_an_unconnected_socket_is_refused() {
    assert!(
        parse_ucred([0, 0, 0], 4).is_err(),
        "old kernel: four zero bytes"
    );
    assert!(parse_ucred([7, 1000, 100], 8).is_err());
    assert!(parse_ucred([0, u32::MAX, u32::MAX], 12).is_err());
}
