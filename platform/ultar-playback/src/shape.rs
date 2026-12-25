//! What a stream says about how its pictures are to be shown (its sequence parameter set, H.264
//! annex E). Most films have square points; a DVD has 720 of them in a line and is shown 1024
//! wide (16:9) or 768 (4:3). A Matroska file says the same in its track's display size.

/// The shapes with a number (H.264 table E-1).
const NAMED: [(u32, u32); 17] = [
    (1, 1), // 0: not said
    (1, 1),
    (12, 11),
    (10, 11),
    (16, 11),
    (40, 33),
    (24, 11),
    (20, 11),
    (32, 11),
    (80, 33),
    (18, 11),
    (15, 11),
    (64, 33),
    (160, 99),
    (4, 3),
    (3, 2),
    (2, 1),
];
/// "The two numbers follow."
const EXTENDED: u32 = 255;
/// How much wider or higher than its points a film may be shown.
const MOST: u64 = 4;

/// What a stream says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Said {
    /// The shape of the points; square when nothing is said.
    pub point: (u32, u32),
    /// Its numbers run from 0 to 255, not from 16 to 235.
    pub full: bool,
    /// How its colours were made into numbers (table E-5; 2: not said).
    pub matrix: u32,
}

impl Default for Said {
    fn default() -> Said {
        Said {
            point: (1, 1),
            full: false,
            matrix: 2,
        }
    }
}

/// Width and height of a film of `size` points of the shape `point`, as it is to be shown: one
/// side grows, none loses points.
pub(crate) fn shown(size: (u32, u32), point: (u32, u32)) -> (u32, u32) {
    let ((w, h), (across, down)) = (size, (u64::from(point.0), u64::from(point.1)));
    let sane = across > 0 && down > 0 && across <= down * MOST && down <= across * MOST;
    let scaled = |side: u32, by: u64, of: u64| {
        let side = (u64::from(side) * by + of / 2) / of;
        u32::try_from(side).unwrap_or(u32::MAX)
    };
    match across.cmp(&down) {
        _ if !sane => size,
        std::cmp::Ordering::Equal => size,
        std::cmp::Ordering::Greater => (scaled(w, across, down), h),
        std::cmp::Ordering::Less => (w, scaled(h, down, across)),
    }
}

/// What a stream with these parameter sets (start codes between them) says.
pub(crate) fn of_stream(header: &[u8]) -> Said {
    let starts = header.windows(3).enumerate();
    let mut units = starts.filter(|(_, w)| *w == [0, 0, 1]).map(|(i, _)| i + 3);
    let set = units.find(|at| header.get(*at).is_some_and(|b| b & 0x1f == 7));
    let set = set.and_then(|at| header.get(at + 1..)).unwrap_or_default();
    let (mut bits, mut said) = (Bits::of(set), Said::default());
    if bits.head() == Some(true) {
        // a set that ends too early has said what stands before its end
        let _ = bits.words(&mut said);
    }
    said
}

/// The bits of a parameter set, without the bytes that only keep start codes apart.
struct Bits {
    data: Vec<u8>,
    at: usize,
}

impl Bits {
    fn of(unit: &[u8]) -> Bits {
        let (mut data, mut zeros) = (Vec::with_capacity(unit.len()), 0);
        for &byte in unit {
            match byte {
                // it only keeps the two zeros before it from looking like a start code
                3 if zeros >= 2 => {
                    zeros = 0;
                    continue;
                }
                // the next unit begins
                0 | 1 if zeros >= 2 => break,
                0 => zeros += 1,
                _ => zeros = 0,
            }
            data.push(byte);
        }
        Bits { data, at: 0 }
    }

    fn bits(&mut self, count: u32) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = *self.data.get(self.at / 8)?;
            value = (value << 1) | u32::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(value)
    }

    fn flag(&mut self) -> Option<bool> {
        self.bits(1).map(|b| b == 1)
    }

    /// A number in the Exp-Golomb code (`ue(v)`).
    fn number(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while !self.flag()? {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1 << zeros) - 1 + self.bits(zeros)?)
    }

    fn skip(&mut self, numbers: u32) -> Option<()> {
        (0..numbers).try_for_each(|_| self.number().map(|_| ()))
    }

    /// A list of factors (`scaling_list`), left behind.
    fn factors(&mut self, count: u32) -> Option<()> {
        let (mut last, mut next) = (8i64, 8i64);
        for _ in 0..count {
            if next != 0 {
                let code = i64::from(self.number()?);
                // se(v): 0, 1, −1, 2, −2 …
                let change = if code % 2 == 1 {
                    code / 2 + 1
                } else {
                    -(code / 2)
                };
                next = (last + change).rem_euclid(256);
            }
            last = if next == 0 { last } else { next };
        }
        Some(())
    }

    /// Leaves behind what stands in front (H.264 §7.3.2.1.1); `true`: it says how to show it.
    fn head(&mut self) -> Option<bool> {
        let profile = self.bits(8)?;
        self.bits(16)?;
        self.skip(1)?;
        if matches!(
            profile,
            44 | 83 | 86 | 100 | 110 | 118 | 122 | 128 | 134 | 135 | 138 | 139 | 244
        ) {
            self.colours()?;
        }
        self.skip(1)?;
        match self.number()? {
            0 => self.skip(1)?,
            1 => {
                self.bits(1)?;
                self.skip(2)?;
                let cycle = self.number().filter(|n| *n <= 255)?;
                self.skip(cycle)?;
            }
            _ => {}
        }
        self.skip(1)?;
        self.bits(1)?;
        self.skip(2)?;
        if !self.flag()? {
            self.bits(1)?;
        }
        self.bits(1)?;
        if self.flag()? {
            self.skip(4)?;
        }
        self.flag()
    }

    /// How the pictures are to be shown (annex E.1.1).
    fn words(&mut self, said: &mut Said) -> Option<()> {
        if self.flag()? {
            said.point = match self.bits(8)? {
                EXTENDED => (self.bits(16)?, self.bits(16)?),
                number => NAMED.get(number as usize).copied().unwrap_or((1, 1)),
            };
        }
        if self.flag()? {
            self.bits(1)?;
        }
        if self.flag()? {
            self.bits(3)?;
            said.full = self.flag()?;
            if self.flag()? {
                self.bits(16)?;
                said.matrix = self.bits(8)?;
            }
        }
        Some(())
    }

    /// What the higher profiles say about colours and factors, left behind.
    fn colours(&mut self) -> Option<()> {
        let format = self.number()?;
        if format == 3 {
            self.bits(1)?;
        }
        self.skip(2)?;
        self.bits(1)?;
        if self.flag()? {
            for list in 0..if format == 3 { 12 } else { 8 } {
                if self.flag()? {
                    self.factors(if list < 6 { 16 } else { 64 })?;
                }
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_side_grows_and_nonsense_changes_nothing() {
        assert_eq!(shown((720, 576), (64, 45)), (1024, 576));
        assert_eq!(shown((720, 576), (16, 15)), (768, 576));
        assert_eq!(shown((720, 480), (8, 9)), (720, 540));
        assert_eq!(shown((1920, 1080), (1, 1)), (1920, 1080));
        for bad in [(0, 1), (1, 0), (65_535, 1), (1, 9)] {
            assert_eq!(shown((64, 48), bad), (64, 48), "{bad:?}");
        }
    }

    /// Parameter sets made with x264 (25.12.2026, `setsar`): a PAL film in 16:9 and in 4:3, an
    /// NTSC film, one with a numbered shape and two fields to a picture, one of odd points, one
    /// that says nothing about them.
    const SETS: [(&str, (u32, u32)); 6] = [
        (
            "6764001eacd940b4126ffc010000b440000003004000000c83c58b6580",
            (64, 45),
        ),
        (
            "6764001eacd940b4126ffc0040003c40000003004000000c83c58b6580",
            (16, 15),
        ),
        (
            "6742c01eda02d0f6ffc002000244000003000400000300c83c58ba80",
            (8, 9),
        ),
        ("674d4015eca227e5c084000003000400000300c87c50a658", (12, 11)),
        (
            "6764000aacd9447bff006100531000000300100000030320f1225960",
            (97, 83),
        ),
        ("674d401eeca05017fcb0800000030080000019078b16cb", (1, 1)),
    ];

    /// Writes a parameter set bit by bit.
    #[derive(Default)]
    struct Writer(Vec<bool>);

    impl Writer {
        fn bits(&mut self, value: u32, count: u32) -> &mut Writer {
            self.0.extend((0..count).rev().map(|i| value >> i & 1 == 1));
            self
        }

        fn number(&mut self, value: u32) -> &mut Writer {
            let length = 32 - (value + 1).leading_zeros();
            self.bits(0, length - 1).bits(value + 1, length)
        }

        fn numbers(&mut self, values: &[u32]) -> &mut Writer {
            for value in values {
                self.number(*value);
            }
            self
        }

        fn set(&self) -> Vec<u8> {
            let byte = |bits: &[bool]| {
                let bits = bits.iter().enumerate();
                bits.fold(0u8, |byte, (i, bit)| byte | u8::from(*bit) << (7 - i))
            };
            let mut set = vec![0, 0, 1, 0x67];
            for byte in self.0.chunks(8).map(byte) {
                // two zeros and a small byte after them would look like a start code
                if set.ends_with(&[0, 0]) && byte <= 3 {
                    set.push(3);
                }
                set.push(byte);
            }
            set
        }
    }

    /// What x264 does not write: factors in the set itself (one list that ends early, one of 64),
    /// colours at full width, the order of pictures by a cycle, an edge cut off by a number so
    /// large that its zeros have to be kept apart.
    #[test]
    fn what_stands_before_the_shape_is_left_behind() {
        let mut set = Writer::default();
        set.bits(244, 8).bits(0x001e, 16).numbers(&[0, 3]);
        set.bits(0, 1).numbers(&[0, 0]).bits(0, 1).bits(1, 1);
        for list in 0..12 {
            match list {
                // −8: from here on the last factor stays
                0 => set.bits(1, 1).numbers(&[16]),
                7 => set.bits(1, 1).numbers(&[1; 64]),
                _ => set.bits(0, 1),
            };
        }
        set.numbers(&[0, 1]).bits(0, 1).numbers(&[4, 5, 2, 7, 9]);
        set.number(1).bits(0, 1).numbers(&[44, 35]).bits(1, 1);
        set.bits(1, 1).bits(1, 1).numbers(&[0, 1, 0, (1 << 30) - 1]);
        set.bits(1, 1).bits(1, 1);
        let known = set.0.len();
        // the shape; what may be cut off; a kind of film, all numbers, three about colours
        set.bits(14, 8).bits(0b11, 2);
        set.bits(1, 1).bits(5, 3).bits(1, 1);
        set.bits(1, 1).bits(9, 8).bits(14, 8).bits(9, 8);
        let mut said = Said {
            point: (4, 3),
            full: true,
            matrix: 9,
        };
        assert_eq!(of_stream(&set.set()), said);
        // it ends within the last number: what stood before it was said
        set.0.truncate(set.0.len() - 8);
        while set.0.len() % 8 != 0 {
            set.0.pop();
        }
        said.matrix = 2;
        assert_eq!(of_stream(&set.set()), said);
        // a number the table does not have, and a set that ends before the shape
        set.0.truncate(known);
        set.bits(99, 8).bits(0, 8);
        assert_eq!(of_stream(&set.set()), Said::default());
        set.0.truncate(known - 40);
        assert_eq!(of_stream(&set.set()), Said::default());
    }

    #[test]
    fn the_shape_stands_in_the_streams_own_words() {
        for (hex, shape) in SETS {
            let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
            let set: Vec<u8> = (0..hex.len()).step_by(2).map(byte).collect();
            let header = [&[0, 0, 0, 1][..], &set, &[0, 0, 0, 1, 0x68, 0xce]].concat();
            assert_eq!(of_stream(&header).point, shape, "{hex}");
            // cut or changed: another answer or none, never a panic
            for cut in 0..header.len() {
                of_stream(&header[..cut]);
                let mut other = header.clone();
                other[cut] ^= 0x55;
                of_stream(&other);
            }
        }
        assert_eq!(of_stream(&[]), Said::default());
    }
}
