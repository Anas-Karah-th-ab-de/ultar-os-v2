//! Keep-alive and the user timeout (`ultar_tcp::alive`), with the numbers of Linux.

use ultar_tcp::alive::{Alive, Due, Wish};

/// Seconds at which the peer is asked between `from` and `until`, looked at every 100 ms, and the
/// one at which the connection ends.
fn questions(a: &mut Alive, from: u64, until: u64) -> (Vec<u64>, Option<u64>) {
    let mut asked = Vec::new();
    for ms in (from * 1000..=until * 1000).step_by(100) {
        match a.quiet(ms) {
            Due::Nothing => {}
            Due::Ask => asked.push(ms / 1000),
            Due::End => return (asked, Some(ms / 1000)),
        }
    }
    (asked, None)
}

/// Keep-alive with these times, silent since second 0.
fn wishes(idle: i32, every: i32, count: i32, limit: i32) -> Alive {
    let mut a = Alive::default();
    let times = [(Wish::Idle, idle), (Wish::Every, every), (Wish::Count, count)];
    assert!(times.iter().all(|&(w, v)| a.set(w, v, 0)));
    assert!(a.set(Wish::Limit, limit, 0) && a.set(Wish::On, 1, 0));
    a
}

#[test]
fn the_numbers_are_those_of_linux() {
    let mut a = Alive::default();
    let all = [Wish::On, Wish::Idle, Wish::Every, Wish::Count, Wish::Limit];
    assert_eq!(all.map(|w| a.get(w)), [0, 7200, 75, 9, 0]);
    assert_eq!(questions(&mut a, 0, 100_000), (vec![], None), "nobody wished it");
    assert!(a.set(Wish::On, 1, 0));
    let nine = (0..9).map(|n| 7200 + 75 * n).collect();
    assert_eq!(questions(&mut a, 0, 100_000), (nine, Some(7200 + 9 * 75)));
}

#[test]
fn an_answer_ends_the_doubt() {
    let mut a = wishes(10, 2, 3, 0);
    assert_eq!(questions(&mut a, 0, 13), (vec![10, 12], None));
    a.hears(13_000);
    assert_eq!(questions(&mut a, 13, 40), (vec![23, 25, 27], Some(29)));
}

#[test]
fn the_silence_counts_from_when_it_is_switched_on() {
    let mut a = wishes(10, 2, 3, 0);
    assert!(a.set(Wish::On, 0, 0) && a.set(Wish::On, 1, 500_000) && a.set(Wish::On, 1, 505_000));
    assert_eq!(questions(&mut a, 500, 511), (vec![510], None));
}

/// The program's limit replaces the count: longer than it, shorter than the first question.
#[test]
fn a_user_timeout_alone_says_when_it_is_over() {
    let (asked, end) = questions(&mut wishes(10, 5, 2, 30_000), 0, 100);
    assert_eq!((asked, end), (vec![10, 15, 20, 25], Some(30)));
    assert_eq!(questions(&mut wishes(10, 5, 2, 1000), 0, 100), (vec![10], Some(15)));
}

#[test]
fn data_without_an_answer_waits_as_long_as_the_program_allows() {
    let mut a = wishes(10, 5, 2, 5000);
    a.waits(1000);
    assert!(a.limits() && !a.over(5999, 3) && a.over(6000, 1));
    assert!(!a.over(60_000, 0), "it goes out a second time first");
    let mut none = wishes(10, 5, 2, 0);
    none.waits(1000);
    assert!(!none.limits() && !none.over(u64::MAX, 100), "the stack's own count holds");
}

#[test]
fn values_linux_refuses_change_nothing() {
    let mut a = wishes(1, 32_767, 127, i32::MAX);
    for (wish, most) in [(Wish::Idle, 32_767), (Wish::Every, 32_767), (Wish::Count, 127)] {
        let was = a.get(wish);
        assert!([0, -1, i32::MIN, most + 1].iter().all(|&v| !a.set(wish, v, 0)), "{wish:?}");
        assert_eq!(a.get(wish), was, "{wish:?}");
        assert!(a.set(wish, most, 0) && a.set(wish, 1, 0));
    }
    assert!(!a.set(Wish::Limit, -1, 0) && a.set(Wish::Limit, 0, 0));
}

#[test]
fn a_connection_takes_over_what_its_listener_wished() {
    let mut listener = wishes(10, 2, 3, 0);
    questions(&mut listener, 0, 12);
    let mut c = listener.child(100_000);
    assert_eq!(questions(&mut c, 100, 200), (vec![110, 112, 114], Some(116)));
}

#[test]
fn the_options_have_the_numbers_of_linux() {
    let all = [(1, 9), (6, 4), (6, 5), (6, 6), (6, 18)].map(|(level, opt)| Wish::of(level, opt));
    let names = [Wish::On, Wish::Idle, Wish::Every, Wish::Count, Wish::Limit].map(Some);
    assert_eq!(all, names);
    assert!([(1, 4), (6, 9), (0, 4), (6, 1)].iter().all(|&(l, o)| Wish::of(l, o).is_none()));
}
