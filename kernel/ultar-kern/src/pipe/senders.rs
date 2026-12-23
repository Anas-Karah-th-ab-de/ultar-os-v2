//! Who wrote which bytes of a Unix socket's direction: what `recvmsg` hands to a reader that asked for
//! it with `SO_PASSCRED` (`SCM_CREDENTIALS`, `scm.rs`).

use crate::uds::Peer;
use alloc::collections::VecDeque;

/// Stream offsets from which on another process wrote, and that process, in rising order.
#[derive(Default)]
pub struct Senders(VecDeque<(u64, Peer)>);

impl Senders {
    /// The bytes from stream offset `at` on are `who`'s. `false`: no memory to note it.
    pub fn note(&mut self, at: u64, who: Peer) -> bool {
        // what was noted for bytes that never came (no room for them)
        while self.0.back().is_some_and(|l| l.0 >= at) {
            self.0.pop_back();
        }
        if self.0.back().is_some_and(|l| l.1 == who) {
            return true;
        }
        if crate::heap::fallible(|| self.0.try_reserve(1)).is_err() {
            return false;
        }
        self.0.push_back((at, who));
        true
    }

    /// Who wrote the byte at `at`, and how many bytes from there on are the same process's (`None`: all).
    pub fn of(&self, at: u64) -> (Option<Peer>, Option<u64>) {
        let next = self.0.iter().position(|e| e.0 > at).unwrap_or(self.0.len());
        let who = next.checked_sub(1).and_then(|k| self.0.get(k)).map(|e| e.1);
        (who, self.0.get(next).map(|e| e.0 - at))
    }

    /// Everything before `at` was read.
    pub fn read_to(&mut self, at: u64) {
        while self.0.get(1).is_some_and(|e| e.0 <= at) {
            self.0.pop_front();
        }
    }
}
