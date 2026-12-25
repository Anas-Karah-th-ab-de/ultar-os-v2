//! The numbers of an Arabic line.
//!
//! The model that reads Arabic knows the words well and the numbers badly: "2.0" between Arabic
//! words comes out as one Arabic digit or not at all, and leaves a hole where it stood. The model
//! for Latin reads just those. So a line with Arabic letters is read by both, their characters are
//! laid over each other by their places, and in every hole between the letters the number counts
//! that was read best: what the Arabic model said there (its own digits ٠ to ٩ are read well), what
//! the Latin one did, or – where neither is sure – what both say to the number cut out alone.

use crate::picture::{Picture, Strip};
use crate::read::{self, arabic_letter, Mark};

/// A letter less sure than this does not end a hole.
const LETTER: f32 = 0.5;
/// Shortest hole looked into where nothing was read, in heights: a digit and its spaces.
const EMPTY: f32 = 0.75;
/// ... and where a digit was read.
const TAKEN: f32 = 0.3;
/// Characters read less surely than this on average are read once more, cut out alone.
const SURE: f32 = 0.85;
/// A blank this long (in heights) stands between a word and a number.
const BLANK: f32 = 0.12;
/// Two characters named further apart than this (in heights) have a blank between them.
const ROOM: f32 = 0.6;
/// Steps the ink is looked for in, across the line and along it (steps per height).
const STEPS: usize = 48;

/// A part of the line, 0..=1 of its length, without letters.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hole {
    /// Where the letter before it ends.
    pub from: f32,
    /// Where the letter after it begins.
    pub to: f32,
}

fn single(m: &Mark) -> Option<char> {
    let mut chars = m.text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

/// Whether `m` is a digit, of either script.
pub fn digit(m: &Mark) -> bool {
    single(m).is_some_and(read::digit)
}

fn letter(m: &Mark) -> bool {
    single(m).is_some_and(arabic_letter)
}

fn middle(m: &Mark) -> f32 {
    (m.from + m.to) / 2.0
}

impl Hole {
    fn holds(&self, m: &Mark) -> bool {
        (self.from..=self.to).contains(&middle(m))
    }

    /// The number `marks` show in the hole: from its first digit to its last, with the sign that
    /// belongs to it.
    pub fn number(&self, marks: &[Mark]) -> Vec<Mark> {
        let inside: Vec<&Mark> = marks.iter().filter(|m| self.holds(m)).collect();
        let (first, last) = (
            inside.iter().position(|m| digit(m)),
            inside.iter().rposition(|m| digit(m)),
        );
        let (Some(mut first), Some(mut last)) = (first, last) else {
            return Vec::new();
        };
        let sign = |i: usize, signs: &str| {
            let c = inside.get(i).and_then(|m| single(m));
            c.is_some_and(|c| signs.contains(c))
        };
        if sign(last + 1, "%٪€$") {
            last += 1;
        }
        if first > 0 && sign(first - 1, "%٪€$+-") {
            first -= 1;
        }
        inside[first..=last].iter().map(|m| (*m).clone()).collect()
    }
}

/// How well a number was read: every character counts with how sure it is, so that the longer of
/// two readings wins and one that saw a digit less does not.
pub fn weight(number: &[Mark]) -> f32 {
    let said = number.iter().filter(|m| m.text != " ");
    said.map(|m| m.sure).sum()
}

/// Whether a number should be read once more, cut out alone.
pub fn unsure(number: &[Mark]) -> bool {
    let n = number.iter().filter(|m| m.text != " ").count();
    n == 0 || weight(number) < SURE * n as f32
}

/// The holes of an Arabic line that are wide enough for a number; `length`: that of the line in
/// heights.
pub fn holes(marks: &[Mark], length: f32) -> Vec<Hole> {
    let letters: Vec<&Mark> = marks
        .iter()
        .filter(|m| letter(m) && m.sure >= LETTER)
        .collect();
    let Some((first, last)) = letters.first().zip(letters.last()) else {
        return Vec::new();
    };
    let mut found = vec![Hole {
        from: 0.0,
        to: first.from,
    }];
    found.extend(letters.windows(2).map(|w| Hole {
        from: w[0].to,
        to: w[1].from,
    }));
    found.push(Hole {
        from: last.to,
        to: 1.0,
    });
    let wide = |h: &Hole| {
        let least = match h.number(marks).is_empty() {
            true => EMPTY,
            false => TAKEN,
        };
        (h.to - h.from) * length >= least
    };
    found.retain(wide);
    found
}

/// Which columns of the strip hold ink: where the picture changes from dark to light on the way
/// across the line.
fn ink(picture: &Picture, strip: &Strip) -> Vec<bool> {
    let step = strip.h / STEPS as f32;
    let columns = (strip.w / step).ceil().max(1.0) as usize;
    let light = |x: usize, y: usize| {
        let (px, py) = strip.at((x as f32 + 0.5) * step, (y as f32 + 0.5) * step);
        let [r, g, b] = picture.sample(px - 0.5, py - 0.5);
        0.3 * r + 0.6 * g + 0.1 * b
    };
    let contrast = |x: usize| {
        let (low, high) = (0..STEPS)
            .step_by(2)
            .fold((f32::MAX, f32::MIN), |(l, h), y| {
                let v = light(x, y);
                (l.min(v), h.max(v))
            });
        high - low
    };
    let all: Vec<f32> = (0..columns).map(contrast).collect();
    let most = all.iter().copied().fold(0.0, f32::max);
    all.iter().map(|c| *c > (most * 0.3).max(30.0)).collect()
}

/// The number that stands in `hole` cut out of the line: the part of the strip between the outer
/// blanks of the hole. `None`: there is no ink in it.
pub fn cut(picture: &Picture, strip: &Strip, hole: Hole) -> Option<Hole> {
    let ink = ink(picture, strip);
    let n = ink.len() as f32;
    let (a, b) = (
        (hole.from * n) as usize,
        ((hole.to * n) as usize).min(ink.len()),
    );
    let blank = (BLANK * STEPS as f32) as usize;
    // the blanks inside the hole; at the ends of the line any blank is one
    let mut blanks: Vec<(usize, usize)> = Vec::new();
    let mut at = a;
    while at < b {
        let end = (at..b).find(|i| ink[*i] != ink[at]).unwrap_or(b);
        if !ink[at] && (end - at >= blank || at == 0 || end == ink.len()) {
            blanks.push((at, end));
        }
        at = end;
    }
    // what touches a letter belongs to it: only behind the first blank and before the last one
    let edge = |blank: Option<&(usize, usize)>, end: usize| {
        blank.is_some_and(|b| b.0 == end || b.1 == end)
    };
    let from = match hole.from > 0.0 || edge(blanks.first(), 0) {
        true => blanks.first()?.1,
        false => a,
    };
    let to = match hole.to < 1.0 || edge(blanks.last(), ink.len()) {
        true => blanks.last()?.0,
        false => b,
    };
    if to < from + blank {
        return None;
    }
    Some(Hole {
        from: (from.saturating_sub(blank)) as f32 / n,
        to: ((to + blank) as f32 / n).min(1.0),
    })
}

/// `marks` of a part of the line that was read alone, with their places on the whole line.
pub fn placed(marks: Vec<Mark>, part: Hole) -> Vec<Mark> {
    let on = |v: f32| part.from + v * (part.to - part.from);
    let place = |m: Mark| Mark {
        from: on(m.from),
        to: on(m.to),
        ..m
    };
    marks.into_iter().map(place).collect()
}

/// The line (`length` heights long) with `number` in `hole`, apart from the words beside it. What
/// else stood there (a colon after the word before) stays.
pub fn put(marks: Vec<Mark>, hole: Hole, number: Vec<Mark>, length: f32) -> Vec<Mark> {
    let (Some(first), Some(last)) = (number.first(), number.last()) else {
        return marks;
    };
    let (from, to) = (first.from, last.to);
    let word = |m: &Mark| letter(m) && m.sure >= LETTER;
    let stays =
        |m: &Mark| !hole.holds(m) || word(m) || !digit(m) && !(from..=to).contains(&middle(m));
    let mut line: Vec<Mark> = marks.into_iter().filter(stays).collect();
    let at = line.iter().filter(|m| middle(m) < from).count();
    let space = |at: f32| Mark {
        text: " ".to_owned(),
        sure: LETTER,
        from: at,
        to: at,
    };
    // apart from a word always, from a sign where it stands apart
    let apart = |m: &Mark, gap: f32| word(m) || m.text != " " && gap * length >= ROOM;
    let mut put = number;
    if at > 0 && apart(&line[at - 1], from - line[at - 1].to) {
        put.insert(0, space(from));
    }
    if line.get(at).is_some_and(|m| apart(m, m.from - to)) {
        put.push(space(to));
    }
    line.splice(at..at, put);
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(text: &str, sure: f32, at: f32) -> Mark {
        Mark {
            text: text.to_owned(),
            sure,
            from: at,
            to: at + 0.02,
        }
    }

    /// A line as the models see it: characters, how sure they are, where they stand.
    fn line(marks: &[(&str, f32, f32)]) -> Vec<Mark> {
        marks.iter().map(|(t, s, at)| mark(t, *s, *at)).collect()
    }

    fn text(marks: &[Mark]) -> String {
        read::reading_order(&read::seen(marks))
    }

    #[test]
    fn a_number_the_arabic_model_did_not_see_comes_from_the_latin_one() {
        // what the models gave for a line with 2.0 between two words
        let arabic = line(&[("م", 0.97, 0.4), ("ر", 0.99, 0.68), ("ا", 1.0, 0.7)]);
        let latin = line(&[
            (" ", 0.6, 0.45),
            ("2", 0.66, 0.49),
            (".", 0.94, 0.51),
            ("0", 0.93, 0.57),
        ]);
        let found = holes(&arabic, 12.0);
        // before the first letter there is room as well
        assert_eq!(found.len(), 3);
        let number = found[1].number(&latin);
        assert_eq!(read::seen(&number), "2.0");
        assert!(weight(&number) > weight(&found[1].number(&arabic)));
        assert_eq!(text(&put(arabic, found[1], number, 12.0)), "ار 2.0 م");
    }

    #[test]
    fn arabic_digits_stay_and_signs_belong_to_their_number() {
        let arabic = line(&[
            ("م", 0.9, 0.1),
            (" ", 0.9, 0.2),
            ("٪", 0.8, 0.3),
            ("١", 0.8, 0.35),
            ("٥", 0.9, 0.4),
            (":", 0.9, 0.55),
            ("ر", 0.99, 0.6),
        ]);
        let hole = holes(&arabic, 10.0)[1];
        let own = hole.number(&arabic);
        assert_eq!(read::seen(&own), "٪١٥");
        assert!(unsure(&own) == (weight(&own) < 0.85 * 3.0));
        // put back it is the same line, the colon still behind the word
        assert_eq!(
            text(&put(arabic.clone(), hole, own.clone(), 10.0)),
            "ر: ١٥٪ م"
        );
        assert_eq!(put(arabic.clone(), hole, Vec::new(), 10.0), arabic);
        // in a short line the same places are close together: no blank before the colon
        assert_eq!(text(&put(arabic, hole, own, 3.0)), "ر:١٥٪ م");
        // a line without letters has no holes: it is no Arabic line
        assert!(holes(&line(&[("1", 0.9, 0.5)]), 10.0).is_empty());
    }

    #[test]
    fn a_number_is_cut_out_between_the_blanks() {
        // a strip 400 x 40: ink of a word up to 120, a number from 160 to 220, a word from 260
        let (w, h) = (400usize, 40usize);
        let dark = |x: usize| x < 120 || (160..220).contains(&x) || x >= 260;
        let rgb = (0..w * h).flat_map(|i| {
            let on = dark(i % w) && (10..30).contains(&(i / w)) && i % 3 != 0;
            [if on { 20u8 } else { 250 }; 3]
        });
        let picture = Picture::new(w, h, rgb.collect()).unwrap_or_else(|| unreachable!());
        let strip = Strip::upright(crate::Rect {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
        });
        let hole = |from, to| Hole { from, to };
        let part = cut(&picture, &strip, hole(0.25, 0.7)).unwrap_or(hole(0.0, 0.0));
        let near = |a: f32, b: f32| (a - b).abs() < 0.03;
        assert!(near(part.from, 0.39) && near(part.to, 0.56), "{part:?}");
        assert_eq!(cut(&picture, &strip, hole(0.31, 0.39)), None, "a blank");
        // a mark read in the part stands on the whole line
        let on = placed(vec![mark("7", 0.9, 0.5)], hole(0.4, 0.6));
        assert!(near(on[0].from, 0.5));
    }
}
