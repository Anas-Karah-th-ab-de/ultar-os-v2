//! What is cut out of an Arabic line and read alone: its numbers, and the words beside them. (Where
//! they stand say [`crate::gaps`]; what of a reading is taken say [`crate::numbers`] and
//! [`crate::signs`].)

use crate::gaps::Gap;
use crate::numbers::{self, Part};
use crate::picture::{Picture, Strip};
use crate::read::{Mark, Reader};
use crate::{digits, gaps, ink, signs};
use tract_onnx::prelude::TractResult;

/// So much of a strip's height is always read of a number: a digit is no small letter, it may fill
/// the height.
const DIGITS: f32 = 0.35;

/// A line that is read in parts.
pub struct Cut<'a> {
    /// The model for Latin, and the one that knows both scripts.
    pub readers: [&'a mut Reader; 2],
    pub picture: &'a Picture,
    pub strip: Strip,
    /// The line as it was read as a whole.
    pub marks: &'a [Mark],
}

impl Cut<'_> {
    /// What stands in the stretches of `place`, between letters of the line.
    pub fn place(&mut self, place: &[Gap]) -> TractResult<Vec<Part>> {
        let mut parts = Vec::new();
        let place = self.without_words(place, &mut parts)?;
        let Some(gap) = Gap::over(place) else {
            return Ok(parts);
        };
        let read = self.gap(&gap)?;
        parts.extend(read.or_else(|| numbers::blank(&gap)));
        Ok(parts)
    }

    /// The stretches of `place` without the words at its ends, which go to `words`: a short word
    /// beside a number is lost with it, so what stands at an end is read alone.
    fn without_words<'b>(
        &mut self,
        mut place: &'b [Gap],
        words: &mut Vec<Part>,
    ) -> TractResult<&'b [Gap]> {
        for from_the_left in [false, true] {
            while let [first, .., last] = place {
                let end = if from_the_left { first } else { last };
                let part = self.strip.part(end.cut.0, end.cut.1);
                let read = self.readers[1].read(self.picture, part)?;
                let Some(word) = numbers::word(end, &numbers::placed(read, end.cut)) else {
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

    /// The number in `gap`, or the word, if it is one.
    fn gap(&mut self, gap: &Gap) -> TractResult<Option<Part>> {
        let (picture, strip) = (self.picture, self.strip);
        let part = ink::close(
            picture,
            strip.part(gap.cut.0, gap.cut.1),
            DIGITS,
            f32::INFINITY,
        );
        let [latin, both] = &mut self.readers;
        let read = [latin.read(picture, part)?, both.read(picture, part)?];
        let read = read.map(|marks| numbers::placed(marks, gap.cut));
        // between Arabic digits the ink says more than the model
        let signs = |number: &[Mark]| signs::told(number, picture, &strip, gap.ink);
        let number = numbers::found(self.marks, gap, &read, signs);
        if number.as_ref().is_some_and(|n| n.loose) {
            // a digit was lost, or a sign was taken for one: every digit alone
            let each = self.digit_by_digit(gap, &read[1])?;
            let told = signs(&each).map(|read| numbers::told(self.marks, gap, read));
            return Ok(told.or(number));
        }
        Ok(number.or_else(|| numbers::word(gap, &read[1])))
    }

    /// The digits of the number in `gap`, each read alone, or as the whole number was `read` before
    /// where that is surer; a letter that stands alone between two numbers is one ("and"). None:
    /// one of them looks like nothing that is known.
    fn digit_by_digit(&mut self, gap: &Gap, read: &[Mark]) -> TractResult<Vec<Mark>> {
        let mut all = Vec::new();
        for (from, to) in signs::digits(self.picture, &self.strip, gap) {
            let part = self.strip.part(from, to);
            let part = ink::close(self.picture, part, DIGITS, f32::INFINITY);
            let alone = self.readers[1].read(self.picture, part)?;
            let here = |m: &&Mark| (from..to).contains(&((m.from + m.to) / 2.0));
            let before = read.iter().filter(here);
            // (a zero is a dot: its ink has said that this is none)
            let marks = alone.iter().chain(before.filter(|m| !digits::zero(m)));
            let known = marks.filter_map(|m| {
                let letter = gaps::sure_letter(m).then_some(m.text.as_str());
                Some((digits::look_alike(&m.text).or(letter)?, m.sure))
            });
            let Some((text, sure)) = known.max_by(|a, b| a.1.total_cmp(&b.1)) else {
                return Ok(Vec::new());
            };
            all.push(Mark {
                text: text.to_owned(),
                sure,
                from,
                to,
            });
        }
        Ok(all)
    }

    /// The words before, between and behind the `numbers`, read once more without them, where that
    /// says more than the line did.
    pub fn words_beside(&mut self, numbers: &mut [Part]) -> TractResult<Vec<Part>> {
        let mut surer = Vec::new();
        for words in numbers::beside(self.marks, numbers) {
            let part = self.strip.part(words.cut.0, words.cut.1);
            let read = self.readers[1].read(self.picture, part)?;
            surer.extend(numbers::surer(self.marks, words, read));
        }
        Ok(surer)
    }
}
