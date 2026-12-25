//! # ultar-ocr - text in pictures
//!
//! Finds the lines of text in a picture and reads them, on the device and without a network.
//! Two models do the work (PP-OCRv5, Apache-2.0, run in `tract`): one marks where text is
//! ([`find`]), one reads a line ([`read`]). Lines are read as they lie on the picture ([`lay`]): a
//! photo taken at an angle, a page on its side or upside down. Arabic lines come out in reading
//! order, their numbers as they are written ([`numbers`]). Where the device has an NPU and the
//! translated models are there, both run on it ([`npu`]).
//!
//! The service `ultar-ocrd` ([`service`]) offers this on the bus as `ocr.read`: a picture file
//! comes in, its lines go out. The models are loaded at the first request and stay loaded;
//! reading runs beside the bus loop, one picture at a time. Nothing of the pictures or their
//! text is stored or logged.
//!
//! ```text
//! let engine = Engine::load(Path::new("/usr/lib/ultar/ocr"))?;
//! for line in engine.recognize(&picture)? { println!("{}", line.text); }
//! ```

#![forbid(unsafe_code)]

pub mod file;
pub mod find;
pub mod gaps;
pub mod ink;
pub mod lay;
pub mod npu;
pub mod numbers;
pub mod picture;
pub mod read;
pub mod service;
pub mod signs;

pub use picture::{Picture, Rect, Strip};
pub use service::OcrService;

use std::path::Path;
use tract_onnx::prelude::TractResult;

/// File of the model that finds the lines.
pub const FIND_MODEL: &str = "find.onnx";
/// File of the model that reads Arabic and Latin lines, and its characters.
pub const READ_MODEL: (&str, &str) = ("read-ar.onnx", "read-ar.txt");
/// File of the model for Latin lines only (optional: better with ß, accents and the like).
pub const LATIN_MODEL: (&str, &str) = ("read-la.onnx", "read-la.txt");

/// One line of text found in a picture.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// The text in reading order.
    pub text: String,
    /// Where each character of it stands: its middle, as a part of the strip's length (0..=1).
    pub places: Vec<f32>,
    /// Where the line is in the picture, and which way it runs.
    pub strip: Strip,
    /// How sure the reading is (0..=1, mean over the characters).
    pub sure: f32,
}

/// The loaded models.
pub struct Engine {
    finder: find::Finder,
    reader: read::Reader,
    latin: Option<read::Reader>,
}

/// Readings less sure than this are left out (noise that looked like text).
pub const MIN_SURE: f32 = 0.5;

/// The Latin model's reading is taken unless it is this much less sure than the other's.
const LATIN_BONUS: f32 = 0.05;
/// So much of a strip's height is always read of a number: a digit is no small letter, it may fill
/// the height.
const DIGITS: f32 = 0.35;
/// So many of the longest lines say whether the page is upside down.
const ASKED: usize = 3;
/// They are read from the other end as well when they are less sure than this ...
const DOUBT: f32 = 0.8;
/// ... and that is taken when it is this much surer.
const CLEARER: f32 = 0.1;

/// A line read: its text in reading order, where its characters stand, and how sure it is.
struct Reading {
    text: String,
    places: Vec<f32>,
    sure: f32,
}

impl Reading {
    /// `marks` as they are read in an Arabic line (one without Arabic letters stays as it is).
    fn ordered(marks: &[read::Mark], sure: f32) -> Reading {
        let (text, places) = read::in_reading_order(marks);
        Reading { text, places, sure }
    }
}

impl Engine {
    /// Loads the models from `dir`.
    pub fn load(dir: &Path) -> TractResult<Engine> {
        let npu = npu::open();
        let npu = npu.as_ref();
        Ok(Engine {
            finder: find::Finder::load(&dir.join(FIND_MODEL), npu)?,
            reader: read::Reader::load(&dir.join(READ_MODEL.0), &dir.join(READ_MODEL.1), npu)?,
            latin: read::Reader::load(&dir.join(LATIN_MODEL.0), &dir.join(LATIN_MODEL.1), npu).ok(),
        })
    }

    /// Whether the models run on the NPU (finding lines; reading follows per width).
    pub fn on_npu(&self) -> bool {
        self.finder.on_npu()
    }

    /// The Arabic line `marks` in `strip` with its numbers as they are read cut out alone, and the
    /// words beside them as they are read without them.
    fn with_numbers(
        &mut self,
        picture: &Picture,
        strip: Strip,
        mut marks: Vec<read::Mark>,
    ) -> TractResult<Vec<read::Mark>> {
        let Some(latin) = self.latin.as_mut() else {
            return Ok(marks);
        };
        numbers::no_letters_in_numbers(&mut marks);
        let mut parts = Vec::new();
        for place in gaps::gaps(&marks, picture, &strip) {
            let place = without_words(&mut self.reader, picture, &strip, &place, &mut parts)?;
            let Some(gap) = gaps::Gap::over(place) else {
                continue;
            };
            let part = strip.part(gap.cut.0, gap.cut.1);
            let part = ink::close(picture, part, DIGITS, f32::INFINITY);
            let read = [latin.read(picture, part)?, self.reader.read(picture, part)?];
            let mut read = read.map(|marks| numbers::placed(marks, gap.cut));
            // between Arabic digits the ink says more than the model
            let signs = |number: &[read::Mark]| signs::told(number, picture, &strip, gap.ink);
            let mut number = numbers::found(&marks, &gap, &read, signs);
            if number.as_ref().is_some_and(|n| n.loose) {
                // a digit was lost, or a sign was taken for one: every digit alone
                read[1] = digit_by_digit(&mut self.reader, picture, &strip, &gap, &read[1])?;
                let again = numbers::found(&marks, &gap, &read, signs).filter(|n| !n.loose);
                number = again.or(number);
            }
            parts.extend(number.or_else(|| numbers::blank(&gap)));
        }
        for words in numbers::beside(&marks, &mut parts) {
            let part = strip.part(words.cut.0, words.cut.1);
            let read = self.reader.read(picture, part)?;
            parts.extend(numbers::surer(&marks, words, read));
        }
        let mut marks = numbers::put(marks, parts);
        numbers::one_alphabet(&mut marks);
        Ok(marks)
    }

    /// Reads the line in `strip`.
    fn read(&mut self, picture: &Picture, strip: Strip) -> TractResult<Reading> {
        let marks = self.reader.read(picture, strip)?;
        let (seen, sure) = (read::seen(&marks), read::sure(&marks));
        if seen.chars().any(read::arabic_letter) || gaps::bare(&marks) {
            let marks = self.with_numbers(picture, strip, marks)?;
            return Ok(Reading::ordered(&marks, sure.max(read::sure(&marks))));
        }
        let Some(latin) = self.latin.as_mut() else {
            return Ok(Reading::ordered(&marks, sure));
        };
        let again = latin.read(picture, strip)?;
        // a line without Arabic letters is taken from the model that knows Latin best
        let as_sure = read::sure(&again);
        if as_sure >= sure - LATIN_BONUS {
            return Ok(Reading::ordered(&again, as_sure));
        }
        Ok(Reading::ordered(&marks, sure))
    }

    /// Whether the page is upside down: its longest lines are read with little certainty, and from
    /// the other end with much more.
    fn upside_down(&mut self, picture: &Picture, read: &[(Strip, Reading)]) -> TractResult<bool> {
        let mut longest: Vec<&(Strip, Reading)> = read.iter().collect();
        longest.sort_by(|a, b| b.0.w.total_cmp(&a.0.w));
        longest.truncate(ASKED);
        let mean = |sum: f32| sum / longest.len().max(1) as f32;
        let sure = mean(longest.iter().map(|(_, r)| r.sure).sum());
        if longest.is_empty() || sure >= DOUBT {
            return Ok(false);
        }
        let mut other = 0.0;
        for (strip, _) in &longest {
            other += self.read(picture, strip.flipped())?.sure;
        }
        Ok(mean(other) > sure + CLEARER)
    }

    /// The lines of text of `picture`, from the top down as the page lies.
    pub fn recognize(&mut self, picture: &Picture) -> TractResult<Vec<Line>> {
        let (strips, mut page) = self.finder.find(picture)?;
        let mut read = Vec::with_capacity(strips.len());
        for strip in strips {
            read.push((strip, self.read(picture, strip)?));
        }
        if self.upside_down(picture, &read)? {
            for (strip, reading) in &mut read {
                *strip = strip.flipped();
                *reading = self.read(picture, *strip)?;
            }
            page += std::f32::consts::PI;
        }
        read.retain(|(_, r)| r.sure >= MIN_SURE && !r.text.trim().is_empty());
        let right = from_the_right(&read);
        let read = lay::in_order(read, page, right, |(strip, _)| *strip);
        let line = |(strip, r): (Strip, Reading)| Line {
            text: r.text,
            places: r.places,
            strip,
            sure: r.sure,
        };
        Ok(read.into_iter().map(line).collect())
    }
}

/// The stretches of `place` in `strip` without the words at its ends, which go to `words`: a short
/// word beside a number is lost with it, so what stands at an end is read alone.
fn without_words<'a>(
    reader: &mut read::Reader,
    picture: &Picture,
    strip: &Strip,
    mut place: &'a [gaps::Gap],
    words: &mut Vec<numbers::Part>,
) -> TractResult<&'a [gaps::Gap]> {
    for from_the_left in [false, true] {
        while let [first, .., last] = place {
            let end = if from_the_left { first } else { last };
            let read = reader.read(picture, strip.part(end.cut.0, end.cut.1))?;
            let Some(word) = numbers::word(end, read) else {
                break;
            };
            words.push(word);
            place = match from_the_left {
                true => &place[1..],
                false => &place[..place.len() - 1],
            };
        }
    }
    Ok(place)
}

/// The digits of the number in `gap` of the line in `strip`, each read alone, or as the whole
/// number was `read` before where that is surer; none: one of them looks like no digit of Arabic.
fn digit_by_digit(
    reader: &mut read::Reader,
    picture: &Picture,
    strip: &Strip,
    gap: &gaps::Gap,
    read: &[read::Mark],
) -> TractResult<Vec<read::Mark>> {
    let mut all = Vec::new();
    for (from, to) in signs::digits(picture, strip, gap) {
        let part = ink::close(picture, strip.part(from, to), DIGITS, f32::INFINITY);
        let alone = reader.read(picture, part)?;
        let here = |m: &&read::Mark| (from..to).contains(&((m.from + m.to) / 2.0));
        let before = read.iter().filter(here);
        // (a zero is a dot: its ink has said that this is none)
        let digits = alone.iter().chain(before.filter(|m| !signs::zero(m)));
        let digits = digits.filter_map(|m| Some((signs::look_alike(&m.text)?, m.sure)));
        let Some((digit, sure)) = digits.max_by(|a, b| a.1.total_cmp(&b.1)) else {
            return Ok(Vec::new());
        };
        all.push(read::Mark {
            text: digit.to_owned(),
            sure,
            from,
            to,
        });
    }
    Ok(all)
}

/// Whether the page is written from the right: more of its lines Arabic than Latin.
fn from_the_right(read: &[(Strip, Reading)]) -> bool {
    let side = |(_, r): &(Strip, Reading)| match r.text.chars().any(read::arabic_letter) {
        true => Some(1i32),
        false => r.text.chars().any(char::is_alphabetic).then_some(-1),
    };
    read.iter().filter_map(side).sum::<i32>() > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_belongs_to_the_side_most_of_its_lines_begin_on() {
        let strip = Strip::upright(Rect {
            x: 0.0,
            y: 0.0,
            w: 9.0,
            h: 1.0,
        });
        let page = |lines: &[&str]| -> Vec<(Strip, Reading)> {
            let read = |text: &&str| Reading {
                text: (*text).to_owned(),
                places: Vec::new(),
                sure: 0.9,
            };
            lines.iter().map(|text| (strip, read(text))).collect()
        };
        assert!(from_the_right(&page(&[
            "\u{627}\u{644}\u{627}\u{633}\u{645}",
            "19,90"
        ])));
        assert!(!from_the_right(&page(&["Name", "19,90"])));
        assert!(!from_the_right(&page(&["\u{634}\u{627}\u{64a}", "Tea"])));
    }
}
