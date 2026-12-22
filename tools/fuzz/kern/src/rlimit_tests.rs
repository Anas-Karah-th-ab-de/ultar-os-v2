//! Host tests of the kernel's limit rules (`rlimit/regel.rs`, OFFEN-PLAN 7.15), Linux as reference.

use crate::rlimit_regel::*;

#[test]
fn fsize_bounds_growing_only() {
    // growing beyond the soft limit: refused (EFBIG + SIGXFSZ), up to it: allowed
    assert!(!laenge_erlaubt(1000, 0, 1001));
    assert!(laenge_erlaubt(1000, 0, 1000));
    // shrinking or keeping is always allowed, even above the limit
    assert!(laenge_erlaubt(1000, 5000, 4000));
    assert!(laenge_erlaubt(1000, 5000, 5000));
    assert!(laenge_erlaubt(1000, 5000, 0));
    // unlimited
    assert!(laenge_erlaubt(INF, 0, u64::MAX));
    // a file already above it may not grow further
    assert!(!laenge_erlaubt(1000, 5000, 5001));
}

#[test]
fn fsize_write_is_cut_then_refused() {
    assert_eq!(schreiben_kuerzen(1000, 0, 1500), Some(1000));
    assert_eq!(schreiben_kuerzen(1000, 900, 10), Some(10));
    assert_eq!(schreiben_kuerzen(1000, 1000, 10), None);
    assert_eq!(schreiben_kuerzen(1000, 2000, 10), None);
    assert_eq!(schreiben_kuerzen(1000, 2000, 0), Some(0));
    assert_eq!(schreiben_kuerzen(INF, u64::MAX - 1, 10), Some(10));
}

#[test]
fn nice_lowered_only_within_the_limit_or_with_the_right() {
    // friendlier: always
    assert!(nice_erlaubt(0, 0, 5, false));
    assert!(nice_erlaubt(0, 5, 19, false));
    // back down from 5 to 0 with RLIMIT_NICE 0 (the default): refused, as Linux (EACCES)
    assert!(!nice_erlaubt(0, 5, 0, false));
    assert!(!nice_erlaubt(0, 0, -20, false));
    // RLIMIT_NICE 20 allows down to 0, 40 down to −20
    assert!(nice_erlaubt(20, 5, 0, false));
    assert!(!nice_erlaubt(20, 5, -1, false));
    assert!(nice_erlaubt(40, 0, -20, false));
    // with the right: anything
    assert!(nice_erlaubt(0, 19, -20, true));
}

#[test]
fn real_time_needs_rlimit_rtprio_or_the_right() {
    // SCHED_OTHER → SCHED_FIFO 99 with RLIMIT_RTPRIO 0: refused (EPERM)
    assert!(!echtzeit_erlaubt(0, 0, 0, 1, 99, false));
    assert!(!echtzeit_erlaubt(0, 0, 0, 2, 1, false));
    // within the limit: allowed; above: refused
    assert!(echtzeit_erlaubt(10, 0, 0, 1, 10, false));
    assert!(!echtzeit_erlaubt(10, 0, 0, 1, 11, false));
    // already real time: lowering always, raising only up to the limit
    assert!(echtzeit_erlaubt(0, 1, 50, 1, 20, false));
    assert!(!echtzeit_erlaubt(0, 1, 50, 1, 60, false));
    // classes without real time: always (also back from real time)
    for p in [0u8, 3, 5] {
        assert!(echtzeit_erlaubt(0, 1, 50, p, 0, false));
    }
    // with the right
    assert!(echtzeit_erlaubt(0, 0, 0, 1, 99, true));
}

#[test]
fn another_owners_thread_is_refused() {
    // own group: always
    assert!(fremd_erlaubt(true, 20001, 0, 0, false));
    // same owner by real or effective uid
    assert!(fremd_erlaubt(false, 20001, 20001, 20001, false));
    assert!(fremd_erlaubt(false, 20001, 30000, 20001, false));
    assert!(fremd_erlaubt(false, 20001, 20001, 30000, false));
    // an app (20001) on a system service (805) or root: refused (EPERM)
    assert!(!fremd_erlaubt(false, 20001, 805, 805, false));
    assert!(!fremd_erlaubt(false, 20001, 0, 0, false));
    // with the right
    assert!(fremd_erlaubt(false, 20001, 0, 0, true));
}

#[test]
fn stack_room_follows_rlimit_stack_at_exec() {
    // default 8 MiB, raised 64 MiB, unlimited: the most room; tiny: 128 KiB; pages rounded up
    assert_eq!(stapel_raum(8 << 20), 8 << 20);
    assert_eq!(stapel_raum(64 << 20), 64 << 20);
    assert_eq!(stapel_raum(INF), STAPEL_RAUM_MAX);
    assert_eq!(stapel_raum(1 << 40), STAPEL_RAUM_MAX);
    assert_eq!(stapel_raum(4096), 128 << 10);
    assert_eq!(stapel_raum((1 << 20) + 1), (1 << 20) + 4096);
    // never more than the mapping area leaves (1 GiB below the stack top, vmplace)
    const { assert!(STAPEL_RAUM_MAX < 1 << 30) };
}

#[test]
fn data_limit_on_the_break() {
    assert!(daten_erlaubt(INF, 1 << 40, 1 << 40));
    assert!(daten_erlaubt(1 << 20, 0, 1 << 20));
    assert!(!daten_erlaubt(1 << 20, 0, (1 << 20) + 1));
    assert!(!daten_erlaubt(1 << 20, 1 << 19, (1 << 19) + 4096));
    // shrinking (nothing more) is always allowed, even above the limit
    assert!(daten_erlaubt(1 << 20, 1 << 30, 0));
    assert!(!daten_erlaubt(10, u64::MAX, 1));
}
