//! The rules of record locks (`fcntl`) against a model that keeps every byte by itself.

use crate::reclock_table::{blocker, cut, put, range, Lock, Same, END};

impl Same for u32 {
    fn same(&self, other: &u32) -> bool {
        self == other
    }
}

type Entry = Lock<u32, u32>;

fn lock(on: u32, by: u32, shared: bool, from: u64, to: u64) -> Entry {
    Lock {
        on,
        by,
        user: 0,
        shared,
        from,
        to,
    }
}

/// What the owner has on the file, in order.
fn held(locks: &[Entry], on: u32, by: u32) -> Vec<(bool, u64, u64)> {
    let mut all: Vec<_> = locks
        .iter()
        .filter(|l| l.on == on && l.by == by)
        .map(|l| (l.shared, l.from, l.to))
        .collect();
    all.sort_by_key(|l| l.1);
    all
}

#[test]
fn a_range_is_named_from_the_start_the_position_or_the_end() {
    assert_eq!(range(0, 10, 5, 0, 0), Ok((10, 14)));
    assert_eq!(range(0, 10, 0, 0, 0), Ok((10, END)));
    assert_eq!(range(1, -4, 2, 100, 0), Ok((96, 97)));
    assert_eq!(range(2, -10, 0, 0, 500), Ok((490, END)));
    // a negative length: the bytes before the start
    assert_eq!(range(0, 10, -10, 0, 0), Ok((0, 9)));
    assert_eq!(range(0, 10, -11, 0, 0), Err(-22));
    assert_eq!(range(0, 0, -1, 0, 0), Err(-22));
    assert_eq!(range(0, -1, 5, 0, 0), Err(-22));
    assert_eq!(range(3, 0, 0, 0, 0), Err(-22));
    assert_eq!(range(0, i64::MAX, 1, 0, 0), Ok((END, END)));
    assert_eq!(range(0, i64::MAX, 2, 0, 0), Err(-75));
    assert_eq!(range(1, i64::MAX, 0, 1, 0), Err(-75));
    assert_eq!(range(0, 1, i64::MIN, 0, 0), Err(-22));
    // a position or size beyond what a file can have is no way around the checks
    assert_eq!(range(2, 0, 1, 0, u64::MAX), Ok((END, END)));
}

#[test]
fn an_unlock_in_the_middle_leaves_both_sides_and_neighbours_become_one() {
    let mut locks = Vec::new();
    assert!(!put(&mut locks, lock(1, 1, false, 0, 99)));
    assert!(cut(&mut locks, &lock(1, 1, false, 40, 59)));
    assert_eq!(held(&locks, 1, 1), [(false, 0, 39), (false, 60, 99)]);
    // the gap is free for another, its sides are not
    let other = |from, to| lock(1, 2, true, from, to);
    assert!(blocker(&locks, &other(40, 59)).is_none());
    assert_eq!(blocker(&locks, &other(59, 60)).map(|l| l.from), Some(60));
    assert_eq!(blocker(&locks, &other(0, END)).map(|l| l.from), Some(0));
    // filled again it is one lock; shared in its middle it is three, and says that others may look again
    assert!(!put(&mut locks, lock(1, 1, false, 40, 59)));
    assert_eq!(held(&locks, 1, 1), [(false, 0, 99)]);
    assert!(put(&mut locks, lock(1, 1, true, 10, 19)));
    assert_eq!(
        held(&locks, 1, 1),
        [(false, 0, 9), (true, 10, 19), (false, 20, 99)]
    );
    assert!(blocker(&locks, &other(10, 19)).is_none(), "both share it");
    // to the end of the file, whatever its size
    assert!(!put(&mut locks, lock(1, 1, false, 100, END)));
    assert!(blocker(&locks, &other(END, END)).is_some());
    assert!(cut(&mut locks, &lock(1, 1, false, 0, END)));
    assert!(locks.is_empty() && !cut(&mut locks, &lock(1, 1, false, 0, END)));
}

/// Two files, three owners, forty bytes: after every step the table says of every byte what the model says.
#[test]
fn every_byte_is_held_as_in_the_model() {
    const BYTES: usize = 40;
    let mut model = [[[0u8; BYTES]; 3]; 2]; // 0 free, 1 shared, 2 alone
    let mut locks: Vec<Entry> = Vec::new();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 20) % below
    };
    for step in 0..60_000 {
        let (on, by, kind) = (next(2) as usize, next(3) as usize, next(3) as u8);
        let (a, b) = (next(BYTES as u64) as usize, next(BYTES as u64) as usize);
        let (from, to) = (a.min(b), a.max(b));
        let ask = lock(on as u32, by as u32, kind == 1, from as u64, to as u64);
        let blocked = kind != 0
            && (0..3).any(|other| {
                other != by && (from..=to).any(|i| model[on][other][i] > 2 - kind.max(1))
            });
        if kind != 0 {
            assert_eq!(blocker(&locks, &ask).is_some(), blocked, "step {step}");
        }
        if blocked {
            continue;
        }
        let before = locks.len();
        if kind == 0 {
            cut(&mut locks, &ask);
            assert!(locks.len() <= before + 1);
        } else {
            put(&mut locks, ask);
            assert!(locks.len() <= before + 2);
        }
        model[on][by][from..=to].fill(kind);
        let mine = held(&locks, on as u32, by as u32);
        // nothing lies on anything else, and neighbours of one kind are one lock
        assert!(mine
            .windows(2)
            .all(|w| w[0].2 < w[1].1 && !(w[0].2 + 1 == w[1].1 && w[0].0 == w[1].0)));
        for (i, want) in model[on][by].iter().enumerate() {
            let has = mine.iter().find(|l| l.1 <= i as u64 && i as u64 <= l.2);
            let has = has.map_or(0, |l| if l.0 { 1 } else { 2 });
            assert_eq!(has, *want, "step {step}, byte {i}");
        }
    }
}
