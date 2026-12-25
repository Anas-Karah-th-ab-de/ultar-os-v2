//! A DVD's subtitles (VobSub): each line is a small picture of four colours with commands that say
//! when it appears and goes, which of the film's sixteen colours it uses, how opaque they are and
//! where it stands. Everything is hostile input: the commands are counted, the size is looked at
//! before anything is drawn, and a run never writes past its picture.

use crate::{be16, Drawn, Patch, MAX_PIXELS, MAX_SIDE};
use std::time::Duration;

/// Most groups of commands of one line, and commands of a group.
const MAX_GROUPS: usize = 64;
const MAX_COMMANDS: usize = 64;

/// What the text beside the pictures (`.idx`, or the head of a Matroska track) says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    /// The size of the film's picture the places count on.
    pub canvas: (u32, u32),
    /// The sixteen colours: blue, green, red.
    pub palette: [[u8; 3]; 16],
}

impl Default for Head {
    /// Without a text: a European DVD, and greys (what is written is light with a dark edge).
    fn default() -> Head {
        let mut palette = [[0; 3]; 16];
        for (i, colour) in palette.iter_mut().enumerate() {
            *colour = [i as u8 * 17; 3];
        }
        Head {
            canvas: (720, 576),
            palette,
        }
    }
}

impl Head {
    /// Reads `size: 720x576` and `palette: 000000, f0f0f0, …`; other lines are the caller's.
    pub fn read(text: &str) -> Head {
        let mut head = Head::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            match name.trim() {
                "size" => {
                    let sides = value.trim().split_once('x');
                    let sides = sides.and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    let sane = |s: &(u32, u32)| s.0.min(s.1) > 0 && s.0.max(s.1) <= MAX_SIDE;
                    head.canvas = sides.filter(sane).unwrap_or(head.canvas);
                }
                "palette" => {
                    for (colour, hex) in head.palette.iter_mut().zip(value.split(',')) {
                        if let Ok(rgb) = u32::from_str_radix(hex.trim(), 16) {
                            let [_, red, green, blue] = rgb.to_be_bytes();
                            *colour = [blue, green, red];
                        }
                    }
                }
                _ => {}
            }
        }
        head
    }
}

/// What the commands of a line say.
#[derive(Debug, Default)]
struct Commands {
    /// Number and opacity (0–15) of the four colours, the ground first.
    colours: [u8; 4],
    opaque: [u8; 4],
    /// First and last column, first and last row.
    area: Option<[u32; 4]>,
    /// Where the even and the odd rows begin.
    rows: Option<(usize, usize)>,
    from: Option<Duration>,
    to: Option<Duration>,
}

/// Four half bytes, the last one first.
fn nibbles(two: &[u8]) -> [u8; 4] {
    [two[1] & 15, two[1] >> 4, two[0] & 15, two[0] >> 4]
}

impl Commands {
    fn read(line: &[u8]) -> Option<Commands> {
        let mut out = Commands::default();
        let mut at = usize::from(be16(line, 2)?);
        for _ in 0..MAX_GROUPS {
            // a time in steps of 1024/90 000 s
            let Some(ticks) = be16(line, at) else { break };
            let time = Duration::from_micros(u64::from(ticks) * 102_400 / 9);
            let next = usize::from(be16(line, at + 2)?);
            out.group(line.get(at + 4..)?, time);
            if next <= at {
                break;
            }
            at = next;
        }
        Some(out)
    }

    /// One group of commands, all at `time`. A later group (a line that fades out) does not
    /// change how the line looks when it appears.
    fn group(&mut self, mut rest: &[u8], time: Duration) {
        let shown = self.from.is_some() && self.opaque != [0; 4];
        for _ in 0..MAX_COMMANDS {
            let Some((command, data)) = rest.split_first() else {
                return;
            };
            let long = match command {
                0..=2 => 0,
                3 | 4 => 2,
                5 => 6,
                6 => 4,
                7 => usize::from(be16(data, 0).unwrap_or(u16::MAX)),
                _ => return,
            };
            let Some(value) = data.get(..long) else {
                return;
            };
            rest = &data[long..];
            match command {
                0 | 1 => self.from = self.from.or(Some(time)),
                2 => self.to = self.to.or(Some(time)),
                3 if !shown => self.colours = nibbles(value),
                4 if !shown => self.opaque = nibbles(value),
                5 if !shown => {
                    // two numbers of twelve bits in each three bytes
                    let pair = |b: &[u8]| {
                        let (a, m, z) = (u32::from(b[0]), u32::from(b[1]), u32::from(b[2]));
                        [(a << 4) | (m >> 4), ((m & 15) << 8) | z]
                    };
                    let (across, down) = (pair(value), pair(&value[3..]));
                    self.area = Some([across[0], across[1], down[0], down[1]]);
                }
                6 if !shown => {
                    let place = |at| usize::from(be16(value, at).unwrap_or(0));
                    self.rows = Some((place(0), place(2)));
                }
                _ => {}
            }
        }
    }
}

/// When a line appears and goes, counted from its own time (`None`: it does not say).
pub fn times(line: &[u8]) -> (Duration, Option<Duration>) {
    let read = Commands::read(line).unwrap_or_default();
    (read.from.unwrap_or_default(), read.to)
}

/// The size of a whole line in bytes, out of its first two.
pub fn size(line: &[u8]) -> Option<usize> {
    be16(line, 0).map(usize::from).filter(|n| *n > 4)
}

/// The picture of a line.
pub fn draw(line: &[u8], head: &Head) -> Option<Drawn> {
    let read = Commands::read(line)?;
    let [first, last, top, bottom] = read.area?;
    let width = last.checked_sub(first)? + 1;
    let height = bottom.checked_sub(top)? + 1;
    let (wide, high) = (width as usize, height as usize);
    if wide * high > MAX_PIXELS || read.opaque == [0; 4] {
        return None;
    }
    let colours: Vec<[u8; 4]> = (0..4)
        .map(|i| {
            let [b, g, r] = head.palette[usize::from(read.colours[i])];
            [b, g, r, read.opaque[i] * 17]
        })
        .collect();
    let mut bgra = vec![0; wide * high * 4];
    let (even, odd) = read.rows?;
    for (first, from) in [(0, even), (1, odd)] {
        let mut runs = Runs {
            data: line.get(from..)?,
            at: 0,
        };
        for row in (first..high).step_by(2) {
            let row = &mut bgra[row * wide * 4..][..wide * 4];
            runs.row(row, &colours);
        }
    }
    Some(Drawn {
        canvas: head.canvas,
        patches: vec![Patch {
            x: first,
            y: top,
            width,
            height,
            bgra,
        }],
    })
}

/// Runs of four, eight, twelve or sixteen bits.
struct Runs<'a> {
    data: &'a [u8],
    /// In half bytes.
    at: usize,
}

impl Runs<'_> {
    fn nibble(&mut self) -> Option<usize> {
        let byte = *self.data.get(self.at / 2)?;
        let shift = if self.at.is_multiple_of(2) { 4 } else { 0 };
        self.at += 1;
        Some(usize::from((byte >> shift) & 15))
    }

    /// The next run: how many pixels (0: to the end of the row) and which colour.
    fn next(&mut self) -> Option<(usize, usize)> {
        let mut bits = self.nibble()?;
        // the smaller the number, the longer it is
        for least in [4, 16, 64] {
            if bits >= least {
                break;
            }
            bits = (bits << 4) | self.nibble()?;
        }
        Some((bits >> 2, bits & 3))
    }

    /// Fills one row; without runs the rest stays as it is.
    fn row(&mut self, row: &mut [u8], colours: &[[u8; 4]]) {
        let mut rest = row;
        while !rest.is_empty() {
            let Some((count, colour)) = self.next() else {
                return;
            };
            let long = match count {
                0 => rest.len(),
                n => (n * 4).min(rest.len()),
            };
            let (now, later) = rest.split_at_mut(long);
            for pixel in now.chunks_exact_mut(4) {
                pixel.copy_from_slice(&colours[colour]);
            }
            rest = later;
        }
        // every row begins with a whole byte
        self.at += self.at % 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{dvd, Spots};

    /// A line that claims more than a film can show, or whose rows lie nowhere, is not drawn; one
    /// whose commands lead round in a circle comes to an end.
    #[test]
    fn a_line_that_makes_no_sense_shows_nothing() {
        let head = Head::default();
        let line = dvd(&Spots::framed(8, 4), (0, 0), Some(9));
        let commands = usize::from(be16(&line, 2).unwrap());
        let changed = |at: usize, bytes: &[u8]| {
            let mut line = line.clone();
            line[commands + at..][..bytes.len()].copy_from_slice(bytes);
            draw(&line, &head)
        };
        assert!(changed(0, &[]).is_some());
        let area = 11;
        assert_eq!(changed(area, &[0, 0x0F, 0xFF, 0, 0x0F, 0xFF]), None);
        let round = changed(area, &[0xFF, 0xF0, 0]);
        assert_eq!(round, None, "it ends before it begins");
        assert_eq!(changed(area + 7, &[0xFF, 0xFF]), None, "its rows");
        assert_eq!(changed(8, &[0, 0]), None, "all of it clear");
        // the second group leads back to the first
        let back = (commands as u16).to_be_bytes();
        assert!(changed(26, &back).is_some());
        for cut in 0..line.len() {
            let _ = (draw(&line[..cut], &head), times(&line[..cut]));
        }
    }

    #[test]
    fn the_text_beside_the_pictures_gives_size_and_colours() {
        let text = "# VobSub index file, v7\nsize: 720x480\n\
palette: 000000, ff8000, zz, 0000FF\nid: en, index: 0\n";
        let head = Head::read(text);
        assert_eq!(head.canvas, (720, 480));
        assert_eq!(head.palette[1], [0, 0x80, 0xFF], "blue, green, red");
        assert_eq!(head.palette[2], [34; 3], "unreadable: as without a text");
        assert_eq!(head.palette[3], [0xFF, 0, 0]);
        for bad in ["size: 0x9", "size: 99999x9", "size: 720", "size"] {
            assert_eq!(Head::read(bad), Head::default(), "{bad}");
        }
    }

    #[test]
    fn runs_of_every_length_fill_a_row() {
        // 1×3, 5×2, 20×1, 100×2, then to the end with 3
        let bits = [7, 1, 6, 0, 5, 1, 0, 1, 9, 2, 0, 0, 0, 3];
        let data: Vec<u8> = bits.chunks(2).map(|n| n[0] << 4 | n[1]).collect();
        let colours: Vec<[u8; 4]> = (0..4u8).map(|i| [i; 4]).collect();
        let mut row = vec![9; 200 * 4];
        let mut runs = Runs { data: &data, at: 0 };
        runs.row(&mut row, &colours);
        let seen: Vec<u8> = row.chunks(4).map(|p| p[0]).collect();
        let count = |c: u8| seen.iter().filter(|s| **s == c).count();
        assert_eq!([count(0), count(1), count(2), count(3)], [0, 20, 105, 75]);
        assert_eq!((seen[0], seen[1], seen[6], seen[199]), (3, 2, 1, 3));
        assert_eq!(runs.at, 14, "the next row begins with a whole byte");
    }
}
