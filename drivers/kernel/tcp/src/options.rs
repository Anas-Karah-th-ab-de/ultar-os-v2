//! The options of a TCP segment (RFC 9293 §3.1, RFC 7323, RFC 2018), read and written.
//!
//! What a segment carries: a SYN the segment size, "SACK permitted", timestamps and the window
//! scale; every other one the timestamps and the ranges the receiver holds ahead of a gap, as far
//! as there is room.

use crate::ranges::Block;
use crate::window::MAX_SHIFT;
use crate::MSS;

/// Blocks one SACK option can carry (three beside timestamps).
pub const MAX_BLOCKS: usize = 4;
/// Bytes the timestamps take in every segment (two NOPs, kind 8, length 10).
pub const STAMP_LEN: u32 = 12;
/// Largest option list of a segment.
const MAX_LEN: usize = 40;

/// The timestamps option: the sender's clock and what it heard last (`TSval`, `TSecr`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub value: u32,
    pub echo: u32,
}

/// The options of a received segment. Of each kind the first counts; behind a malformed one nothing
/// is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub mss: Option<u16>,
    /// window scale, at most [`MAX_SHIFT`]
    pub scale: Option<u8>,
    /// "SACK permitted"
    pub sack_ok: bool,
    pub stamp: Option<Stamp>,
    blocks: [Block; MAX_BLOCKS],
    count: usize,
}

fn word(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |w| u32::from_be_bytes([w[0], w[1], w[2], w[3]]))
}

impl Options {
    /// `opts`: the bytes after the 20-byte header.
    pub fn parse(opts: &[u8]) -> Options {
        let (mut o, mut i) = (Options::default(), 0);
        while let Some(&kind) = opts.get(i) {
            if kind == 0 {
                break;
            }
            if kind == 1 {
                i += 1;
                continue;
            }
            let len = opts.get(i + 1).map_or(0, |&l| l as usize);
            let Some(value) = opts.get(i + 2..i + len) else { break };
            o.take(kind, value);
            i += len;
        }
        o
    }

    /// One option with the bytes behind its length.
    fn take(&mut self, kind: u8, v: &[u8]) {
        match (kind, v.len()) {
            (2, 2) if self.mss.is_none() => self.mss = Some(u16::from_be_bytes([v[0], v[1]])),
            (3, 1) if self.scale.is_none() => self.scale = Some(v[0].min(MAX_SHIFT)),
            (4, 0) => self.sack_ok = true,
            (5, n) if n > 0 && n % 8 == 0 && self.count == 0 => {
                for b in v.chunks_exact(8).take(MAX_BLOCKS) {
                    self.blocks[self.count] = (word(b, 0), word(b, 4));
                    self.count += 1;
                }
            }
            (8, 8) if self.stamp.is_none() => {
                let (value, echo) = (word(v, 0), word(v, 4));
                self.stamp = Some(Stamp { value, echo });
            }
            _ => {}
        }
    }

    /// The ranges the peer says it holds.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks[..self.count]
    }
}

/// Options ready to be sent: a multiple of four bytes, as the header needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    b: [u8; MAX_LEN],
    len: usize,
}

impl Written {
    const NONE: Written = Written { b: [0; MAX_LEN], len: 0 };

    pub fn bytes(&self) -> &[u8] {
        &self.b[..self.len]
    }

    fn put(&mut self, v: &[u8]) {
        if let Some(to) = self.b.get_mut(self.len..self.len + v.len()) {
            to.copy_from_slice(v);
            self.len += v.len();
        }
    }

    fn stamp(&mut self, s: Stamp) {
        self.put(&[8, 10]);
        self.put(&s.value.to_be_bytes());
        self.put(&s.echo.to_be_bytes());
    }
}

/// What a SYN or SYN-ACK of ours offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// largest segment we take, at most [`MSS`]
    pub mss: u32,
    pub scale: Option<u8>,
    pub sack: bool,
    pub stamp: Option<Stamp>,
}

/// The options of a SYN or SYN-ACK, in the order Linux sends them.
pub fn syn(o: &Offer) -> Written {
    let mut w = Written::NONE;
    let mss = o.mss.min(MSS) as u16;
    w.put(&[2, 4]);
    w.put(&mss.to_be_bytes());
    match (o.sack, o.stamp) {
        (true, None) => w.put(&[1, 1, 4, 2]),
        (sack, Some(s)) => {
            w.put(if sack { &[4, 2] } else { &[1, 1] });
            w.stamp(s);
        }
        (false, None) => {}
    }
    if let Some(s) = o.scale {
        w.put(&[1, 3, 3, s.min(MAX_SHIFT)]);
    }
    w
}

/// The options of every other segment: the timestamps, and as many of `blocks` as fit into the
/// `room` bytes the segment has left.
pub fn segment(stamp: Option<Stamp>, blocks: &[Block], room: usize) -> Written {
    let mut w = Written::NONE;
    if let Some(s) = stamp {
        w.put(&[1, 1]);
        w.stamp(s);
    }
    let fit = (MAX_LEN.min(room).saturating_sub(w.len + 4) / 8).min(blocks.len()).min(MAX_BLOCKS);
    if fit > 0 {
        w.put(&[1, 1, 5, 2 + 8 * fit as u8]);
        for b in &blocks[..fit] {
            w.put(&b.0.to_be_bytes());
            w.put(&b.1.to_be_bytes());
        }
    }
    w
}
