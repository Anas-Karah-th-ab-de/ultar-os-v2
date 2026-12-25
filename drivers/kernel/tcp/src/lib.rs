//! # ultar-tcp - how much a TCP connection may send, and what window it announces
//!
//! **Area:** network, kernel part (pure logic). The kernel's TCP (`kernel/ultar-kern/src/socket.rs`)
//! keeps sequence numbers, buffers and states; this crate does the arithmetic it needs for windows
//! larger than 64 KiB and for sharing a path with other traffic:
//!
//! * [`window`]: window scaling (RFC 7323 §2) - the option in the SYN, read and written, and the
//!   conversion of the 16-bit window field in both directions;
//! * [`congestion`]: congestion control (RFC 5681 slow start and congestion avoidance, counting
//!   acknowledged bytes as in RFC 3465) with fast retransmit after three duplicate
//!   acknowledgements and NewReno recovery (RFC 6582): every partial acknowledgement sends the next
//!   hole at once instead of waiting for a timeout;
//! * [`options`]: every option of a segment, read and written: segment size, window scale, SACK
//!   (RFC 2018), timestamps (RFC 7323);
//! * [`report`]: what a receiver tells about the data it holds ahead of a gap;
//! * [`loss`]: what of the data in flight is lost and goes out again, and how much is on the path
//!   (RFC 6675);
//! * [`stamp`]: the clocks of the timestamps, old segments (PAWS), the round-trip time and the
//!   timeout (RFC 6298);
//! * [`alive`]: keep-alive and the user timeout;
//! * [`checksum`]: the checksum of TCP and UDP (RFC 1071), made for what is sent and checked on what
//!   a network card delivered.
//!
//! Everything is `no_std` without allocation and without `unsafe`; the tests are in `tests.rs`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod alive;
pub mod checksum;
pub mod congestion;
pub mod loss;
pub mod options;
pub mod ranges;
pub mod report;
pub mod stamp;
pub mod window;

#[cfg(test)]
mod tests;

/// Largest segment sent and announced (Ethernet MTU 1500 minus the IPv4 and TCP headers).
pub const MSS: u32 = 1460;

/// `a` comes before `b` in sequence space (RFC 9293 §3.4, modulo 2^32).
pub fn before(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) < 0
}

/// Whether a segment ends the handshake of a connection that answered a SYN (SYN-RECEIVED): it
/// acknowledges exactly our SYN (`snd_nxt`). Anything else is dropped before its data or its FIN
/// is looked at (RFC 9293 §3.10.7.4): taken from a half-open connection, a FIN would move it to
/// CLOSE-WAIT without ever reaching the accept queue – nobody could close it again.
pub fn completes_handshake(has_ack: bool, ack: u32, snd_nxt: u32) -> bool {
    has_ack && ack == snd_nxt
}

/// Whether `ack` lies between the oldest byte in flight (`una`) and the next one to send (`nxt`).
/// Only then the window of its segment counts: another one was overtaken, or comes from somebody who
/// does not know where the connection stands (RFC 9293 §3.10.7.4).
pub fn ack_fits(ack: u32, una: u32, nxt: u32) -> bool {
    ack.wrapping_sub(una) <= nxt.wrapping_sub(una)
}

/// Whether somebody who knows the connection can acknowledge `ack`: nothing that was never sent
/// (`nxt`), and nothing more than a window older than the oldest byte in flight (`una`, RFC 5961
/// §5.2). Who forges a segment with data has to hit this as well as the place of the data.
pub fn ack_known(ack: u32, una: u32, nxt: u32, window: u32) -> bool {
    !before(nxt, ack) && !before(ack, una.wrapping_sub(window))
}

/// The widest window a peer ever announced: so old may an acknowledgement of it be ([`ack_known`],
/// `MAX.SND.WND` in RFC 5961 §5.2, `max_window` in Linux). Not the one of now: a segment that was
/// overtaken while the peer's window closed is a real one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Widest(u32);

impl Widest {
    /// Whether the peer, whose window is `window` now, can have sent `ack`.
    pub fn knows(&mut self, ack: u32, una: u32, nxt: u32, window: u32) -> bool {
        self.0 = self.0.max(window).max(65_535);
        ack_known(ack, una, nxt, self.0)
    }
}

/// Whether an empty segment at `seq` wants an answer: it stands one before what comes next
/// (`rcv_nxt`). So asks a peer whether we still live (keep-alive, RFC 9293 §3.8.4), and so it sends
/// its SYN-ACK or its FIN again when our acknowledgement was lost.
pub fn asks_again(seq: u32, rcv_nxt: u32) -> bool {
    seq.wrapping_add(1) == rcv_nxt
}
