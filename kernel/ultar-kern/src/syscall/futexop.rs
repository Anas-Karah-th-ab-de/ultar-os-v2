//! `FUTEX_WAKE_OP`: one call changes a second word and wakes who waits on either of the two. Qt 6 gives its semaphores
//! back this way, and who takes several at once waits on the second word: nobody woke it, and every Qt 6 program that
//! painted with more than one thread stood still before its window came up (OFFEN-PLAN 2.19, 25.12.2026). Pure – also
//! compiled and tested on the host (`tools/fuzz/kern`).

use core::sync::atomic::{AtomicU32, Ordering::SeqCst};

/// The call's last argument: what becomes of the second word, and whether who waits there wakes, by what it held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Op {
    change: u32,
    by: u32,
    test: u32,
    than: i32,
}

impl Op {
    /// `None`: a change or a test that does not exist.
    pub fn read(word: u32) -> Option<Self> {
        // (two numbers of 12 bits with a sign; the first may name a bit instead)
        let number = |bits: u32| (bits << 20) as i32 >> 20;
        let (change, test, by) = (word >> 28 & 7, word >> 24 & 15, number(word >> 12));
        let by = if word >> 31 == 1 {
            1 << (by & 31)
        } else {
            by as u32
        };
        (change <= 4 && test <= 5).then_some(Self {
            change,
            by,
            test,
            than: number(word),
        })
    }

    /// Changes `word`, at once for every core; what it held.
    pub fn change(self, word: &AtomicU32) -> u32 {
        match self.change {
            0 => word.swap(self.by, SeqCst),
            1 => word.fetch_add(self.by, SeqCst),
            2 => word.fetch_or(self.by, SeqCst),
            3 => word.fetch_and(!self.by, SeqCst),
            _ => word.fetch_xor(self.by, SeqCst),
        }
    }

    /// Whether who waits on the second word wakes: it held `old`.
    pub fn wakes(self, old: u32) -> bool {
        let old = old as i32;
        match self.test {
            0 => old == self.than,
            1 => old != self.than,
            2 => old < self.than,
            3 => old <= self.than,
            4 => old > self.than,
            _ => old >= self.than,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(change: u32, by: i32, test: u32, than: i32) -> u32 {
        change << 28 | test << 24 | (by as u32 & 0xfff) << 12 | than as u32 & 0xfff
    }

    /// What the word becomes, and whether it wakes.
    fn done(held: u32, word: u32) -> (u32, bool) {
        let (op, at) = (Op::read(word).unwrap(), AtomicU32::new(held));
        let old = op.change(&at);
        assert_eq!(old, held);
        (at.into_inner(), op.wakes(old))
    }

    /// `QSemaphore::release`: the word stays, and who waits there wakes when it is not 0.
    #[test]
    fn what_qt_asks_for() {
        let ask = op(2, 0, 1, 0);
        assert_eq!(ask, 0x2100_0000);
        assert_eq!(done(0x8000_0003, ask), (0x8000_0003, true));
        assert_eq!(done(0, ask), (0, false));
    }

    #[test]
    fn every_change() {
        let to = |change, by| done(12, op(change, by, 0, 0)).0;
        assert_eq!(
            [to(0, 5), to(1, 5), to(2, 5), to(3, 5), to(4, 5)],
            [5, 17, 13, 8, 9]
        );
        assert_eq!(to(1, -13), u32::MAX);
        // the change names a bit instead of a number
        assert_eq!(to(8 | 2, 31), 0x8000_000c);
        assert_eq!(to(8 | 3, 3), 4);
    }

    #[test]
    fn every_test_with_a_sign() {
        let with =
            |held: i32| [0, 1, 2, 3, 4, 5].map(|test| done(held as u32, op(2, 0, test, -4)).1);
        assert_eq!(with(-5), [false, true, true, true, false, false]);
        assert_eq!(with(-4), [true, false, false, true, false, true]);
        assert_eq!(with(3), [false, true, false, false, true, true]);
    }

    #[test]
    fn what_does_not_exist() {
        assert!((5..8).all(|change| Op::read(op(change, 0, 0, 0)).is_none()));
        assert!((6..16).all(|test| Op::read(op(0, 0, test, 0)).is_none()));
    }
}
