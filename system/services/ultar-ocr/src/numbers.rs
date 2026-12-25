//! The numbers of an Arabic line.
//!
//! The model that reads Arabic knows the words well and the numbers badly: "2.0" between Arabic
//! words comes out as one Arabic digit or not at all, because the whole line runs one way and the
//! number the other. Cut out alone the same number is read without a doubt, by this model and by
//! the one for Latin. So the line is looked over for ink that stands between the letters the model
//! was sure of: every such place is cut out, read by both, and what they are surest of takes the
//! place of what the line gave there. (Tried on 60 drawn lines, blurred and shrunk like photos:
//! 28 of 60 numbers right with the line alone, 52 this way; all of them with digits 0 to 9.)

use crate::picture::{Picture, Strip};
use crate::read::{self, arabic_letter, Mark};
use std::ops::Range;

/// A letter less sure than this may be anything.
const LETTER: f32 = 0.5;
/// Steps the ink is looked for in, across the line and along it (steps per height).
const STEPS: usize = 48;
/// A blank of so many steps parts two pieces of ink (it is less than that between two words).
const APART: usize = 3;
/// A piece narrower than this (steps) is a speck.
const SPECK: usize = 4;
/// So much of the blank around the ink is cut out with it (steps).
const MARGIN: usize = 6;
/// A sign this far from a word (steps) has a blank between them.
const BLANK: usize = 6;
/// The comma of Arabic, and the sign of the decimals between Arabic digits.
const COMMA: &str = "\u{60c}";
const DECIMALS: &str = "\u{66b}";
/// Signs a number may hold, beside its digits: those of ASCII, the euro, the Arabic signs of the
/// decimals, the thousands and the percentage, the Arabic comma.
const SIGNS: &str = ".,:/%+-$\u{20ac}\u{66b}\u{66c}\u{66a}\u{60c}";
/// Signs of the sentence that may stand beside a number (the last two: comma and semicolon of
/// Arabic).
const STOPS: &str = ".,:\u{60c}\u{61b}";

fn single(m: &Mark) -> Option<char> {
    let mut chars = m.text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

fn is(m: &Mark, kind: impl Fn(char) -> bool) -> bool {
    single(m).is_some_and(kind)
}

fn sure_letter(m: &Mark) -> bool {
    is(m, arabic_letter) && m.sure >= LETTER
}

/// How well something was read: every character counts, so that one that saw a digit less does not
/// win, and a sure one counts much more than a guess (the Latin model guesses at Arabic digits).
fn weight<'a>(marks: impl IntoIterator<Item = &'a Mark>) -> f32 {
    let said = marks.into_iter().filter(|m| m.text != " ");
    said.map(|m| m.sure * m.sure).sum()
}

/// The number in a reading: the longest run of digits and signs with the blanks between them.
/// Empty: there is no digit in it.
fn number(marks: &[Mark]) -> &[Mark] {
    let part = |m: &Mark| is(m, |c| c == ' ' || read::digit(c) || SIGNS.contains(c));
    let runs = marks.chunk_by(|a, b| part(a) == part(b));
    let runs = runs.filter(|run| run.iter().any(|m| is(m, read::digit)));
    let mut best = runs
        .max_by(|a, b| weight(*a).total_cmp(&weight(*b)))
        .unwrap_or_default();
    while let [first, rest @ ..] = best {
        if first.text != " " {
            break;
        }
        best = rest;
    }
    while let [rest @ .., last] = best {
        if last.text != " " {
            break;
        }
        best = rest;
    }
    best
}

/// Which columns of the strip hold ink: where the picture changes from dark to light on the way
/// across the line.
fn ink(picture: &Picture, strip: &Strip) -> Vec<bool> {
    let step = strip.h / STEPS as f32;
    let columns = (strip.w / step).ceil().max(1.0) as usize;
    let light = |x: usize, y: usize| {
        picture.light(strip.at((x as f32 + 0.5) * step, (y as f32 + 0.5) * step))
    };
    let contrast = |x: usize| {
        let rows = (0..STEPS).step_by(2).map(|y| light(x, y));
        let (low, high) = rows.fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
        high - low
    };
    let all: Vec<f32> = (0..columns).map(contrast).collect();
    let most = all.iter().copied().fold(0.0, f32::max);
    all.iter().map(|c| *c > (most * 0.3).max(30.0)).collect()
}

/// The pieces of ink of a line: from which column to which, parted by blanks.
fn pieces(ink: &[bool]) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for (i, _) in ink.iter().enumerate().filter(|(_, on)| **on) {
        match found.last_mut().filter(|p| i - p.end < APART) {
            Some(piece) => piece.end = i + 1,
            None => found.push(i..i + 1),
        }
    }
    found
}

/// Ink between two letters (or before the first, behind the last one) that is none of theirs.
#[derive(Clone, PartialEq, Debug)]
pub struct Gap {
    /// The marks the line gave there.
    marks: Range<usize>,
    /// The ink, as parts of the line's length.
    from: f32,
    to: f32,
    /// ... and with a margin, as it is cut out.
    pub cut: (f32, f32),
    /// Whether a blank stands before it and behind it.
    blank: (bool, bool),
}

impl Gap {
    /// Where the ink stands: from, to, as parts of the line's length.
    pub fn ink(&self) -> (f32, f32) {
        (self.from, self.to)
    }
}

/// The places of an Arabic line where something stands that the model was not sure of.
pub fn gaps(marks: &[Mark], picture: &Picture, strip: &Strip) -> Vec<Gap> {
    let ink = ink(picture, strip);
    between(marks, &pieces(&ink), ink.len())
}

fn between(marks: &[Mark], pieces: &[Range<usize>], columns: usize) -> Vec<Gap> {
    let n = columns.max(1) as f32;
    // the piece a letter stands on: the one its mark covers most of; beside every piece the mark
    // comes at the end of its letter, seldom before it
    let piece_of = |m: &Mark| {
        let (from, to) = (m.from * n, m.to * n);
        let on = |p: &Range<usize>| (to.min(p.end as f32) - from.max(p.start as f32)).max(0.0);
        let away = |p: &Range<usize>| (p.start as f32 - from).max(from - p.end as f32).max(0.0);
        let near = |(_, a): &(usize, &Range<usize>), (_, b): &(usize, &Range<usize>)| {
            let most = on(b).total_cmp(&on(a));
            most.then(away(a).total_cmp(&away(b)))
        };
        pieces.iter().enumerate().min_by(near).map_or(0, |(i, _)| i)
    };
    let letters: Vec<(usize, usize)> = marks
        .iter()
        .enumerate()
        .filter(|(_, m)| sure_letter(m))
        .map(|(i, m)| (i, piece_of(m)))
        .collect();
    let (Some(first), Some(last)) = (letters.first(), letters.last()) else {
        return Vec::new();
    };
    // the marks between two letters, and the pieces between theirs
    let mut places = vec![(0..first.0, 0..first.1)];
    places.extend(letters.windows(2).map(|w| {
        let (a, b) = (w[0], w[1]);
        (a.0 + 1..b.0, a.1 + 1..b.1)
    }));
    places.push((last.0 + 1..marks.len(), last.1 + 1..pieces.len()));
    let gap = |(marks, inside): (Range<usize>, Range<usize>)| {
        let (a, b) = (
            pieces.get(inside.start)?,
            pieces.get(inside.end.checked_sub(1)?)?,
        );
        if inside.is_empty() || b.end < a.start + SPECK {
            return None;
        }
        let before = inside.start.checked_sub(1).map(|i| pieces[i].end);
        let behind = pieces.get(inside.end).map(|p| p.start);
        // at most half of the blank to the letter beside it
        let left = before.map_or(MARGIN, |e| ((a.start - e) / 2).min(MARGIN));
        let right = behind.map_or(MARGIN, |s| ((s - b.end) / 2).min(MARGIN));
        Some(Gap {
            marks,
            from: a.start as f32 / n,
            to: b.end as f32 / n,
            cut: (
                a.start.saturating_sub(left) as f32 / n,
                (b.end + right).min(columns) as f32 / n,
            ),
            blank: (
                before.is_some_and(|e| a.start - e >= BLANK),
                behind.is_some_and(|s| s - b.end >= BLANK),
            ),
        })
    };
    places.into_iter().filter_map(gap).collect()
}

/// `marks` of a part of the line that was read alone, with their places on the whole line.
fn placed(marks: Vec<Mark>, part: (f32, f32)) -> Vec<Mark> {
    let on = |v: f32| part.0 + v * (part.1 - part.0);
    let place = |m: Mark| Mark {
        from: on(m.from),
        to: on(m.to),
        ..m
    };
    marks.into_iter().map(place).collect()
}

/// Which digits a reading has, by how sure they are: above 0 those of Arabic, below 0 those of
/// ASCII.
fn script(marks: &[Mark]) -> f32 {
    let one = |m: &Mark| {
        let c = single(m).filter(|c| read::digit(*c))?;
        let sign = if c.is_ascii_digit() { -1.0 } else { 1.0 };
        Some(sign * m.sure * m.sure)
    };
    marks.iter().filter_map(one).sum()
}

/// The surest of what a place was read as: by the model for Latin and by the one for Arabic, cut
/// out alone, and in the line. Which digits stand there says the Arabic model, which knows both –
/// the other one takes those of Arabic for its own (a five for a zero) and is sure of it.
fn surest<'a>([latin, arabic, line]: [&'a [Mark]; 3]) -> &'a [Mark] {
    let digits = script(arabic) + script(line);
    let fits = |r: &&[Mark]| digits == 0.0 || script(r) * digits > 0.0;
    let all = [latin, arabic, line].into_iter().filter(fits);
    let best = all.max_by(|a, b| weight(*a).total_cmp(&weight(*b)));
    best.unwrap_or_default()
}

/// The line with the number in `gap` as one of `readings` (of what was cut out there: by the model
/// for Latin, by the one for Arabic) gives it, if that is surer than what the line has. `signs`
/// puts what stands between the digits of Arabic in its place ([`crate::signs`]).
pub fn put(
    line: Vec<Mark>,
    gap: &Gap,
    readings: [Vec<Mark>; 2],
    signs: impl FnOnce(Vec<Mark>) -> Vec<Mark>,
) -> Vec<Mark> {
    let [latin, arabic] = readings.map(|r| placed(r, gap.cut));
    let mine = &line[gap.marks.clone()];
    let best = surest([number(&latin), number(&arabic), number(mine)]);
    // letters there after all, or digits the line gave better
    let letters = |r: &[Mark]| weight(r.iter().filter(|m| sure_letter(m)));
    if best.is_empty() || weight(best) <= letters(&latin).max(letters(&arabic)) {
        return line;
    }
    let mut best = match script(best) > 0.0 {
        true => signs(best.to_vec()),
        false if best == number(mine) => return line,
        false => best.to_vec(),
    };
    let stop = |m: &Mark| is(m, |c| STOPS.contains(c));
    let stops = |there: &dyn Fn(&Mark) -> bool| -> Vec<Mark> {
        let beside = mine.iter().filter(|m| stop(m) && there(m));
        beside.cloned().collect()
    };
    // a full stop or a colon beside the number is that of the line: it knows the script
    let first = best.first().is_some_and(stop).then(|| best.remove(0));
    let last = best.last().is_some_and(stop).then(|| best.pop()).flatten();
    let or = |line: Vec<Mark>, read: Option<Mark>| match line.is_empty() {
        true => read.into_iter().collect(),
        false => line,
    };
    let edge = |part: f32| gap.from + (gap.to - gap.from) * part;
    let before = or(stops(&|m| m.to < edge(0.1)), first);
    let behind = or(stops(&|m| m.from > edge(0.9)), last);
    decimal_signs(&mut best);
    let space = |at: f32| Mark {
        text: " ".to_owned(),
        sure: LETTER,
        from: at,
        to: at,
    };
    let mut put: Vec<Mark> = before.into_iter().chain(best).collect();
    // (what stands behind it here is read before it: "word: 15")
    if let Some(stop) = behind.first() {
        put.push(space(stop.from));
    }
    put.extend(behind);
    // a number stands apart from the word beside it, a sign where there is a blank
    let apart = |m: Option<&Mark>, blank: bool| blank || m.is_some_and(|m| is(m, read::digit));
    let (left, right) = (gap.marks.start > 0, gap.marks.end < line.len());
    if left && apart(put.first(), gap.blank.0) {
        put.insert(0, space(gap.from));
    }
    if right && apart(put.last(), gap.blank.1) {
        put.push(space(gap.to));
    }
    let mut line = line;
    line.splice(gap.marks.clone(), put);
    line
}

/// The digits of a line in one alphabet. Persian has its own code for each, but only its 4, 5 and 6
/// look different: without one of those a line has the digits of Arabic, whichever the model named.
pub fn one_alphabet(marks: &mut [Mark]) {
    const PERSIAN: u32 = 0x6f0;
    const ARABIC: u32 = 0x660;
    let value = |c: char, zero: u32| (c as u32).checked_sub(zero).filter(|v| *v < 10);
    let own = |v: u32| (4..7).contains(&v);
    let named = marks.iter().filter_map(single);
    let (from, to) = match named.filter_map(|c| value(c, PERSIAN)).any(own) {
        true => (ARABIC, PERSIAN),
        false => (PERSIAN, ARABIC),
    };
    for m in marks {
        let other = single(m).and_then(|c| value(c, from)).filter(|v| !own(*v));
        if let Some(c) = other.and_then(|v| char::from_u32(to + v)) {
            m.text = c.to_string();
        }
    }
}

/// An Arabic comma between two digits is the sign of the decimals.
fn decimal_signs(number: &mut [Mark]) {
    for i in 1..number.len().saturating_sub(1) {
        let digit = |m: &Mark| single(m).filter(|c| read::digit(*c));
        let (before, after) = (digit(&number[i - 1]), digit(&number[i + 1]));
        if let (Some(before), Some(_), COMMA) = (before, after, number[i].text.as_str()) {
            let sign = if before.is_ascii_digit() {
                ","
            } else {
                DECIMALS
            };
            number[i].text = sign.to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line as the models see it: characters, how sure they are, where they stand.
    fn line(marks: &[(&str, f32, f32)]) -> Vec<Mark> {
        let mark = |(text, sure, at): &(&str, f32, f32)| Mark {
            text: (*text).to_owned(),
            sure: *sure,
            from: *at,
            to: *at + 0.02,
        };
        marks.iter().map(mark).collect()
    }

    fn text(marks: &[Mark]) -> String {
        read::reading_order(&read::seen(marks))
    }

    /// Ink of a line 1000 columns long: a word, a number, a word.
    const INK: [Range<usize>; 5] = [0..250, 300..340, 350..360, 370..500, 560..1000];

    #[test]
    fn what_stands_between_two_letters_is_cut_out() {
        let marks = line(&[
            ("ن", 0.9, 0.1),
            ("م", 0.97, 0.24),
            (" ", 0.6, 0.26),
            ("٢", 0.4, 0.45),
            ("ر", 0.99, 0.57),
            ("ا", 1.0, 0.95),
        ]);
        let found = between(&marks, &INK, 1000);
        assert_eq!(found.len(), 1, "{found:?}");
        let gap = &found[0];
        assert_eq!((gap.marks.clone(), gap.from, gap.to), (2..4, 0.3, 0.5));
        assert_eq!(gap.cut, (0.294, 0.506));
        assert_eq!(gap.blank, (true, true));
        // a line without letters is no Arabic line
        assert!(between(&line(&[("1", 0.9, 0.5)]), &INK, 1000).is_empty());
        // ink before the first letter belongs to nobody as well
        let end = between(&line(&[("ر", 0.99, 0.57)]), &INK, 1000);
        assert_eq!(end.len(), 1);
        assert_eq!((end[0].from, end[0].to), (0.0, 0.5));
    }

    /// "... 7" at the end of a line: the mark of the letter beside it reaches over the digit.
    #[test]
    fn a_letter_stands_on_the_ink_its_mark_covers_most_of() {
        let letter = Mark {
            text: "ة".into(),
            sure: 0.67,
            from: 0.100,
            to: 0.167,
        };
        let ink = [53..105, 125..200, 215..900];
        let marks = [vec![letter], line(&[("ا", 1.0, 0.8)])].concat();
        let found = between(&marks, &ink, 1000);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].from, found[0].to), (0.053, 0.105));
        assert_eq!(found[0].marks, 0..0);
    }

    #[test]
    fn the_surest_reading_takes_the_place_of_what_the_line_gave() {
        let marks = line(&[("م", 0.97, 0.24), ("٢", 0.4, 0.45), ("ر", 0.99, 0.57)]);
        let gap = &between(&marks, &INK, 1000)[0];
        // read alone: by the Latin model, and by the Arabic one that saw a digit less
        let latin = line(&[("2", 1.0, 0.1), (".", 1.0, 0.3), ("0", 1.0, 0.6)]);
        let arabic = line(&[("2", 1.0, 0.1), ("0", 0.9, 0.6)]);
        let read = put(marks.clone(), gap, [latin, arabic], |m| m);
        assert_eq!(text(&read), "ر 2.0 م");
        assert!(
            (read[2].from - 0.315).abs() < 0.002,
            "in its place: {read:?}"
        );
        // letters after all, or nothing sure: the line stays
        let word = line(&[("ب", 0.9, 0.2), ("ي", 0.9, 0.6)]);
        let one = line(&[("1", 0.8, 0.2)]);
        assert_eq!(put(marks.clone(), gap, [one, word], |m| m), marks);
        // nothing read alone: the number of the line, apart from its words
        let read = put(marks, gap, [Vec::new(), Vec::new()], |m| m);
        assert_eq!(text(&read), "ر ٢ م");
    }

    #[test]
    fn the_arabic_model_says_which_digits_stand_there() {
        let marks = line(&[("م", 0.97, 0.24), ("٥", 0.7, 0.45), ("ر", 0.99, 0.57)]);
        let gap = &between(&marks, &INK, 1000)[0];
        // fifteen, taken for a ten by the model for Latin, which is surer
        let latin = line(&[("1", 0.9, 0.1), ("0", 0.95, 0.6)]);
        let arabic = line(&[("١", 0.8, 0.1), ("٥", 0.7, 0.6)]);
        let signs = |m: Vec<Mark>| {
            assert_eq!(read::seen(&m), "١٥", "the signs are looked for in this one");
            m
        };
        let read = put(marks.clone(), gap, [latin.clone(), arabic], signs);
        assert_eq!(text(&read), "ر ١٥ م");
        // both read digits of ASCII: a guess of the line does not count
        let ascii = line(&[("1", 0.9, 0.1), ("0", 0.9, 0.6)]);
        let read = put(marks, gap, [latin, ascii], |_| unreachable!());
        assert_eq!(text(&read), "ر 10 م");
    }

    #[test]
    fn a_line_has_the_digits_of_one_alphabet() {
        let one = |text: &str| {
            let marks = text.chars().map(|c| (c.to_string(), 0.9, 0.0));
            let marks: Vec<(String, f32, f32)> = marks.collect();
            let marks: Vec<_> = marks.iter().map(|m| (m.0.as_str(), m.1, m.2)).collect();
            let mut marks = line(&marks);
            one_alphabet(&mut marks);
            read::seen(&marks)
        };
        // the code of Persian for what looks alike; the form of its own four stays Persian
        assert_eq!(one("في ۷٨۷١"), "في ٧٨٧١");
        assert_eq!(one("۴٨۷١"), "۴۸۷۱");
        assert_eq!(one("12٣"), "12٣");
    }

    #[test]
    fn signs_stay_where_they_belong() {
        // "المبلغ: 19,90 €" seen from the left: € 19,90 :غ
        let ink = [0..30, 60..200, 210..215, 220..600];
        let marks = line(&[(":", 0.9, 0.345), ("غ", 0.99, 0.4)]);
        let gap = &between(&marks, &ink, 600)[0];
        let read = line(&[
            ("€", 1.0, 0.0),
            (" ", 1.0, 0.2),
            ("1", 1.0, 0.3),
            ("9", 1.0, 0.5),
        ]);
        let mut read = [
            read,
            line(&[("9", 1.0, 0.5), ("،", 0.9, 0.6), ("9", 1.0, 0.7)]),
        ];
        read[0].extend(line(&[
            (",", 1.0, 0.6),
            ("9", 1.0, 0.7),
            ("0", 1.0, 0.8),
            (".", 0.5, 0.95),
        ]));
        let put_in = put(marks, gap, read, |m| m);
        assert_eq!(text(&put_in), "غ: 19,90 €");
        // an Arabic comma between digits is the sign of the decimals
        let mut decimals = line(&[("٣", 1.0, 0.1), ("،", 1.0, 0.2), ("٥", 1.0, 0.3)]);
        decimal_signs(&mut decimals);
        assert_eq!(read::seen(&decimals), "٣٫٥");
    }

    #[test]
    fn ink_is_parted_by_blanks() {
        // a strip 400 x 40: a word up to 120, a number from 160 to 220, a word from 260
        let (w, h) = (400usize, 40usize);
        let dark = |x: usize| x < 120 || (160..220).contains(&x) || x >= 260;
        let rgb = (0..w * h).flat_map(|i| {
            let on = dark(i % w) && (10..30).contains(&(i / w));
            [if on { 20u8 } else { 250 }; 3]
        });
        let picture = Picture::new(w, h, rgb.collect()).unwrap_or_else(|| unreachable!());
        let strip = Strip::upright(crate::Rect {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
        });
        let ink = ink(&picture, &strip);
        assert_eq!(ink.len(), 480);
        let near = |a: usize, b: usize| a.abs_diff(b) <= 1;
        let found = pieces(&ink);
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(
            near(found[1].start, 192) && near(found[1].end, 264),
            "{found:?}"
        );
        let marks = line(&[("م", 0.9, 0.2), ("ر", 0.9, 0.7)]);
        let gap = &gaps(&marks, &picture, &strip)[0];
        assert!((gap.cut.0 - 0.3875).abs() < 0.005 && (gap.cut.1 - 0.5625).abs() < 0.005);
    }
}
