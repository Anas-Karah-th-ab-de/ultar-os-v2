//! Blu-ray's subtitles (Presentation Graphic Stream). They come as display sets: a composition
//! (which objects stand where, or none: the screen is cleared), palettes and objects. An object
//! may stay for later sets of its epoch, so a set is drawn from the last one that begins an epoch.
//! Everything is hostile input: sizes are looked at before anything is drawn, a run never writes
//! past its picture, and a set that makes no sense shows nothing.

use crate::{be16, Drawn, Patch, MAX_PIXELS, MAX_SIDE};
use std::collections::BTreeMap;

const PALETTE: u8 = 0x14;
const OBJECT: u8 = 0x15;
/// The type of the piece a display set begins with.
pub const COMPOSITION: u8 = 0x16;
/// Most pieces looked at of one display set (the largest object of a player comes in 64).
const MAX_PIECES: usize = 1024;
/// Most objects of one composition (the format allows two), of one epoch, and palettes of it.
const MAX_PLACED: usize = 8;
const MAX_OBJECTS: usize = 64;
const MAX_PALETTES: usize = 8;
/// Most packed bytes of the objects of one epoch (a player has room for 1 MiB, one for UHD for 4).
const MAX_RUNS: usize = 16 << 20;

/// The pieces of a display set: a type, then the content. In a `.sup` file each piece has "PG"
/// and two times in front (`headed`), in a Matroska block it stands bare.
pub struct Pieces<'a> {
    pub data: &'a [u8],
    pub headed: bool,
}

impl<'a> Iterator for Pieces<'a> {
    type Item = (u8, &'a [u8]);

    fn next(&mut self) -> Option<(u8, &'a [u8])> {
        let data = match self.headed {
            true => self.data.strip_prefix(b"PG")?.get(8..)?,
            false => self.data,
        };
        let long = usize::from(be16(data, 1)?);
        let content = data.get(3..3 + long)?;
        self.data = &data[3 + long..];
        Some((*data.first()?, content))
    }
}

/// What the head of a composition says without drawing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Composition {
    /// Everything it needs comes with it or after it: an epoch begins, or a player may start here.
    pub begins: bool,
    /// Something is shown (else the screen is cleared).
    pub shows: bool,
}

/// The composition a display set begins with; `data` may be cut off behind it.
pub fn composition(data: &[u8], headed: bool) -> Option<Composition> {
    let (kind, head) = Pieces { data, headed }.next()?;
    (kind == COMPOSITION && head.len() >= 11).then(|| Composition {
        begins: head[7] & 0xC0 != 0,
        shows: head[10] != 0,
    })
}

/// An object: its size and its runs, still packed.
#[derive(Default)]
struct Object {
    size: (u32, u32),
    runs: Vec<u8>,
}

/// An object in the composition: where it stands and the part of it that is shown.
struct Placed {
    object: u16,
    at: (u32, u32),
    /// Left out at the start and the top, and the size shown.
    part: Option<[u32; 4]>,
}

/// The state of an epoch.
#[derive(Default)]
pub struct Epoch {
    canvas: (u32, u32),
    palettes: BTreeMap<u8, Box<[[u8; 4]; 256]>>,
    objects: BTreeMap<u16, Object>,
    /// The object whose pieces are still coming.
    open: Option<u16>,
    palette: u8,
    placed: Vec<Placed>,
}

impl Epoch {
    /// Takes the pieces of one display set.
    pub fn take(&mut self, set: Pieces) {
        for (kind, data) in set.take(MAX_PIECES) {
            let _ = match kind {
                COMPOSITION => self.compose(data),
                PALETTE => self.colours(data),
                OBJECT => self.object(data),
                _ => Some(()),
            };
        }
    }

    fn compose(&mut self, data: &[u8]) -> Option<()> {
        self.placed.clear();
        let side = |at| be16(data, at).map(u32::from);
        self.canvas = (side(0)?, side(2)?);
        let state = *data.get(7)?;
        if state & 0x80 != 0 {
            self.palettes.clear();
            self.objects.clear();
        }
        self.open = None;
        self.palette = *data.get(9)?;
        let mut rest = data.get(11..)?;
        for _ in 0..usize::from(data[10]).min(MAX_PLACED) {
            let side = |at| be16(rest, at).map(u32::from);
            let cropped = rest.get(3)? & 0x80 != 0;
            let part = match cropped {
                true => Some([side(8)?, side(10)?, side(12)?, side(14)?]),
                false => None,
            };
            let placed = Placed {
                object: be16(rest, 0)?,
                at: (side(4)?, side(6)?),
                part,
            };
            rest = rest.get(if cropped { 16 } else { 8 }..)?;
            self.placed.push(placed);
        }
        Some(())
    }

    /// Entries of a palette: number, brightness, red and blue difference, how opaque.
    fn colours(&mut self, data: &[u8]) -> Option<()> {
        let id = *data.first()?;
        if self.palettes.len() >= MAX_PALETTES && !self.palettes.contains_key(&id) {
            return None;
        }
        let palette = self.palettes.entry(id);
        let palette = palette.or_insert_with(|| Box::new([[0; 4]; 256]));
        let fine = self.canvas.1 > 576;
        for e in data.get(2..)?.chunks_exact(5) {
            palette[usize::from(e[0])] = colour([e[1], e[2], e[3]], e[4], fine);
        }
        Some(())
    }

    /// An object, or the next piece of one that is too long for a single piece.
    fn object(&mut self, data: &[u8]) -> Option<()> {
        let (id, place) = (be16(data, 0)?, *data.get(3)?);
        let held: usize = self.objects.values().map(|o| o.runs.len()).sum();
        if held + data.len() > MAX_RUNS {
            return None;
        }
        if place & 0x80 == 0 {
            let object = self
                .objects
                .get_mut(&id)
                .filter(|_| self.open == Some(id))?;
            object.runs.extend_from_slice(data.get(4..)?);
        } else {
            if self.objects.len() >= MAX_OBJECTS && !self.objects.contains_key(&id) {
                return None;
            }
            let size = (be16(data, 7)?.into(), be16(data, 9)?.into());
            let runs = data.get(11..)?.to_vec();
            self.objects.insert(id, Object { size, runs });
        }
        self.open = (place & 0x40 == 0).then_some(id);
        Some(())
    }

    /// What the composition shows.
    pub fn draw(&self) -> Option<Drawn> {
        let mut room = MAX_PIXELS;
        let palette = self.palettes.get(&self.palette)?;
        let mut patches = Vec::new();
        for placed in &self.placed {
            let Some(object) = self.objects.get(&placed.object) else {
                continue;
            };
            let (width, height) = object.size;
            let pixels = width as usize * height as usize;
            if width == 0 || height == 0 || width.max(height) > MAX_SIDE || pixels > room {
                continue;
            }
            room -= pixels;
            let spots = unpack(&object.runs, width as usize, height as usize);
            let bgra = spots.iter().flat_map(|spot| palette[usize::from(*spot)]);
            let whole = Patch {
                x: placed.at.0,
                y: placed.at.1,
                width,
                height,
                bgra: bgra.collect(),
            };
            patches.push(match placed.part {
                Some(part) => whole.part(part),
                None => whole,
            });
        }
        patches.retain(|p| p.width > 0 && p.height > 0);
        let sides = self.canvas.0.min(self.canvas.1) > 0;
        let sane = sides && self.canvas.0.max(self.canvas.1) <= MAX_SIDE;
        (sane && !patches.is_empty()).then_some(Drawn {
            canvas: self.canvas,
            patches,
        })
    }
}

/// A colour of a palette as blue, green, red and how opaque. Films in HD use other weights than
/// those of a DVD's size.
fn colour([y, cr, cb]: [u8; 3], alpha: u8, fine: bool) -> [u8; 4] {
    let (y, cr, cb) = (
        1.164 * (f32::from(y) - 16.0),
        f32::from(cr) - 128.0,
        f32::from(cb) - 128.0,
    );
    let (red, green, blue) = match fine {
        true => (1.793 * cr, -0.213 * cb - 0.533 * cr, 2.112 * cb),
        false => (1.596 * cr, -0.392 * cb - 0.813 * cr, 2.017 * cb),
    };
    // (a number outside 0–255 becomes the nearest one)
    let byte = |c: f32| (y + c).round() as u8;
    [byte(blue), byte(green), byte(red), alpha]
}

/// The runs of an object as the number of a colour for each pixel; what the runs leave out has
/// colour 0, what they have too much is dropped.
fn unpack(runs: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0; width * height];
    let (mut x, mut y) = (0, 0);
    let mut bytes = runs.iter().copied();
    while let (Some(first), true) = (bytes.next(), y < height) {
        let (count, colour) = match first {
            0 => {
                let Some(how) = bytes.next() else { break };
                let mut count = usize::from(how & 0x3F);
                if how & 0x40 != 0 {
                    count = (count << 8) | usize::from(bytes.next().unwrap_or(0));
                }
                let colour = match how & 0x80 {
                    0 => 0,
                    _ => bytes.next().unwrap_or(0),
                };
                if how == 0 {
                    // the end of a line
                    (x, y) = (0, y + 1);
                }
                (count, colour)
            }
            colour => (1, colour),
        };
        let to = (x + count).min(width);
        if y < height {
            out[y * width + x..y * width + to].fill(colour);
        }
        x = to;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{bare, blu_ray, Piece, Spots};

    fn drawn(sets: &[Vec<Piece>]) -> Option<Drawn> {
        let mut epoch = Epoch::default();
        for set in sets {
            let (data, headed) = (&bare(set), false);
            epoch.take(Pieces { data, headed });
        }
        epoch.draw()
    }

    #[test]
    fn a_part_beside_its_picture_shows_nothing() {
        let whole = blu_ray((1920, 1080), Some((&Spots::framed(4, 4), (10, 20))));
        let part = |part: [u16; 4]| {
            let mut set = whole.clone();
            set[0].1[14] = 0x80;
            set[0].1.extend(part.iter().flat_map(|w| w.to_be_bytes()));
            drawn(&[set])
        };
        for beside in [[9, 0, 4, 4], [0, 9, 4, 4], [u16::MAX; 4], [0, 0, 0, 4]] {
            assert_eq!(part(beside), None, "{beside:?}");
        }
        let inside = part([1, 1, 2, 9]).expect("the part inside is shown");
        let sizes = inside.patches.iter().map(|p| (p.width, p.height));
        assert_eq!(sizes.collect::<Vec<_>>(), [(2, 3)]);
    }

    #[test]
    fn an_object_that_never_ends_does_not_fill_the_memory() {
        let set = blu_ray((1920, 1080), Some((&Spots::framed(4, 4), (0, 0))));
        let mut epoch = Epoch::default();
        epoch.take(Pieces {
            data: &bare(&set[..3]),
            headed: false,
        });
        let more = (OBJECT, [vec![0; 4], vec![7; 60_000]].concat());
        for _ in 0..400 {
            epoch.take(Pieces {
                data: &bare(std::slice::from_ref(&more)),
                headed: false,
            });
        }
        let held: usize = epoch.objects.values().map(|o| o.runs.len()).sum();
        assert!(held <= MAX_RUNS, "{held}");
        assert!(epoch.draw().is_some(), "what fits is shown");
    }

    #[test]
    fn a_set_of_countless_pieces_is_not_read_to_its_end() {
        let set = blu_ray((1920, 1080), Some((&Spots::framed(4, 4), (0, 0))));
        let behind = |pieces: usize| {
            let mut long = set[..2].to_vec();
            long.extend(vec![(0x80, Vec::new()); pieces]);
            long.extend_from_slice(&set[2..]);
            drawn(&[long])
        };
        assert!(behind(1000).is_some() && behind(MAX_PIECES).is_none());
    }

    #[test]
    fn runs_become_pixels_and_never_leave_the_picture() {
        // one pixel, two of colour 0, three of colour 7, the end of the line
        let line = [5, 0, 2, 0, 0x83, 7, 0, 0];
        assert_eq!(unpack(&line, 6, 1), [5, 0, 0, 7, 7, 7]);
        // long forms: 300 of colour 0 and 300 of colour 9
        let long = [0, 0x41, 0x2C, 0, 0xC1, 0x2C, 9];
        let out = unpack(&long, 600, 1);
        assert!(out[..300].iter().all(|c| *c == 0) && out[300..].iter().all(|c| *c == 9));
        // too much for the line, too many lines, cut off in the middle
        assert_eq!(unpack(&[0, 0xFF, 0xFF, 3, 0, 0, 4], 2, 2), [3, 3, 4, 0]);
        assert_eq!(unpack(&[1, 0, 0, 2, 0, 0, 3, 0, 0], 1, 2), [1, 2]);
        for cut in 0..long.len() {
            assert_eq!(unpack(&long[..cut], 600, 1).len(), 600);
        }
    }

    #[test]
    fn colours_are_those_of_the_film() {
        for fine in [true, false] {
            assert_eq!(colour([235, 128, 128], 255, fine), [255, 255, 255, 255]);
            assert_eq!(colour([16, 128, 128], 9, fine), [0, 0, 0, 9]);
        }
        // pure red in HD and on a DVD
        for (yuv, fine) in [([63, 240, 102], true), ([81, 240, 90], false)] {
            let [b, g, r, _] = colour(yuv, 255, fine);
            assert!(r > 250 && g < 5 && b < 5, "{r} {g} {b}");
        }
    }
}
