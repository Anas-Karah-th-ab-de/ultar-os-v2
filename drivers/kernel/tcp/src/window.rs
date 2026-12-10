//! Window scaling (RFC 7323 §2).
//!
//! A SYN may carry the option "window scale" (kind 3, length 3, a shift). Only when both SYNs carry
//! it, every later window field is shifted: the receiver announces `free >> shift`, the sender
//! reads `field << shift`. The window fields of the SYNs themselves are never shifted.

use crate::MSS;

/// Largest shift allowed (RFC 7323 §2.3): larger values are taken as 14.
pub const MAX_SHIFT: u8 = 14;

/// The options of our SYN or SYN-ACK: MSS, and with `shift` a NOP and the window scale option.
/// Returns the bytes and how many of them are used (4 or 8, a multiple of four as the header needs).
pub fn syn_options(shift: Option<u8>) -> ([u8; 8], usize) {
    let mut o = [2, 4, (MSS >> 8) as u8, MSS as u8, 1, 3, 3, 0];
    match shift {
        Some(s) => {
            o[7] = s.min(MAX_SHIFT);
            (o, 8)
        }
        None => (o, 4),
    }
}

/// The shift in the window scale option among the options of a SYN (`opts`: the bytes after the
/// 20-byte header). `None`: there is none, or the options are malformed - then nothing is scaled.
pub fn scale_option(opts: &[u8]) -> Option<u8> {
    let mut i = 0;
    while let Some(&kind) = opts.get(i) {
        match kind {
            0 => return None,
            1 => i += 1,
            _ => {
                let len = *opts.get(i + 1)? as usize;
                if len < 2 || i + len > opts.len() {
                    return None;
                }
                if kind == 3 && len == 3 {
                    return Some(opts[i + 2].min(MAX_SHIFT));
                }
                i += len;
            }
        }
    }
    None
}

/// The shifts one connection agreed on; both 0 unless both SYNs carried the option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scale {
    /// the windows we announce are shifted right by this much
    pub rcv: u8,
    /// the windows the peer announces are shifted left by this much
    pub snd: u8,
}

impl Scale {
    /// `ours`: the shift our SYN offered (`None`: it offered none); `peer`: the option in the
    /// peer's SYN.
    pub fn agreed(ours: Option<u8>, peer: Option<u8>) -> Scale {
        match (ours, peer) {
            (Some(r), Some(s)) => Scale {
                rcv: r.min(MAX_SHIFT),
                snd: s.min(MAX_SHIFT),
            },
            _ => Scale::default(),
        }
    }

    /// The window field announcing `free` bytes. Rounded down: the peer is never offered more than
    /// fits (the right edge may seem to move back by less than `1 << rcv` bytes, which RFC 7323
    /// §2.4 allows for). A SYN carries the field unshifted.
    pub fn announce(&self, free: usize, syn: bool) -> u16 {
        let shift = if syn { 0 } else { self.rcv };
        (free >> shift).min(65535) as u16
    }

    /// The peer's window in bytes from the field of one of its segments; a SYN's is unshifted.
    pub fn peer_window(&self, field: u16, syn: bool) -> u32 {
        (field as u32) << if syn { 0 } else { self.snd }
    }
}
