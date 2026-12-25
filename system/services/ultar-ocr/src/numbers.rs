//! The numbers of an Arabic line.
//!
//! The model that reads Arabic knows the words well and the numbers badly: "2.0" between Arabic
//! words comes out as one Arabic digit or not at all, because the whole line runs one way and the
//! number the other. Cut out alone the same number is read without a doubt, by this model and by
//! the one for Latin. So every place with ink that belongs to no letter ([`crate::gaps`]) is cut
//! out and read by both, and what they are surest of takes the place of what the line gave there
//! ([`found`]). The words suffer from a number as well: their letters next to it are lost. So they
//! are read once more without it ([`beside`]). (Counted on 300 lines: `tools/ocr-e2e`.)

use crate::gaps::{is, single, sure_letter, Gap, LETTER};
use crate::read::{self, Mark};
use crate::signs::look_alike;
use std::ops::Range;

/// The comma of Arabic, and the sign of the decimals between Arabic digits.
const COMMA: &str = "\u{60c}";
const DECIMALS: &str = "\u{66b}";
/// Signs a number may hold, beside its digits: those of ASCII, the euro, the Arabic signs of the
/// decimals, the thousands and the percentage, the Arabic comma.
const SIGNS: &str = ".,:/%+-$\u{20ac}\u{66b}\u{66c}\u{66a}\u{60c}";
/// Signs of the sentence that may stand beside a number (the last two: comma and semicolon of
/// Arabic).
const STOPS: &str = ".,:\u{60c}\u{61b}";

/// How well something was read: every character counts, so that one that saw a digit less does not
/// win, and a sure one counts much more than a guess (the Latin model guesses at Arabic digits).
fn weight<'a>(marks: impl IntoIterator<Item = &'a Mark>) -> f32 {
    let said = marks.into_iter().filter(|m| m.text != " ");
    said.map(|m| m.sure * m.sure).sum()
}

/// `marks` without the blanks at both ends.
fn without_blanks(marks: &[Mark]) -> &[Mark] {
    let written = |m: &Mark| m.text != " ";
    let (Some(first), Some(last)) = (
        marks.iter().position(written),
        marks.iter().rposition(written),
    ) else {
        return &[];
    };
    &marks[first..=last]
}

/// The number in a reading: the longest run of digits and signs with the blanks between them.
/// Empty: there is no digit in it.
fn number(marks: &[Mark]) -> &[Mark] {
    let part = |m: &Mark| is(m, |c| c == ' ' || read::digit(c) || SIGNS.contains(c));
    let runs = marks.chunk_by(|a, b| part(a) == part(b));
    let runs = runs.filter(|run| run.iter().any(|m| is(m, read::digit)));
    let best = runs.max_by(|a, b| weight(*a).total_cmp(&weight(*b)));
    without_blanks(best.unwrap_or_default())
}

/// `marks` of a part of the line that was read alone, with their places on the whole line.
pub fn placed(marks: Vec<Mark>, part: (f32, f32)) -> Vec<Mark> {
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

/// A part of a line that was read alone.
#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    /// The marks the line gave there.
    pub marks: Range<usize>,
    /// Where it was cut out: from, to, as parts of the line's length.
    pub cut: (f32, f32),
    /// What takes their place.
    pub read: Vec<Mark>,
    /// Digits of Arabic that do not fit their ink: one was lost, or is none.
    pub loose: bool,
}

/// The number in `gap` of `line` as one of `readings` (of what was cut out there: by the model for
/// Latin, by the one for Arabic) or the line itself gives it, whichever is surest; `None`: letters
/// or nothing. With the digits of Arabic it is the first that fits its ink: `signs` puts what
/// stands between them in its place ([`crate::signs`]).
pub fn found(
    line: &[Mark],
    gap: &Gap,
    readings: &[Vec<Mark>; 2],
    signs: impl Fn(&[Mark]) -> Option<Vec<Mark>>,
) -> Option<Part> {
    let [latin, arabic] = readings;
    let mine = &line[gap.marks.clone()];
    let best = surest([number(latin), number(arabic), number(mine)]);
    let part = |read, loose| Part {
        marks: gap.marks.clone(),
        cut: gap.cut,
        read,
        loose,
    };
    if best.is_empty() && !line.iter().any(|m| is(m, |c| c.is_ascii_digit())) {
        let mut read = [arabic, latin].into_iter().filter_map(|r| looks_like_a_number(r));
        let told = read.find_map(|r| signs(&r))?;
        return Some(part(set(told, mine, gap), false));
    }
    let letters = |r: &[Mark]| weight(r.iter().filter(|m| sure_letter(m)));
    if best.is_empty() || weight(best) <= letters(latin).max(letters(arabic)) {
        return None;
    }
    let of_arabic = |r: &&[Mark]| script(r) > 0.0;
    if of_arabic(&best) {
        let mut read = [number(arabic), number(mine)].into_iter().filter(of_arabic);
        let told = read.find_map(signs);
        let loose = told.is_none();
        let best = told.unwrap_or_else(|| best.iter().map(of_arabic_too).collect());
        return Some(part(set(best, mine, gap), loose));
    }
    let own = best == number(mine);
    let read = if own { mine.to_vec() } else { set(best.to_vec(), mine, gap) };
    Some(part(read, false))
}

/// `gap` as it was `read` alone, when that is a word: letters and nothing else. A single one is
/// none (the one of Arabic is an alef to the model).
pub fn word(gap: &Gap, read: Vec<Mark>) -> Option<Part> {
    let read = placed(read, gap.cut);
    let read = without_blanks(&read);
    let word = read.len() > 1 && read.iter().all(sure_letter);
    let blank = |blank: Option<bool>, at: f32| (blank == Some(true)).then(|| space(at));
    let (before, behind) = (blank(gap.blank.0, gap.ink.0), blank(gap.blank.1, gap.ink.1));
    word.then(|| Part {
        marks: gap.marks.clone(),
        cut: gap.cut,
        read: before.into_iter().chain(read.to_vec()).chain(behind).collect(),
        loose: false,
    })
}

/// The blank `gap` is, where nothing was read in it and the line gave nothing either: the words
/// beside it are not one.
pub fn blank(gap: &Gap) -> Option<Part> {
    let nothing = gap.marks.is_empty() && gap.blank == (Some(true), Some(true));
    nothing.then(|| Part {
        marks: gap.marks.clone(),
        cut: gap.cut,
        read: vec![space(gap.ink.0)],
        loose: false,
    })
}

/// A blank that stands `at` this place.
fn space(at: f32) -> Mark {
    Mark {
        text: " ".to_owned(),
        sure: LETTER,
        from: at,
        to: at,
    }
}

/// `m` beside digits of Arabic: a digit of ASCII there is the one of Arabic that looks like it.
fn of_arabic_too(m: &Mark) -> Mark {
    let ascii = is(m, |c| c.is_ascii_digit());
    let text = look_alike(&m.text).filter(|_| ascii).unwrap_or(&m.text);
    Mark {
        text: text.to_owned(),
        ..m.clone()
    }
}

/// `read` as digits of Arabic, when the model took them all for signs and letters of Latin: "V%" is
/// seven percent. Only with a seven or an eight in it: a stroke or a ring alone may be anything.
fn looks_like_a_number(read: &[Mark]) -> Option<Vec<Mark>> {
    let distinct = |c: char| "Vv^\u{2206}\u{394}\u{39b}".contains(c);
    let sign = |c: char| SIGNS.contains(c) || " \u{2022}\u{b7}".contains(c);
    let digit = |m: &Mark| match look_alike(&m.text) {
        Some(digit) => Some(Mark {
            text: digit.to_owned(),
            ..m.clone()
        }),
        None => is(m, sign).then(|| m.clone()),
    };
    let digits: Option<Vec<Mark>> = read.iter().map(digit).collect();
    digits.filter(|_| read.iter().any(|m| is(m, distinct)))
}

/// The number `best` as it is written into `gap`, where the line gave `mine`: with the stops
/// beside it, and with a blank to the words beside it.
fn set(mut best: Vec<Mark>, mine: &[Mark], gap: &Gap) -> Vec<Mark> {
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
    let (from, to) = gap.ink;
    let edge = |part: f32| from + (to - from) * part;
    let before = or(stops(&|m| m.to < edge(0.1)), first);
    let behind = or(stops(&|m| m.from > edge(0.9)), last);
    decimal_signs(&mut best);
    let mut set: Vec<Mark> = before.into_iter().chain(best).collect();
    // (what stands behind it here is read before it: "word: 15")
    if let Some(stop) = behind.first() {
        set.push(space(stop.from));
    }
    set.extend(behind);
    // a number stands apart from the word beside it, a sign where there is a blank
    let digit = |m: Option<&Mark>| m.is_some_and(|m| is(m, read::digit));
    if gap.blank.0.is_some_and(|b| b || digit(set.first())) {
        set.insert(0, space(from));
    }
    if gap.blank.1.is_some_and(|b| b || digit(set.last())) {
        set.push(space(to));
    }
    set
}

/// The words of `line` before, between and behind its `numbers`, to be read alone.
pub fn beside(line: &[Mark], numbers: &mut [Part]) -> Vec<Part> {
    numbers.sort_by(from_the_left);
    let mut words = Vec::new();
    let (mut mark, mut from) = (0, 0.0);
    let end = (!numbers.is_empty()).then_some((line.len()..line.len(), (1.0, 1.0)));
    let numbers = numbers.iter().map(|n| (n.marks.clone(), n.cut));
    for (number, cut) in numbers.chain(end) {
        let marks = mark..number.start;
        if line[marks.clone()].iter().any(sure_letter) {
            words.push(Part {
                marks,
                cut: (from, cut.0),
                read: Vec::new(),
                loose: false,
            });
        }
        (mark, from) = (number.end, cut.1);
    }
    words
}

/// `words` of `line` as they were `read` alone; `None`: the line says more.
pub fn surer(line: &[Mark], words: Part, read: Vec<Mark>) -> Option<Part> {
    let read = placed(read, words.cut);
    let read = without_blanks(&read).to_vec();
    let more = weight(&read) > weight(&line[words.marks.clone()]);
    more.then_some(Part { read, ..words })
}

/// The order of parts on the line. (By their place: one the line gave no mark for begins at the
/// same mark as the one behind it.)
fn from_the_left(a: &Part, b: &Part) -> std::cmp::Ordering {
    a.cut.0.total_cmp(&b.cut.0)
}

/// `line` with every one of `parts` in its place.
pub fn put(mut line: Vec<Mark>, mut parts: Vec<Part>) -> Vec<Mark> {
    // from the right: what is put in does not move the marks before it
    parts.sort_by(|a, b| from_the_left(b, a));
    for part in parts {
        line.splice(part.marks, part.read);
    }
    line.dedup_by(|b, a| a.text == " " && b.text == " ");
    without_blanks(&line).to_vec()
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

/// Between two digits of Arabic stand no letters: a reh is the sign of their decimals (the same
/// stroke, smaller), a heh the round five, an alef the one.
pub fn no_letters_in_numbers(marks: &mut [Mark]) {
    let digit = |m: Option<&Mark>| {
        m.is_some_and(|m| is(m, |c| read::digit(c) && !c.is_ascii()))
    };
    let sign = |m: &Mark| match m.text.as_str() {
        "\u{631}" => Some(DECIMALS),
        "\u{647}" => Some("\u{665}"),
        "\u{627}" => Some("\u{661}"),
        _ => None,
    };
    let mut start = 0;
    while start < marks.len() {
        let run = marks[start..].iter().take_while(|m| sign(m).is_some()).count();
        let end = start + run;
        if start > 0 && digit(marks.get(start - 1)) && digit(marks.get(end)) {
            for m in &mut marks[start..end] {
                m.text = sign(m).unwrap_or_default().to_owned();
            }
        }
        start = end + 1;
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
    use crate::gaps::between;
    use crate::gaps::tests::{line, one, INK};

    fn text(marks: &[Mark]) -> String {
        read::reading_order(&read::seen(marks))
    }

    /// `readings` of what was cut out of `gap`, with their places on the line.
    fn on(gap: &Gap, readings: [Vec<Mark>; 2]) -> [Vec<Mark>; 2] {
        readings.map(|marks| placed(marks, gap.cut))
    }

    /// `line` with the number of `gap`, if there is one.
    fn with(line: &[Mark], gap: &Gap, readings: [Vec<Mark>; 2]) -> Vec<Mark> {
        let number = found(line, gap, &on(gap, readings), |_| None);
        put(line.to_vec(), number.into_iter().collect())
    }

    #[test]
    fn the_surest_reading_takes_the_place_of_what_the_line_gave() {
        let marks = line(&[("م", 0.97, 0.24), ("٢", 0.4, 0.45), ("ر", 0.99, 0.57)]);
        let gap = &one(between(&marks, &INK, 1000));
        // read alone: by the Latin model, and by the Arabic one that saw a digit less
        let latin = line(&[("2", 1.0, 0.1), (".", 1.0, 0.3), ("0", 1.0, 0.6)]);
        let arabic = line(&[("2", 1.0, 0.1), ("0", 0.9, 0.6)]);
        let read = with(&marks, gap, [latin, arabic]);
        assert_eq!(text(&read), "ر 2.0 م");
        assert!(
            (read[2].from - 0.315).abs() < 0.002,
            "in its place: {read:?}"
        );
        // letters after all, or nothing sure: the line stays
        let word = line(&[("ب", 0.9, 0.2), ("ي", 0.9, 0.6)]);
        let one = line(&[("1", 0.8, 0.2)]);
        assert_eq!(with(&marks, gap, [one, word]), marks);
        // nothing read alone: the number of the line, apart from its words
        let read = with(&marks, gap, [Vec::new(), Vec::new()]);
        assert_eq!(text(&read), "ر ٢ م");
    }

    #[test]
    fn the_arabic_model_says_which_digits_stand_there() {
        let marks = line(&[("م", 0.97, 0.24), ("٥", 0.7, 0.45), ("ر", 0.99, 0.57)]);
        let gap = &one(between(&marks, &INK, 1000));
        // fifteen, taken for a ten by the model for Latin, which is surer
        let latin = line(&[("1", 0.9, 0.1), ("0", 0.95, 0.6)]);
        let arabic = line(&[("١", 0.8, 0.1), ("٥", 0.7, 0.6)]);
        let signs = |m: &[Mark]| {
            assert_eq!(read::seen(m), "١٥", "the signs are looked for in this one first");
            Some(m.to_vec())
        };
        let read = found(&marks, gap, &on(gap, [latin.clone(), arabic]), signs);
        let read = read.unwrap_or_else(|| unreachable!());
        assert!(!read.loose, "it fits its ink");
        let read = read.read;
        assert_eq!(read::seen(&read), " ١٥ ");
        // both read digits of ASCII: a guess of the line does not count
        let ascii = line(&[("1", 0.9, 0.1), ("0", 0.9, 0.6)]);
        let read = with(&marks, gap, [latin, ascii]);
        assert_eq!(text(&read), "ر 10 م");
    }

    /// "الخصم 7 من": beside the number the last letters of the word are lost.
    #[test]
    fn the_words_beside_a_number_are_read_without_it() {
        let marks = line(&[
            ("ن", 0.9, 0.05),
            ("م", 0.9, 0.2),
            (" ", 0.9, 0.27),
            ("7", 0.9, 0.4),
            ("خ", 0.8, 0.7),
            ("ل", 0.9, 0.8),
            ("ا", 0.9, 0.9),
        ]);
        let number = Part {
            marks: 2..4,
            cut: (0.27, 0.53),
            read: line(&[(" ", 0.5, 0.3), ("7", 1.0, 0.4), (" ", 0.5, 0.5)]),
            loose: false,
        };
        assert!(beside(&marks, &mut []).is_empty(), "no number, nothing to do");
        let words = beside(&marks, &mut [number.clone()]);
        let places: Vec<_> = words.iter().map(|w| (w.marks.clone(), w.cut)).collect();
        assert_eq!(places, [(0..2, (0.0, 0.27)), (4..7, (0.53, 1.0))]);
        // alone the word has all its letters; the other one is read no better
        let word = [
            ("م", 0.9, 0.1),
            ("ص", 0.9, 0.3),
            ("خ", 0.9, 0.5),
            ("ل", 0.9, 0.7),
            ("ا", 0.9, 0.9),
            (" ", 0.4, 0.96),
        ];
        let read = [line(&[("ن", 0.8, 0.3)]), line(&word)];
        let words = words.into_iter().zip(read);
        let words = words.filter_map(|(w, read)| surer(&marks, w, read));
        let parts: Vec<Part> = [number].into_iter().chain(words).collect();
        assert_eq!(parts.len(), 2);
        let read = put(marks, parts);
        assert_eq!(text(&read), "الخصم 7 من");
        assert!((read[5].from - 0.577).abs() < 0.001, "in its place: {read:?}");
        // a number the line gave no mark for stands before the word behind it as well
        let marks = line(&[("ن", 0.5, 0.05), ("م", 0.5, 0.2), ("ل", 0.5, 0.8)]);
        let part = |marks: Range<usize>, from: f32, read: &[(&str, f32, f32)]| Part {
            marks,
            cut: (from, 1.0),
            read: line(read),
            loose: false,
        };
        let number = part(2..2, 0.3, &[(" ", 0.5, 0.3), ("7", 1.0, 0.4), (" ", 0.5, 0.5)]);
        let words = part(2..3, 0.6, &[(" ", 0.5, 0.6), ("م", 0.9, 0.7), ("ك", 0.9, 0.8)]);
        assert_eq!(text(&put(marks, vec![number, words])), "كم 7 من");
    }

    /// "من ١٥": the line gave nothing for the short word beside the number.
    #[test]
    fn a_short_word_beside_a_number_is_a_word_when_it_is_read_alone() {
        let marks = line(&[("١", 0.6, 0.1), ("٥", 0.6, 0.3)]);
        let places = between(&marks, &[80..150, 200..280, 700..900], 1000);
        assert_eq!(places.len(), 1, "a bare number is a gap from end to end");
        let [one, five, word_] = &places[0][..] else {
            unreachable!("{places:?}");
        };
        assert_eq!((five.marks.clone(), word_.marks.clone()), (1..2, 2..2));
        // an alef alone is no word, neither is a digit
        assert_eq!(word(one, line(&[("ا", 0.9, 0.4)])), None);
        assert_eq!(word(five, line(&[("ا", 0.9, 0.2), ("٥", 0.9, 0.4)])), None);
        let min = word(word_, line(&[("ن", 0.9, 0.2), ("م", 0.9, 0.6)]));
        let min = min.unwrap_or_else(|| unreachable!());
        let gap = Gap::over(&places[0][..2]).unwrap_or_else(|| unreachable!());
        let read = [Vec::new(), line(&[("١", 0.9, 0.1), ("٥", 0.9, 0.6)])];
        let number = found(&marks, &gap, &on(&gap, read), |_| None);
        let number = number.unwrap_or_else(|| unreachable!());
        assert!(number.loose, "nothing says that it fits its ink");
        // (a seven of ASCII beside a digit of Arabic is its six)
        let read = [Vec::new(), line(&[("7", 0.5, 0.1), ("٥", 0.9, 0.6)])];
        let mixed = found(&marks, &gap, &on(&gap, read), |_| None);
        assert_eq!(mixed.map(|n| read::seen(&n.read)).as_deref(), Some("٦٥ "));
        assert_eq!(text(&put(marks, vec![min, number])), "من ١٥");
    }

    #[test]
    fn a_number_the_model_takes_for_latin_letters_is_one() {
        let marks = line(&[("ن", 0.97, 0.24), ("ر", 0.99, 0.57)]);
        let gap = &one(between(&marks, &INK, 1000));
        let read = |latin: &[(&str, f32, f32)], line_: &[Mark]| {
            let read = on(gap, [line(latin), Vec::new()]);
            let number = found(line_, gap, &read, |m| Some(m.to_vec()))?;
            Some(read::seen(&number.read))
        };
        let seven = [("%", 0.8, 0.1), ("V", 0.9, 0.5)];
        assert_eq!(read(&seven, &marks).as_deref(), Some(" ٪٧ "));
        // (what is in a gap nobody reads parts two words all the same)
        let parted = |gap: &Gap| blank(gap).map(|part| read::seen(&part.read));
        assert_eq!(parted(gap).as_deref(), Some(" "));
        let one_side = Gap { blank: (None, Some(true)), ..gap.clone() };
        assert_eq!(parted(&one_side), None);
        // a stroke or a word is none, and beside digits of ASCII the letter is a letter
        assert_eq!(read(&[("|", 0.9, 0.5)], &marks), None);
        assert_eq!(read(&[("V", 0.9, 0.2), ("A", 0.9, 0.5)], &marks), None);
        let ascii = [marks.clone(), line(&[("5", 0.9, 0.8)])].concat();
        assert_eq!(read(&seven, &ascii), None);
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
        let marks = line(&[(":", 0.9, 0.345), ("غ", 0.99, 0.4)]);
        let latin = |stop: &[(&str, f32, f32)]| {
            let number = [("€", 1.0, 0.0), (" ", 1.0, 0.2), ("1", 1.0, 0.3)];
            let rest = [("9", 1.0, 0.5), (",", 1.0, 0.6), ("9", 1.0, 0.7), ("0", 1.0, 0.8)];
            line(&[&number[..], &rest, stop].concat())
        };
        let arabic = line(&[("9", 1.0, 0.5), ("،", 0.9, 0.6), ("9", 1.0, 0.7)]);
        // the colon stands at the word: it is no part of the gap
        let gap = &one(between(&marks, &[0..30, 60..200, 210..215, 220..600], 600));
        assert_eq!((gap.marks.clone(), gap.blank), (0..0, (None, Some(true))));
        let read = with(&marks, gap, [latin(&[]), arabic.clone()]);
        assert_eq!(text(&read), "غ: 19,90 €");
        // it stands at the number, and was taken for a full stop there: the line knows better
        let gap = &one(between(&marks, &[0..30, 60..200, 203..208, 220..600], 600));
        assert_eq!((gap.marks.clone(), gap.blank), (0..1, (None, Some(true))));
        let read = with(&marks, gap, [latin(&[(".", 0.5, 0.95)]), arabic]);
        assert_eq!(text(&read), "غ : 19,90 €");
        // a reh or an Arabic comma between digits is the sign of the decimals
        let number = [("٣", 1.0, 0.1), ("ر", 0.8, 0.2), ("٥", 1.0, 0.3), ("ر", 0.9, 0.4)];
        let mut number = line(&number);
        no_letters_in_numbers(&mut number);
        assert_eq!(read::seen(&number), "٣٫٥ر");
        let number = [("٩", 1.0, 0.1), ("ر", 0.8, 0.2), ("ه", 0.8, 0.3), ("٣", 1.0, 0.4)];
        let mut number = [line(&number), line(&[("ه", 0.9, 0.5)])].concat();
        no_letters_in_numbers(&mut number);
        assert_eq!(read::seen(&number), "٩٫٥٣ه");
        let mut decimals = line(&[("٣", 1.0, 0.1), ("،", 1.0, 0.2), ("٥", 1.0, 0.3)]);
        decimal_signs(&mut decimals);
        assert_eq!(read::seen(&decimals), "٣٫٥");
    }
}
