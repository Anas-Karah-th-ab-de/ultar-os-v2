//! Host tests of the kernel's user namespace maps (`isolation/userns.rs`, OFFEN-PLAN 3.18, P1.2).

use crate::userns::*;

#[test]
fn parses_lines_and_refuses_what_is_not_a_map() {
    assert_eq!(
        parse("0 4711 1\n").unwrap(),
        [Line {
            inside: 0,
            outside: 4711,
            count: 1
        }]
    );
    assert_eq!(
        parse("  0   4711   1  \n\n 20000 20000 100").unwrap().len(),
        2
    );
    for bad in [
        "",
        "\n",
        "0 1",
        "0 1 0",
        "0 1 2 3",
        "a 1 1",
        "-1 1 1",
        "0 4294967295 2",
        "4294967295 0 2",
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
    // overlapping inside or outside ranges
    assert!(parse("0 10 5\n2 100 1").is_err());
    assert!(parse("0 10 5\n100 12 1").is_err());
    // at most MAX_LINES
    let many: String = (0..=MAX_LINES as u32)
        .map(|i| format!("{} {} 1\n", i * 10, i * 10))
        .collect();
    assert!(parse(&many).is_err());
}

#[test]
fn outside_ids_stay_within_reach() {
    let m = |t: &str| parse(t).unwrap();
    // root inside on its own id: allowed, id 0 mapped
    assert_eq!(
        check(&m("0 4711 1"), &[4711, 4711, 4711], None),
        Ok((4711, 4711, true))
    );
    // root inside on another id than its own and without a window: refused
    assert!(check(&m("0 4712 1"), &[4711], None).is_err());
    // a window covers a range with equal inside and outside ids
    assert_eq!(
        check(&m("20000 20000 100"), &[805], Some((20000, 50015))),
        Ok((20000, 20099, false))
    );
    // beyond the window, or ids translated (inside != outside, not 0): refused
    assert!(check(&m("50000 50000 100"), &[805], Some((20000, 50015))).is_err());
    assert!(check(&m("1000 20000 1"), &[805], Some((20000, 50015))).is_err());
    // id 0 inside for a range: refused (one outside id only)
    assert!(check(&m("0 20000 2"), &[805], Some((20000, 50015))).is_err());
    // never the host's root
    assert!(check(&m("0 0 1"), &[4711], Some((20000, 50015))).is_err());
}

#[test]
fn shows_the_identity_map_until_written() {
    assert_eq!(text(None), "         0          0 4294967295\n");
    let m = parse("0 4711 1").unwrap();
    assert_eq!(text(Some(&m)), "         0       4711          1\n");
    assert_eq!(map_file("/proc/self/uid_map"), Some(("self", "uid_map")));
    assert_eq!(map_file("/proc/42/setgroups"), Some(("42", "setgroups")));
    assert_eq!(map_file("/proc/42/maps"), None);
    assert_eq!(map_file("/sys/42/uid_map"), None);
}
