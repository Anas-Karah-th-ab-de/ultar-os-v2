//! What a monitor plays: the "EDID-like data" (ELD) of an HDA codec (HDA specification, 7.3.3.34.1), made from the
//! audio blocks of a monitor's EDID (CTA-861) on the side of the graphics driver, read on the side of the sound driver.
//!
//! Both come from outside (a monitor, an adapter): every length is checked, and a monitor that names no sound at all
//! gets none.

use alloc::string::String;
use alloc::vec::Vec;

/// Bytes before the monitor's name.
const FIXED: usize = 20;
/// Longest name.
const NAME: usize = 16;
/// Most formats (a field of four bits counts them).
const FORMATS: usize = 15;
/// Version of the layout this crate writes and the only one it reads.
const VERSION: u8 = 2 << 3;
/// Largest ELD: what the codec's buffer holds.
pub const MAX: usize = 84;
const BLOCK: usize = 128;

/// One sound format a monitor takes (a "short audio descriptor").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// Coding (1: plain samples).
    pub coding: u8,
    /// Most channels.
    pub channels: u8,
    /// Sample rates: bit 0 32 kHz, 1 44.1, 2 48, 3 88.2, 4 96, 5 176.4, 6 192.
    pub rates: u8,
    /// For plain samples: bit 0 16 bit, 1 20, 2 24.
    pub depths: u8,
}

/// Plain samples, 48 kHz, 16 bit, two channels: what this system plays, and what every monitor with sound has to take.
const PLAIN: Format = Format {
    coding: 1,
    channels: 2,
    rates: 0b111,
    depths: 1,
};

impl Format {
    fn read(b: &[u8]) -> Option<Format> {
        let coding = b[0] >> 3 & 0xf;
        (coding != 0).then_some(Format {
            coding,
            channels: (b[0] & 7) + 1,
            rates: b[1] & 0x7f,
            depths: b[2],
        })
    }

    fn bytes(&self) -> [u8; 3] {
        [
            self.coding << 3 | (self.channels - 1) & 7,
            self.rates,
            self.depths,
        ]
    }
}

/// The way to the monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plug {
    /// HDMI (also behind an adapter that turns DisplayPort into it for the monitor only).
    Hdmi,
    /// DisplayPort.
    DisplayPort,
}

/// What a monitor plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Eld {
    /// The way to it.
    pub plug: Plug,
    /// Its name (may be empty).
    pub name: String,
    /// Speakers it says it has (bit 0: front left and right); 0: it does not say.
    pub speakers: u8,
    /// How much later its picture is than its sound, in 2 ms; 0: not later, or it does not say.
    pub delay: u8,
    /// Its formats.
    pub formats: Vec<Format>,
    /// Manufacturer and product, as in the EDID.
    pub id: [u8; 4],
}

/// The name in the descriptors of an EDID's first block.
fn monitor_name(edid: &[u8]) -> String {
    let named = (54..126).step_by(18).filter_map(|at| edid.get(at..at + 18));
    let text = named
        .filter(|d| d[..5] == [0, 0, 0, 0xfc, 0])
        .map(|d| &d[5..])
        .next();
    let text = text.unwrap_or_default().iter().take_while(|c| **c != b'\n');
    let shown = text.map(|c| {
        if (0x20..0x7f).contains(c) {
            *c as char
        } else {
            '?'
        }
    });
    String::from(shown.collect::<String>().trim_end())
}

impl Eld {
    /// From a monitor's EDID (all blocks). `None`: it takes no sound (no CTA block that says so).
    pub fn of_edid(edid: &[u8], plug: Plug) -> Option<Eld> {
        let first = edid.get(..BLOCK)?;
        let sums = |b: &[u8]| b.iter().fold(0u8, |a, x| a.wrapping_add(*x)) == 0;
        let mut e = Eld {
            plug,
            name: monitor_name(first),
            speakers: 0,
            delay: 0,
            formats: Vec::new(),
            id: [first[8], first[9], first[10], first[11]],
        };
        let mut sound = false;
        for b in edid
            .chunks_exact(BLOCK)
            .skip(1)
            .filter(|b| b[0] == 2 && sums(b))
        {
            // revision 1 has no such bit and no blocks
            sound |= b[1] >= 2 && b[3] & 1 << 6 != 0;
            e.blocks(
                b.get(4..usize::from(b[2]).clamp(4, BLOCK - 1))
                    .unwrap_or_default(),
            );
        }
        if !sound && e.formats.is_empty() {
            return None;
        }
        if !e.formats.iter().any(|f| f.coding == 1) {
            // "basic audio": two channels of plain samples need no words
            e.formats.insert(0, PLAIN);
        }
        e.formats.truncate(FORMATS);
        Some(e)
    }

    /// The data blocks of one CTA extension.
    fn blocks(&mut self, mut b: &[u8]) {
        while let Some((head, rest)) = b.split_first() {
            let len = usize::from(head & 0x1f);
            let Some(data) = rest.get(..len) else { return };
            match head >> 5 {
                1 => self
                    .formats
                    .extend(data.chunks_exact(3).filter_map(Format::read)),
                4 => self.speakers = data.first().copied().unwrap_or(0),
                // HDMI's own block: how late picture and sound are, where it says so; each (value - 1) * 2 ms,
                // 0 and 252 to 255: no such number
                3 if data.get(..3) == Some(&[3, 0x0c, 0])
                    && data.get(7).is_some_and(|f| f & 0x80 != 0) =>
                {
                    let known = |at: usize| data.get(at).copied().filter(|v| (1..252).contains(v));
                    self.delay = known(8)
                        .zip(known(9))
                        .map_or(0, |(picture, sound)| picture.saturating_sub(sound));
                }
                _ => {}
            }
            b = &rest[len..];
        }
    }

    /// Whether it takes what this system plays: 48 kHz, 16 bit, two channels of plain samples.
    pub fn plays(&self) -> bool {
        self.formats
            .iter()
            .any(|f| f.coding == 1 && f.channels >= 2 && f.rates & 1 << 2 != 0 && f.depths & 1 != 0)
    }

    /// As the codec's buffer holds it, whole words.
    pub fn bytes(&self) -> Vec<u8> {
        let name: Vec<u8> = self.name.bytes().take(NAME).collect();
        let room = (MAX - FIXED - name.len()) / 3;
        let formats = &self.formats[..self.formats.len().min(FORMATS).min(room)];
        let mut b = alloc::vec![0u8; FIXED];
        b[0] = VERSION;
        b[4] = 3 << 5 | name.len() as u8; // CTA-861-D
        b[5] = (formats.len() as u8) << 4
            | if self.plug == Plug::DisplayPort {
                1 << 2
            } else {
                0
            };
        b[6] = self.delay;
        b[7] = self.speakers;
        b[16..20].copy_from_slice(&self.id);
        b.extend(name);
        b.extend(formats.iter().flat_map(Format::bytes));
        b.resize(b.len().next_multiple_of(4), 0);
        b[2] = ((b.len() - 4) / 4) as u8;
        b
    }

    /// Reads one from a codec's buffer. `None`: not one, or not the version known.
    pub fn read(b: &[u8]) -> Option<Eld> {
        let head = b.get(..FIXED)?;
        let end = 4 + usize::from(head[2]) * 4;
        let b = b.get(..end)?;
        let (named, counted) = (usize::from(head[4] & 0x1f), usize::from(head[5] >> 4));
        if head[0] & 0xf8 != VERSION || named > NAME {
            return None;
        }
        let name = b.get(FIXED..FIXED + named)?;
        let formats = b.get(FIXED + named..FIXED + named + counted * 3)?;
        let shown = name.iter().map(|c| {
            if (0x20..0x7f).contains(c) {
                *c as char
            } else {
                '?'
            }
        });
        Some(Eld {
            plug: if head[5] >> 2 & 3 == 1 {
                Plug::DisplayPort
            } else {
                Plug::Hdmi
            },
            name: shown.collect(),
            speakers: head[7],
            delay: head[6],
            formats: formats.chunks_exact(3).filter_map(Format::read).collect(),
            id: [head[16], head[17], head[18], head[19]],
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn sealed(mut b: Vec<u8>) -> Vec<u8> {
        b.resize(BLOCK, 0);
        b[127] = 0u8.wrapping_sub(b[..127].iter().fold(0, |a: u8, x| a.wrapping_add(*x)));
        b
    }

    /// An EDID with a name and one CTA extension of these data blocks.
    pub fn edid(name: &str, basic: bool, blocks: &[u8]) -> Vec<u8> {
        let mut first = alloc::vec![0u8, 255, 255, 255, 255, 255, 255, 0, 0x10, 0xac, 0xc4, 0xa0];
        first.resize(54, 0);
        first.extend([0, 0, 0, 0xfc, 0]);
        first.extend(name.bytes().chain(*b"\n").chain([b' '; 13]).take(13));
        first.resize(126, 0);
        first.push(1);
        let mut ext = alloc::vec![2u8, 3, 4 + blocks.len() as u8, if basic { 0x40 } else { 0 }];
        ext.extend(blocks);
        [sealed(first), sealed(ext)].concat()
    }

    /// Stereo to 48 kHz in 16 bit, Dolby Digital with 6 channels; front speakers; the picture 20 ms after the sound.
    const TELEVISION: [u8; 22] = [
        0x26, 0x09, 0x07, 0x01, 0x15, 0x07, 0x50, 0x83, 0x01, 0, 0, 0x6a, 3, 0x0c, 0, 0x10, 0, 0,
        0x2d, 0x80, 21, 11,
    ];

    #[test]
    fn a_televisions_sound_is_found_and_goes_through_the_codecs_buffer() {
        let e = Eld::of_edid(&edid("LG TV", true, &TELEVISION), Plug::Hdmi).unwrap();
        assert_eq!((e.name.as_str(), e.speakers, e.delay), ("LG TV", 1, 10));
        assert_eq!(e.formats.len(), 2);
        assert_eq!(
            e.formats[0],
            Format {
                coding: 1,
                channels: 2,
                rates: 7,
                depths: 1
            }
        );
        assert_eq!((e.formats[1].coding, e.formats[1].channels), (2, 6));
        assert!(e.plays());
        let b = e.bytes();
        assert_eq!(b.len() % 4, 0);
        assert_eq!((b[0], usize::from(b[2]) * 4 + 4), (0x10, b.len()));
        assert_eq!((b[4], b[5]), (0x65, 0x20));
        assert_eq!(b[16..20], [0x10, 0xac, 0xc4, 0xa0]);
        assert_eq!(&b[20..25], b"LG TV");
        assert_eq!(b[25..31], [0x09, 7, 1, 0x15, 7, 0x50]);
        assert_eq!(Eld::read(&b).unwrap(), e);
    }

    #[test]
    fn basic_audio_without_words_is_stereo() {
        let e = Eld::of_edid(&edid("Monitor", true, &[]), Plug::DisplayPort).unwrap();
        assert_eq!(e.formats, [PLAIN]);
        assert!(e.plays());
        assert_eq!(e.bytes()[5], 0x14, "one format, DisplayPort");
        assert_eq!(Eld::read(&e.bytes()).unwrap().plug, Plug::DisplayPort);
    }

    #[test]
    fn a_monitor_without_speakers_gets_no_sound() {
        assert_eq!(Eld::of_edid(&edid("Silent", false, &[]), Plug::Hdmi), None);
        // no extension at all
        assert_eq!(
            Eld::of_edid(&edid("Old", true, &[])[..BLOCK], Plug::Hdmi),
            None
        );
        assert_eq!(Eld::of_edid(&[], Plug::Hdmi), None);
        // a damaged extension is not believed
        let mut e = edid("X", true, &TELEVISION);
        e[200] ^= 1;
        assert_eq!(Eld::of_edid(&e, Plug::Hdmi), None);
    }

    #[test]
    fn what_a_monitor_cannot_play_is_known() {
        // plain samples with 32 kHz only
        let e = Eld::of_edid(&edid("Odd", true, &[0x23, 0x09, 0x01, 0x01]), Plug::Hdmi).unwrap();
        assert!(!e.plays());
    }

    #[test]
    fn many_formats_fit_the_buffer() {
        let mut blocks = Vec::new();
        for _ in 0..3 {
            blocks.push(0x20 | 30);
            blocks.extend([0x0f, 0x7f, 7].repeat(10));
        }
        let e = Eld::of_edid(&edid("A name of thirt", true, &blocks), Plug::Hdmi).unwrap();
        assert_eq!(e.formats.len(), FORMATS);
        let b = e.bytes();
        assert!(b.len() <= MAX, "{}", b.len());
        assert_eq!(Eld::read(&b).unwrap().formats.len(), FORMATS);
    }

    /// Any bytes: read or refused, never a stop.
    #[test]
    fn damaged_data_stops_nothing() {
        let good = edid("LG TV", true, &TELEVISION);
        let eld = Eld::of_edid(&good, Plug::Hdmi).unwrap().bytes();
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..200_000 {
            let (mut e, mut l) = (good.clone(), eld.clone());
            for _ in 0..4 {
                let (at, v) = (next() as usize, next() as u8);
                e[BLOCK + at % 127] = v;
                let n = l.len();
                l[at % n] = v;
            }
            let sum = e[BLOCK..255].iter().fold(0u8, |a, x| a.wrapping_add(*x));
            e[255] = 0u8.wrapping_sub(sum);
            if let Some(e) = Eld::of_edid(&e, Plug::Hdmi) {
                assert!(e.bytes().len() <= MAX);
            }
            let _ = Eld::read(&l).map(|e| e.bytes());
            let _ = Eld::read(&l[..next() as usize % l.len()]);
        }
    }
}
