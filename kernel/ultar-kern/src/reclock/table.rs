//! The rules of record locks without the kernel around them: which bytes a `struct flock` names, which lock stands in
//! the way of another, and what is left of an owner's locks after a new one or an unlock. Host tests:
//! `tools/fuzz/kern/src/reclock_tests.rs`.

use alloc::vec::Vec;

/// The last byte a range can have; a lock up to here reaches to the end of the file, however long it gets.
pub const END: u64 = i64::MAX as u64;

const EINVAL: i64 = 22;
const EOVERFLOW: i64 = 75;

/// Whether two names stand for the same file, or the same owner.
pub trait Same {
    fn same(&self, other: &Self) -> bool;
}

/// A lock on the bytes `from..=to` of the file `on`, held by `by`.
#[derive(Clone)]
pub struct Lock<F, O> {
    pub on: F,
    pub by: O,
    /// Whose process it is (the number of locks is bounded per user).
    pub user: u32,
    pub shared: bool,
    pub from: u64,
    pub to: u64,
}

impl<F: Same, O: Same> Lock<F, O> {
    fn meets(&self, from: u64, to: u64) -> bool {
        self.from <= to && from <= self.to
    }

    fn of(&self, on: &F, by: &O) -> bool {
        self.on.same(on) && self.by.same(by)
    }
}

/// The bytes that `l_whence`, `l_start` and `l_len` name for a descriptor at `pos` of a file of `size` bytes: a length
/// of 0 reaches to [`END`], a negative one lies before the start.
pub fn range(whence: u16, start: i64, len: i64, pos: u64, size: u64) -> Result<(u64, u64), i64> {
    let base = match whence {
        0 => 0,
        1 => pos.min(END) as i64,
        2 => size.min(END) as i64,
        _ => return Err(-EINVAL),
    };
    let start = base.checked_add(start).ok_or(-EOVERFLOW)?;
    if start < 0 {
        return Err(-EINVAL);
    }
    let (from, to) = match len {
        0 => (start, i64::MAX),
        1.. => (start, start.checked_add(len - 1).ok_or(-EOVERFLOW)?),
        // (`start` is not negative: the sum cannot overflow)
        _ => (start + len, start - 1),
    };
    if from < 0 { Err(-EINVAL) } else { Ok((from as u64, to as u64)) }
}

/// The lock of somebody else that stands in the way of `ask`: the one that begins first.
pub fn blocker<'a, F: Same, O: Same>(locks: &'a [Lock<F, O>], ask: &Lock<F, O>) -> Option<&'a Lock<F, O>> {
    locks
        .iter()
        .filter(|l| l.on.same(&ask.on) && !l.by.same(&ask.by) && !(l.shared && ask.shared))
        .filter(|l| l.meets(ask.from, ask.to))
        .min_by_key(|l| l.from)
}

/// Takes the bytes of `ask` out of what its owner holds on the file; what lies beside them stays. Says whether there
/// was anything. Needs room for one more entry than before.
pub fn cut<F: Same + Clone, O: Same + Clone>(locks: &mut Vec<Lock<F, O>>, ask: &Lock<F, O>) -> bool {
    let (mut any, mut i, mut left, mut right) = (false, 0, None, None);
    while i < locks.len() {
        if !locks[i].of(&ask.on, &ask.by) || !locks[i].meets(ask.from, ask.to) {
            i += 1;
            continue;
        }
        let l = locks.swap_remove(i);
        any = true;
        // (the owner's locks never lie on one another: at most one begins before the range and one ends behind it)
        if l.to > ask.to {
            right = Some(Lock { from: ask.to + 1, ..l.clone() });
        }
        if l.from < ask.from {
            left = Some(Lock { to: ask.from - 1, ..l });
        }
    }
    locks.extend(left.into_iter().chain(right));
    any
}

/// Gives the owner the lock `ask` in place of what it had on these bytes; a neighbour of the same kind becomes one
/// with it. Says whether others may get now what they could not before (it was alone there, and shares from now on).
/// Needs room for two more entries than before.
pub fn put<F: Same + Clone, O: Same + Clone>(locks: &mut Vec<Lock<F, O>>, mut ask: Lock<F, O>) -> bool {
    let alone = |l: &Lock<F, O>| !l.shared && l.of(&ask.on, &ask.by) && l.meets(ask.from, ask.to);
    let opens = ask.shared && locks.iter().any(alone);
    cut(locks, &ask);
    let mut i = 0;
    while i < locks.len() {
        let l = &locks[i];
        let beside = l.to.checked_add(1) == Some(ask.from) || ask.to.checked_add(1) == Some(l.from);
        if beside && l.shared == ask.shared && l.of(&ask.on, &ask.by) {
            (ask.from, ask.to) = (ask.from.min(l.from), ask.to.max(l.to));
            locks.swap_remove(i);
        } else {
            i += 1;
        }
    }
    locks.push(ask);
    opens
}
