//! Host tests of the kernel's user namespaces (`isolation/userns.rs`, OFFEN-PLAN 3.18, P1.2).

use crate::userns::*;
use std::sync::Arc;

const EPERM: i64 = 1;
const EINVAL: i64 = 22;
/// The id window of a service with ids for its containers.
const WINDOW: Option<(u32, u32)> = Some((20000, 90000));

fn first() -> Arc<UserNs> {
    UserNs::child(None, 805).unwrap()
}

/// Both maps from `text`.
fn mapped(ns: &UserNs, text: &str, own: &[u32]) {
    ns.write(Kind::User, text, own, WINDOW).unwrap();
    ns.write(Kind::Group, text, own, WINDOW).unwrap();
}

/// The usual container: root is the person, everybody else comes from the window.
fn container() -> Arc<UserNs> {
    let ns = first();
    mapped(&ns, "0 805 1\n1 20000 65536\n", &[805]);
    ns
}

#[test]
fn what_is_not_a_map_is_refused() {
    let ns = first();
    let write = |t: &str| ns.write(Kind::User, t, &[4711, 4712, 4713], Some((0, u32::MAX)));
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
        // "leave unchanged" is no id
        "4294967295 5 1",
        "5 4294967295 1",
        // overlapping inside or outside ranges
        "0 10 5\n2 100 1",
        "0 10 5\n100 12 1",
    ] {
        assert_eq!(write(bad), Err(-EINVAL), "{bad:?}");
    }
    let many: String = (0..=MAX_LINES as u32)
        .map(|i| format!("{} {} 1\n", i * 10, i * 10))
        .collect();
    assert_eq!(write(&many), Err(-EINVAL));
    assert_eq!(write("  0   4711   1  \n\n 20000 30000 100"), Ok((4711, 30099)));
    assert_eq!(write("0 4711 1"), Err(-EPERM), "once");
}

#[test]
fn outside_ids_stay_within_the_reach_of_who_writes() {
    let try_it = |t: &str, own: &[u32], w| first().write(Kind::User, t, own, w);
    assert_eq!(try_it("0 4711 1", &[4711; 3], None), Ok((4711, 4711)));
    assert_eq!(try_it("0 4712 1", &[4711], None), Err(-EPERM));
    assert_eq!(try_it("0 4711 2", &[4711], None), Err(-EPERM), "one's own id alone");
    assert_eq!(try_it("20000 20000 100", &[805], WINDOW), Ok((20000, 20099)));
    assert_eq!(try_it("1000 20000 1", &[805], WINDOW), Ok((20000, 20000)));
    assert_eq!(try_it("0 20000 65536", &[805], WINDOW), Ok((20000, 85535)));
    // beyond the window at either end
    assert_eq!(try_it("0 80000 20000", &[805], WINDOW), Err(-EPERM));
    assert_eq!(try_it("0 19999 2", &[805], WINDOW), Err(-EPERM));
    // never the root of the system, not beside a good line either
    assert_eq!(try_it("0 0 1", &[4711], WINDOW), Err(-EPERM));
    assert_eq!(try_it("5 20000 1\n0 0 1", &[805], WINDOW), Err(-EPERM));
}

#[test]
fn names_go_in_and_out() {
    let ns = container();
    for (name, id) in [(0, 805), (1, 20000), (1000, 20999), (65536, 85535)] {
        assert_eq!(ns.named(Kind::User, name), Some(id), "{name}");
        assert_eq!(ns.shown(Kind::Group, id), name, "{id}");
    }
    // who has no name here is nobody, and nobody can name them
    for id in [0, 804, 806, 19999, 85536, 4_000_000_000] {
        assert_eq!(ns.shown(Kind::User, id), NOBODY, "{id}");
    }
    assert_eq!(ns.named(Kind::User, 65537), None);
    assert_eq!(ns.range(), Some((805, 85535)));
    // users and groups apart; before the map: as outside
    let ns = first();
    ns.write(Kind::User, "0 805 1", &[805], None).unwrap();
    assert_eq!((ns.shown(Kind::User, 805), ns.shown(Kind::Group, 805)), (0, 805));
    assert_eq!((ns.named(Kind::User, 7), ns.named(Kind::Group, 7)), (None, Some(7)));
}

#[test]
fn a_namespace_in_a_namespace() {
    let outer = container();
    // one made before the outer maps are there would have no meaning
    assert_eq!(UserNs::child(Some(&first()), 805).map(|_| ()), Err(-EPERM));
    let inner = UserNs::child(Some(&outer), 805).unwrap();
    assert_eq!(inner.shown(Kind::User, 805), 0, "as outside until it has a map");
    // its lines name ids of the outer one; root inside is user 1000 there
    let window = Some((805, 85535));
    let write = |t: &str| inner.write(Kind::User, t, &[20999], window);
    assert_eq!(write("0 65537 1"), Err(-EPERM), "the outer one has no such id");
    assert_eq!(write("0 0 5"), Err(-EPERM), "not across two lines of the outer map");
    assert_eq!(write("0 1000 1\n1 2000 100"), Ok((20999, 22098)));
    inner.write(Kind::Group, "0 1000 1", &[20999], window).unwrap();
    assert_eq!(inner.named(Kind::User, 0), Some(20999));
    assert_eq!(inner.shown(Kind::User, 805), NOBODY, "the outer root has no name here");
    // the reach of the writer counts, not only what the outer namespace has
    let other = UserNs::child(Some(&outer), 805).unwrap();
    assert_eq!(other.write(Kind::User, "0 5000 1", &[20999], None), Err(-EPERM));
    assert!(inner.below(Some(&outer)) && inner.below(None) && outer.below(None));
    assert!(!outer.below(Some(&inner)) && !inner.below(Some(&inner)) && !inner.below(Some(&other)));
}

#[test]
fn not_deeper_than_linux() {
    let mut ns = first();
    mapped(&ns, "0 805 1", &[805]);
    for _ in 1..MAX_LEVEL {
        ns = UserNs::child(Some(&ns), 805).unwrap();
        ns.write(Kind::User, "0 0 1", &[805], None).unwrap();
        ns.write(Kind::Group, "0 0 1", &[805], None).unwrap();
    }
    assert_eq!(ns.named(Kind::User, 0), Some(805));
    assert_eq!(UserNs::child(Some(&ns), 805).map(|_| ()), Err(-28));
}

#[test]
fn the_text_of_a_map_depends_on_who_reads() {
    let line = |a: i64, b: i64, c: i64| format!("{a:>10} {b:>10} {c:>10}\n");
    assert_eq!(identity(), "         0          0 4294967295\n");
    let outer = container();
    let text = |ns: &Arc<UserNs>, r: Option<&Arc<UserNs>>| ns.text(Kind::User, r);
    let both = line(0, 805, 1) + &line(1, 20000, 65536);
    assert_eq!(text(&outer, None), both);
    assert_eq!(text(&outer, Some(&outer)), both, "inside: ids of the namespace around");
    let inner = UserNs::child(Some(&outer), 805).unwrap();
    assert_eq!(text(&inner, None), identity(), "not written yet");
    inner.write(Kind::User, "0 1000 1", &[20999], None).unwrap();
    assert_eq!(text(&inner, None), line(0, 20999, 1));
    assert_eq!(text(&inner, Some(&outer)), line(0, 1000, 1));
    assert_eq!(text(&inner, Some(&inner)), line(0, 1000, 1));
    // a reader whose own namespace has no name for it
    let side = first();
    side.write(Kind::User, "0 805 1", &[805], None).unwrap();
    assert_eq!(text(&inner, Some(&side)), line(0, 0xffff_ffff, 1));
}

#[test]
fn setgroups_can_only_be_denied() {
    let ns = first();
    assert_eq!(ns.write_setgroups("allow\n"), Ok(()));
    assert!(!ns.setgroups_denied());
    assert_eq!(ns.write_setgroups("deny"), Ok(()));
    assert_eq!(ns.write_setgroups("allow"), Err(-EPERM));
    assert_eq!(ns.write_setgroups("vielleicht"), Err(-EPERM));
    assert!(ns.setgroups_denied());
}

#[test]
fn the_files_of_a_process() {
    assert_eq!(map_file("/proc/self/uid_map"), Some(("self", "uid_map")));
    assert_eq!(map_file("/proc/42/setgroups"), Some(("42", "setgroups")));
    assert_eq!(map_file("/proc/42/maps"), None);
    assert_eq!(map_file("/sys/42/uid_map"), None);
}
