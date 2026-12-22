//! Between a card's format (16 bit, or 24/32 bit in subslots of 3 or 4 bytes; one or two
//! channels, its own rate) and the system's
//! (16 bit, stereo, 48 kHz): channels are copied or mixed, the rate is changed by linear
//! interpolation between neighbouring frames - enough for speech and system sounds; a card that
//! offers 48 kHz is run at 48 kHz and nothing is interpolated at all.

use alloc::vec::Vec;

/// One stereo frame.
type Frame = [i16; 2];

fn mix(a: i16, b: i16) -> i16 {
    ((i32::from(a) + i32::from(b)) / 2) as i16
}

/// Changes the rate of a stream of stereo frames, keeping its place between calls.
#[derive(Clone, Debug)]
pub struct Resampler {
    from: u32,
    to: u32,
    /// Position of the next output frame between `last` and the next input frame, in units of
    /// `to` (0 ≤ pos < to means: between `last` and input frame 0).
    pos: u64,
    last: Frame,
}

impl Resampler {
    /// From `from` to `to` frames a second.
    pub fn new(from: u32, to: u32) -> Self {
        Self {
            from: from.max(1),
            to: to.max(1),
            pos: 0,
            last: [0; 2],
        }
    }

    /// Whether nothing has to be done.
    pub fn same(&self) -> bool {
        self.from == self.to
    }

    /// Takes `input` and appends what it becomes to `out`.
    pub fn run(&mut self, input: &[Frame], out: &mut Vec<Frame>) {
        if self.same() {
            out.extend_from_slice(input);
            return;
        }
        let (from, to) = (u64::from(self.from), u64::from(self.to));
        for &next in input {
            // output frames that fall between `last` and `next`
            while self.pos < to {
                let w = self.pos as i64;
                let blend = |a: i16, b: i16| {
                    let (a, b) = (i64::from(a), i64::from(b));
                    (a + (b - a) * w / to as i64) as i16
                };
                out.push([blend(self.last[0], next[0]), blend(self.last[1], next[1])]);
                self.pos += from;
            }
            self.pos -= to;
            self.last = next;
        }
    }
}

/// System frames (bytes: left, right, little endian) as frames.
pub fn frames_of(bytes: &[u8]) -> Vec<Frame> {
    bytes
        .chunks_exact(4)
        .map(|f| {
            [
                i16::from_le_bytes([f[0], f[1]]),
                i16::from_le_bytes([f[2], f[3]]),
            ]
        })
        .collect()
}

/// Frames as system bytes.
pub fn bytes_of(frames: &[Frame], out: &mut Vec<u8>) {
    for f in frames {
        out.extend_from_slice(&f[0].to_le_bytes());
        out.extend_from_slice(&f[1].to_le_bytes());
    }
}

/// Like [`to_wire`] for subslots of `subslot` bytes (2, 3 or 4; Audio 2.0 Formats §2.3.1.1):
/// the 16-bit sample goes into the subslot's most significant bytes, the rest is zero – the
/// same sound at any resolution.
pub fn to_wire_as(frames: &[Frame], channels: u8, subslot: u8, out: &mut Vec<u8>) {
    let pad = usize::from(subslot.clamp(2, 4)) - 2;
    let mut put = |v: i16| {
        out.extend(core::iter::repeat_n(0u8, pad));
        out.extend_from_slice(&v.to_le_bytes());
    };
    for f in frames {
        if channels == 1 {
            put(mix(f[0], f[1]));
        } else {
            put(f[0]);
            put(f[1]);
        }
    }
}

/// Like [`from_wire`] for subslots of `subslot` bytes: the two most significant bytes of each.
pub fn from_wire_as(bytes: &[u8], channels: u8, subslot: u8) -> Vec<Frame> {
    let n = usize::from(subslot.clamp(2, 4));
    let sample = |b: &[u8]| i16::from_le_bytes([b[n - 2], b[n - 1]]);
    if channels == 1 {
        bytes.chunks_exact(n).map(|s| [sample(s); 2]).collect()
    } else {
        bytes
            .chunks_exact(2 * n)
            .map(|f| [sample(&f[..n]), sample(&f[n..])])
            .collect()
    }
}

/// Stereo frames as the card wants them on the wire (`channels` 1: both mixed into one).
pub fn to_wire(frames: &[Frame], channels: u8, out: &mut Vec<u8>) {
    for f in frames {
        if channels == 1 {
            out.extend_from_slice(&mix(f[0], f[1]).to_le_bytes());
        } else {
            out.extend_from_slice(&f[0].to_le_bytes());
            out.extend_from_slice(&f[1].to_le_bytes());
        }
    }
}

/// What a card sent (`channels` 1: the one channel on both sides) as stereo frames; a
/// trailing part of a frame is dropped.
pub fn from_wire(bytes: &[u8], channels: u8) -> Vec<Frame> {
    let sample = |b: &[u8]| i16::from_le_bytes([b[0], b[1]]);
    if channels == 1 {
        bytes.chunks_exact(2).map(|s| [sample(s); 2]).collect()
    } else {
        bytes
            .chunks_exact(4)
            .map(|f| [sample(&f[..2]), sample(&f[2..])])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_subslots_carry_the_sample_in_their_top_bytes() {
        let f: Vec<Frame> = vec![[0x1234, -2], [i16::MIN, i16::MAX]];
        for subslot in [2u8, 3, 4] {
            let mut wire = Vec::new();
            to_wire_as(&f, 2, subslot, &mut wire);
            assert_eq!(wire.len(), f.len() * 2 * usize::from(subslot));
            assert_eq!(from_wire_as(&wire, 2, subslot), f, "{subslot} bytes");
            let mut mono = Vec::new();
            to_wire_as(&f, 1, subslot, &mut mono);
            assert_eq!(mono.len(), f.len() * usize::from(subslot));
        }
        let mut w = Vec::new();
        to_wire_as(&[[0x1234, 0x5678]], 2, 3, &mut w);
        assert_eq!(
            w,
            vec![0, 0x34, 0x12, 0, 0x78, 0x56],
            "24 bit little endian, low byte zero"
        );
        // a 24-bit sample from the card keeps its upper 16 bits; a cut frame is dropped
        assert_eq!(
            from_wire_as(&[0xff, 0x34, 0x12, 0x01, 0x78, 0x56, 9], 2, 3),
            vec![[0x1234, 0x5678]]
        );
        let mut same = Vec::new();
        to_wire(&f, 2, &mut same);
        let mut two = Vec::new();
        to_wire_as(&f, 2, 2, &mut two);
        assert_eq!(same, two);
    }

    fn ramp(n: usize) -> Vec<Frame> {
        (0..n)
            .map(|i| [((i % 3000) * 10) as i16, -(((i % 3000) * 10) as i16)])
            .collect()
    }

    #[test]
    fn the_same_rate_changes_nothing() {
        let mut r = Resampler::new(48_000, 48_000);
        let mut out = Vec::new();
        r.run(&ramp(100), &mut out);
        assert_eq!(out, ramp(100));
    }

    #[test]
    fn the_number_of_frames_follows_the_rates_also_in_small_pieces() {
        for (from, to) in [
            (16_000, 48_000),
            (32_000, 48_000),
            (44_100, 48_000),
            (48_000, 44_100),
            (48_000, 16_000),
        ] {
            let mut whole = Resampler::new(from, to);
            let mut a = Vec::new();
            whole.run(&ramp(from as usize), &mut a);
            assert_eq!(a.len(), to as usize, "{from} -> {to}");
            // the same stream in pieces of 7 frames gives exactly the same frames
            let mut pieces = Resampler::new(from, to);
            let mut b = Vec::new();
            for part in ramp(from as usize).chunks(7) {
                pieces.run(part, &mut b);
            }
            assert_eq!(a, b, "{from} -> {to} in pieces");
        }
    }

    #[test]
    fn a_ramp_stays_a_ramp() {
        // 16 kHz to 48 kHz: two frames are put between each pair, evenly
        let mut r = Resampler::new(16_000, 48_000);
        let mut out = Vec::new();
        r.run(&[[0, 0], [300, -300], [600, -600]], &mut out);
        // the first input frame is approached from silence, then the steps are even
        assert_eq!(out.len(), 9);
        let lefts: Vec<i16> = out.iter().map(|f| f[0]).collect();
        assert_eq!(&lefts[3..], &[0, 100, 200, 300, 400, 500]);
        assert!(out.iter().all(|f| f[0] == -f[1]));
        // never louder than the input
        let mut loud = Resampler::new(44_100, 48_000);
        let mut o = Vec::new();
        loud.run(&[[i16::MAX, i16::MIN]; 500], &mut o);
        assert!(o
            .iter()
            .skip(2)
            .all(|f| f[0] == i16::MAX && f[1] == i16::MIN));
    }

    #[test]
    fn channels_are_copied_or_mixed() {
        let frames = [[100, 300], [-200, -400], [i16::MAX, i16::MAX]];
        let mut stereo = Vec::new();
        to_wire(&frames, 2, &mut stereo);
        assert_eq!(from_wire(&stereo, 2), frames);
        let mut mono = Vec::new();
        to_wire(&frames, 1, &mut mono);
        assert_eq!(mono.len(), 6);
        assert_eq!(
            from_wire(&mono, 1),
            [[200, 200], [-300, -300], [i16::MAX, i16::MAX]]
        );
        // system bytes round trip, a torn frame at the end is dropped
        let mut bytes = Vec::new();
        bytes_of(&frames, &mut bytes);
        assert_eq!(frames_of(&bytes), frames);
        bytes.push(7);
        assert_eq!(frames_of(&bytes).len(), 3);
        assert_eq!(from_wire(&[1, 0, 2], 1).len(), 1);
    }
}
