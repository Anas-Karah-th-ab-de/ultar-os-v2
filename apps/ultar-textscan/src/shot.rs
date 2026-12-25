//! A picture's pixels, and the JPEG file of bounded size the service takes.

use crate::port::{Reader, TextError};
use ultar_bus::messages::ocr::{Coding, Read, TextLine, MAX_PICTURE, MAX_SIDE};

/// Longest edge of the picture sent (text stays readable, the file stays small).
pub const SEND_EDGE: u32 = 2400;
/// Qualities tried before the picture is made smaller.
const QUALITIES: [u8; 3] = [85, 70, 55];

/// A picture: red, green, blue for every pixel, row after row.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shot {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
    /// It shows a screen: its text stands level and never upside down.
    pub screen: bool,
}

/// Whether the file `name` is a picture of a screen, as this system and others call them
/// (`Screenshot-3.png`, `Bildschirmfoto vom 24.12.2026.png`).
pub fn is_screenshot(name: &str) -> bool {
    let name = name.to_lowercase();
    // (the last one is Arabic, as files of other systems carry it)
    let arabic = "\u{644}\u{642}\u{637}\u{629} \u{634}\u{627}\u{634}\u{629}";
    let words = ["screenshot", "bildschirmfoto", arabic];
    words.iter().any(|word| name.starts_with(word))
}

impl Shot {
    /// From its pixels.
    pub fn new(w: u32, h: u32, rgb: Vec<u8>) -> Shot {
        Shot {
            w,
            h,
            rgb,
            screen: false,
        }
    }

    /// The same picture, of the file `name` ([`is_screenshot`]).
    pub fn of_file(mut self, name: &str) -> Shot {
        self.screen = is_screenshot(name);
        self
    }

    /// From pixels with their opacity; what shows through is white, like paper.
    pub fn from_rgba(w: u32, h: u32, rgba: &[u8]) -> Shot {
        let on_paper = |p: &[u8]| {
            let a = u32::from(p[3]);
            [p[0], p[1], p[2]].map(|c| ((u32::from(c) * a + 255 * (255 - a)) / 255) as u8)
        };
        Shot::new(w, h, rgba.chunks_exact(4).flat_map(on_paper).collect())
    }

    /// Whether there is nothing on it: every pixel (nearly) the same.
    pub fn blank(&self) -> bool {
        const SAME: u8 = 12;
        let Some(first) = self.rgb.get(..3) else {
            return true;
        };
        let like_first = |p: &[u8]| p.iter().zip(first).all(|(a, b)| a.abs_diff(*b) <= SAME);
        self.rgb.chunks_exact(3).all(like_first)
    }

    /// The picture at most `edge` pixels long: every new pixel is the mean of those it stands for.
    fn smaller(&self, edge: u32) -> Shot {
        let longest = self.w.max(self.h);
        if longest <= edge || longest == 0 {
            return self.clone();
        }
        let to = |v: u32| ((u64::from(v) * u64::from(edge) / u64::from(longest)) as u32).max(1);
        let (w, h) = (to(self.w), to(self.h));
        let span = |i: u32, of: u32, from: u32| {
            let at = |i: u32| (u64::from(i) * u64::from(from) / u64::from(of)) as usize;
            at(i)..at(i + 1).max(at(i) + 1)
        };
        let row = self.w as usize * 3;
        let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
        for y in 0..h {
            let rows = span(y, h, self.h);
            for x in 0..w {
                let columns = span(x, w, self.w);
                let (mut sum, mut n) = ([0u32; 3], 0u32);
                for line in rows.clone() {
                    let part = &self.rgb[line * row..(line + 1) * row];
                    for p in part[columns.start * 3..columns.end * 3].chunks_exact(3) {
                        sum = [0, 1, 2].map(|k| sum[k] + u32::from(p[k]));
                        n += 1;
                    }
                }
                rgb.extend(sum.map(|v| (v / n.max(1)) as u8));
            }
        }
        Shot::new(w, h, rgb)
    }

    fn jpeg(&self, quality: u8) -> Option<Vec<u8>> {
        let (w, h) = (u16::try_from(self.w).ok()?, u16::try_from(self.h).ok()?);
        let mut file = Vec::new();
        let encoder = jpeg_encoder::Encoder::new(&mut file, quality);
        let done = encoder.encode(&self.rgb, w, h, jpeg_encoder::ColorType::Rgb);
        done.ok().map(|()| file)
    }

    /// The picture as the file the service takes, and how many pixels of the picture one of it
    /// stands for. `None`: it cannot be made small enough.
    pub fn prepare(&self) -> Option<(Vec<u8>, f32)> {
        let longest = self.w.max(self.h);
        let mut edge = longest.min(SEND_EDGE).min(MAX_SIDE);
        for _ in 0..6 {
            let small = self.smaller(edge);
            let files = QUALITIES.iter().filter_map(|q| small.jpeg(*q));
            if let Some(file) = files.into_iter().find(|f| f.len() <= MAX_PICTURE) {
                return Some((file, longest as f32 / small.w.max(small.h) as f32));
            }
            edge = (edge * 3 / 4).max(64);
        }
        None
    }

    /// The lines of text on the picture, their places in its own pixels. Waits for the service.
    pub fn read(&self, reader: &Reader) -> Result<Vec<TextLine>, TextError> {
        let (data, per) = self.prepare().ok_or(TextError::Failed)?;
        let ask = Read {
            coding: Coding::Jpeg,
            data,
            screen: self.screen,
        };
        let lines = reader(ask)?.into_iter();
        let said = lines.filter(|l| !l.text.trim().is_empty());
        Ok(said.map(|l| l.scaled(per)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: u32, h: u32) -> Shot {
        let mut seed = 7u32;
        let next = |_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        Shot::new(w, h, (0..w as usize * h as usize * 3).map(next).collect())
    }

    #[test]
    fn a_small_picture_goes_as_it_is_and_a_large_one_smaller() {
        let plain = Shot::from_rgba(40, 20, &[255u8, 255, 255, 255].repeat(800));
        assert_eq!(plain.prepare().map(|(_, per)| per), Some(1.0));
        assert!(plain.blank());
        // noise packs badly: the worst case for the size
        let large = noise(5000, 3000);
        let Some((file, per)) = large.prepare() else {
            panic!("it can be sent");
        };
        assert!(file.len() <= MAX_PICTURE, "{} bytes", file.len());
        assert!(per >= 5000.0 / 2400.0, "{per}");
        assert!(!large.blank());
    }

    #[test]
    fn places_come_back_in_the_pictures_own_pixels() {
        let line = TextLine {
            text: "مرحبا".into(),
            x: 10,
            y: 20,
            w: 100,
            h: 30,
            ..TextLine::default()
        };
        let empty = TextLine {
            text: "  ".into(),
            ..line.clone()
        };
        let given = vec![line, empty];
        let picture = Shot::new(4800, 100, vec![200; 4800 * 100 * 3]);
        let read = picture.read(&move |_| Ok(given.clone()));
        let Ok(lines) = read else {
            panic!("read");
        };
        assert_eq!(lines.len(), 1, "a line without text is none");
        assert_eq!((lines[0].x, lines[0].h), (20, 60));
        assert_eq!(
            picture.read(&|_| Err(TextError::Busy)),
            Err(TextError::Busy)
        );
    }

    #[test]
    fn what_shows_through_is_paper() {
        let shot = Shot::from_rgba(2, 1, &[0, 0, 0, 0, 10, 20, 30, 255]);
        assert_eq!(shot.rgb, [255, 255, 255, 10, 20, 30]);
        // two by two pixels become their mean
        let rgb = vec![0, 0, 0, 100, 100, 100, 100, 100, 100, 200, 200, 200];
        let four = Shot::new(2, 2, rgb);
        assert_eq!(four.smaller(1).rgb, [100, 100, 100]);
    }
    #[test]
    fn the_service_is_told_that_a_picture_shows_a_screen() {
        for (name, screen) in [
            ("Screenshot-1.png", true),
            ("Bildschirmfoto vom 24.12.2026.png", true),
            ("لقطة شاشة ٣.png", true),
            ("IMG_2041.jpg", false),
            ("Rechnung (Screenshot).png", false),
            ("", false),
        ] {
            let shot = Shot::from_rgba(4, 4, &[255; 64]).of_file(name);
            let told = shot.read(&move |ask| {
                assert_eq!(ask.screen, screen, "{name}");
                Ok(Vec::new())
            });
            assert_eq!(told, Ok(Vec::new()));
        }
    }
}
