//! # ultar-tontreiber – the HDA (and AC'97) sound card as a process
//!
//! **Area:** system services. Drives an Intel High Definition Audio controller (PCI class 04/03)
//! through the Ultar kernel's device handle `/dev/ultar/pci` (crate `ultar-hal-pci`) instead of the
//! kernel driver `gen-hda`, and carries the running streams of `/dev/ultar/pcm` over the handle's
//! sound bridge (kernel `svcdev/pci/ton.rs`): what a program writes there reaches this process and
//! its output ring, what the card records goes back. Norm: „High Definition Audio Specification
//! 1.0a“ (Intel): section 3 (registers), 4.4 (CORB/RIRB), 4.5 (streams), 7 (codec verbs).
//!
//! The rules that decide something are here, without a device, and tested on the host: the codec
//! word, the connection lists, which pin plays, where the program and the card are in a ring. The
//! device itself is in `hda.rs` (registers, command rings, streams) and `codec.rs` (the way from
//! a converter to a pin). No `unsafe`: every access goes through `ultar-hal-pci`.

/// 48 kHz, 16 bit, 2 channels (section 3.7.1).
pub const FORMAT: u16 = 0x0011;
/// Bytes of one ring (≈ 341 ms).
pub const RING: usize = 16 * 4096;
/// Pages of one ring.
pub const RING_PAGES: usize = RING / 4096;
/// Entries of a ring's buffer list: an interrupt every 8 KiB (≈ 43 ms).
pub const ENTRIES: usize = 8;
/// Silence put in front after the program fell behind (50 ms).
pub const LEAD: u64 = 9_600;
/// Most this process runs ahead of the card (120 ms); with the kernel's 80 ms queue the 200 ms
/// `/dev/ultar/pcm` promises.
pub const AHEAD: u64 = 23_040;

/// The 32-bit command word: codec, node, verb (section 7.1.2).
pub fn command(codec: u8, nid: u8, verb: u32) -> u32 {
    (codec as u32 & 0xf) << 28 | (nid as u32) << 20 | (verb & 0xf_ffff)
}

/// The connection list of a node (section 7.3.3.3): `length` is its parameter 0x0e, `entry(i)` the
/// answer to "get connection list entry" at index `i`. Ranges are resolved; at most 64 entries.
pub fn connections(length: u32, mut entry: impl FnMut(u32) -> Option<u32>) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let long = length & 0x80 != 0;
    let n = (length & 0x7f) as usize;
    let per = if long { 2 } else { 4 };
    let mut i = 0;
    while i < n && out.len() < 64 {
        let Some(r) = entry(i as u32) else { break };
        for k in 0..per.min(n - i) {
            let e = if long {
                (r >> (16 * k)) & 0xffff
            } else {
                (r >> (8 * k)) & 0xff
            };
            let range = e & if long { 0x8000 } else { 0x80 } != 0;
            let id = (e & if long { 0x7fff } else { 0x7f }) as u8;
            match out.last().copied() {
                Some(last) if range && last < id => (last + 1..=id)
                    .take(64 - out.len())
                    .for_each(|x| out.push(x)),
                _ => out.push(id),
            }
        }
        i += per;
    }
    out.truncate(64);
    out
}

/// Rank of an output pin by its configuration default (section 7.3.3.31): speaker first, then
/// headphones, line out, anything else; `None` for a pin with nothing connected.
pub fn output_rank(config: u32) -> Option<u8> {
    if config >> 30 == 1 {
        return None;
    }
    Some(match (config >> 20) & 0xf {
        1 => 0,
        2 => 1,
        0 => 2,
        _ => 3,
    })
}

/// Size field and entries of a CORB/RIRB size register's capability bits (largest supported).
pub fn ring_size(register: u8) -> (u8, u16) {
    let cap = register >> 4;
    if cap & 4 != 0 {
        (2, 256)
    } else if cap & 2 != 0 {
        (1, 16)
    } else {
        (0, 2)
    }
}

/// Where the card (`hw`) and the program (`sw`) are in a ring, counted from the stream's start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    last: usize,
    /// Bytes the card passed.
    pub hw: u64,
    /// Bytes the program wrote (output) or read (input).
    pub sw: u64,
}

impl Pos {
    /// Follows the card's position in the ring (LPIB); the range it passed since the last look.
    pub fn advance(&mut self, lpib: u32) -> (usize, usize) {
        let lpib = lpib as usize % RING;
        let passed = (lpib + RING - self.last) % RING;
        let from = self.last;
        self.last = lpib;
        self.hw += passed as u64;
        (from, passed)
    }

    /// The card stopped and begins at the start of its silent ring again: the places count on, a program never sees
    /// them go back. What was queued is lost, what was not recorded is read as silence.
    pub fn again(self) -> Pos {
        let hw = self.hw.max(self.sw).next_multiple_of(RING as u64);
        Pos {
            last: 0,
            hw,
            sw: self.sw,
        }
    }

    /// Output: the program fell behind the card – where [`LEAD`] bytes of silence go before its
    /// sound continues.
    pub fn behind(&mut self) -> Option<usize> {
        (self.sw < self.hw).then(|| {
            self.sw = self.hw + LEAD;
            (self.hw % RING as u64) as usize
        })
    }

    /// Output: bytes that may still be queued in front of the card (whole frames).
    pub fn room(&self) -> usize {
        AHEAD.saturating_sub(self.sw.saturating_sub(self.hw)) as usize & !3
    }

    /// Input: bytes ready to read; a reader that fell behind more than the ring loses the oldest.
    pub fn ready(&mut self) -> usize {
        if self.hw.saturating_sub(self.sw) > (RING - 4096) as u64 {
            self.sw = self.hw - LEAD;
        }
        (self.hw.saturating_sub(self.sw) as usize) & !3
    }

    /// Ring offset of the program.
    pub fn at(&self) -> usize {
        (self.sw % RING as u64) as usize
    }
}

/// Where the card is, in frames since the streams started (`Device::snd_position`): the place the
/// next frame written gets (behind the card: [`LEAD`] in front of it), played, recorded, read.
pub fn place(out: Pos, inn: Pos) -> [u64; 4] {
    let next = if out.sw < out.hw {
        out.hw + LEAD
    } else {
        out.sw
    };
    [next, out.hw, inn.hw, inn.sw].map(|bytes| bytes / 4)
}

/// Longest time the position of a running output stream may stand still: the card walks round its
/// ring whether there is sound in it or not.
pub const STILL: std::time::Duration = std::time::Duration::from_secs(1);

/// Watches a running output: a card that cannot read its buffer list (or lost its clock) keeps its
/// registers but never moves again; every program then waited for good to get its sound out.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    played: u64,
    since: std::time::Instant,
}

impl Progress {
    /// The stream starts now.
    pub fn started(now: std::time::Instant) -> Progress {
        Progress {
            played: 0,
            since: now,
        }
    }

    /// One look: the card passed `played` bytes in all. `false`: it has stood still for [`STILL`].
    pub fn look(&mut self, played: u64, now: std::time::Instant) -> bool {
        if played != self.played {
            *self = Progress { played, since: now };
        }
        now.duration_since(self.since) < STILL
    }
}

/// AC'97 (Intel "I/O Controller Hub AC '97 Programmer's Reference Manual"): entries of the bus
/// master's buffer list (fixed) and bytes per entry; the ring is [`RING`] like an HDA stream's.
pub const AC97_ENTRIES: usize = 32;
pub const AC97_PART: usize = RING / AC97_ENTRIES;

/// AC'97: the bus master's byte position in the ring from the current entry (CIV) and the
/// samples left in it (PICB, 16-bit values); a broken value stays inside the ring.
pub fn ac97_position(civ: u8, picb: u16) -> u32 {
    let civ = civ as usize % AC97_ENTRIES;
    let rest = (picb as usize * 2).min(AC97_PART);
    ((civ * AC97_PART + AC97_PART - rest) % RING) as u32
}

/// AC'97: the position read from the live registers. CIV and PICB belong together only when CIV is the
/// same before and after: a change of entry in between puts the position one entry off, and the step
/// back that follows would count as almost a whole ring played.
pub fn ac97_look(mut civ: impl FnMut() -> u8, mut picb: impl FnMut() -> u16) -> u32 {
    let mut entry = civ();
    for _ in 0..8 {
        let left = picb();
        let again = civ();
        if again == entry {
            return ac97_position(entry, left);
        }
        entry = again;
    }
    ac97_position(entry, (AC97_PART / 2) as u16)
}

/// AC'97: the last valid entry (LVI) one behind the current one, so the bus master never reaches
/// the end of the list and stops.
pub fn ac97_last(civ: u8) -> u8 {
    ((civ as usize % AC97_ENTRIES + AC97_ENTRIES - 1) % AC97_ENTRIES) as u8
}

/// The one or two pieces of `n` bytes from `at` in a ring: `(offset, length)`.
pub fn pieces(at: usize, n: usize) -> [(usize, usize); 2] {
    let first = n.min(RING - at % RING);
    [(at % RING, first), (0, n - first)]
}

#[cfg(test)]
mod tests;
