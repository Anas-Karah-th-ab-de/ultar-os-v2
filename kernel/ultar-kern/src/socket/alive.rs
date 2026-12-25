//! What the clock says about a connection: something in flight goes out again, the peer is asked
//! whether it still lives, or nobody answers any more. The rules of keep-alive and the user timeout
//! (`SO_KEEPALIVE`, `TCP_KEEPIDLE`, `TCP_KEEPINTVL`, `TCP_KEEPCNT`, `TCP_USER_TIMEOUT`) are in
//! `ultar_tcp::alive`. Until 25.12.2026 those options succeeded without effect: a peer that lost its
//! power stayed connected for ever.

use super::*;
use ultar_tcp::alive::Due;
pub use ultar_tcp::alive::Wish;

/// What is to do for a connection now.
pub(super) enum Step {
    Nothing,
    /// what is in flight goes out again
    Again,
    /// nobody answers: `ETIMEDOUT`
    End,
}

impl Sock {
    pub(super) fn step(&mut self, now: u64) -> Step {
        let opening = matches!(self.st, Tcp::SynSent | Tcp::SynRcvd);
        let closing = self.fin_sent && self.snd_una != self.snd_nxt;
        if !opening && !closing && self.unacked.is_empty() {
            return match self.alive.quiet(now) {
                Due::Nothing => Step::Nothing,
                Due::Ask => {
                    tcp_out(self, self.snd_nxt.wrapping_sub(1), ACK, &[]);
                    Step::Nothing
                }
                Due::End => {
                    tcp_out(self, self.snd_nxt, RST | ACK, &[]);
                    Step::End
                }
            };
        }
        let over = self.alive.over(now, self.tries);
        if !over && now < self.last_tx + (self.rto() << self.tries.min(5)).min(RTO_BACKOFF_MAX) {
            return Step::Nothing;
        }
        self.timed = None;
        if self.tries == 0 {
            self.alive.waits(self.last_tx);
        }
        self.tries += 1;
        self.last_tx = now;
        // (a program's limit replaces the count, but not while the connection opens, and not once
        // nobody holds it any more: it would stay in the table as long as somebody likes)
        let counts = opening || self.parent == Some(usize::MAX) || !self.alive.limits();
        if over || counts && self.tries > 8 {
            Step::End
        } else {
            Step::Again
        }
    }
}

/// A program wishes `value` for its socket; `false`: a value Linux refuses.
pub fn set(id: usize, wish: Wish, value: i32) -> bool {
    let now = crate::arch::uptime_ms();
    SOCKS.lock().get_mut(&id).is_some_and(|s| s.alive.set(wish, value, now))
}

/// The value that holds.
pub fn get(id: usize, wish: Wish) -> i32 {
    SOCKS.lock().get(&id).map_or(0, |s| s.alive.get(wish))
}
