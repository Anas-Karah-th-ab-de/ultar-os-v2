//! What stands between the letters of an Arabic line: the places where a number may be.
//!
//! The model that reads Arabic knows the words well and the numbers badly ([`crate::numbers`]). So
//! the line is looked over for ink that belongs to none of the letters the model was sure of. The
//! ink is taken in pieces, parted by blank columns: a letter stands on the piece its mark covers
//! most of, and a piece that is close to a word and apart from the rest belongs to that word (the
//! alef at its beginning is a stroke of its own, just like a one).

use crate::picture::{Picture, Strip};
use crate::read::{self, arabic_letter, Mark};
use std::ops::Range;

/// A letter less sure than this may be anything.
pub const LETTER: f32 = 0.5;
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

/// The one character of `m`, if it is one.
pub fn single(m: &Mark) -> Option<char> {
    let mut chars = m.text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

/// Whether `m` is one character, of this `kind`.
pub fn is(m: &Mark, kind: impl Fn(char) -> bool) -> bool {
    single(m).is_some_and(kind)
}

/// Whether `m` is a letter of Arabic, read with some certainty.
pub fn sure_letter(m: &Mark) -> bool {
    is(m, arabic_letter) && m.sure >= LETTER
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
    pub marks: Range<usize>,
    /// The ink, as parts of the line's length: from, to.
    pub ink: (f32, f32),
    /// ... and with a margin, as it is cut out.
    pub cut: (f32, f32),
    /// Whether a blank stands before it and behind it; `None`: nothing else stands there.
    pub blank: (Option<bool>, Option<bool>),
}

impl Gap {
    /// The gap from the first of `stretches` to the last one.
    pub fn over(stretches: &[Gap]) -> Option<Gap> {
        let (first, last) = (stretches.first()?, stretches.last()?);
        Some(Gap {
            marks: first.marks.start..last.marks.end,
            ink: (first.ink.0, last.ink.1),
            cut: (first.cut.0, last.cut.1),
            blank: (first.blank.0, last.blank.1),
        })
    }
}

/// Whether `marks` are a number of Arabic without a word.
pub fn bare(marks: &[Mark]) -> bool {
    let has = |kind: fn(char) -> bool| marks.iter().any(|m| is(m, kind));
    has(|c| read::digit(c) && !c.is_ascii()) && !has(char::is_alphabetic)
}

/// The places of an Arabic line where something stands that the model was not sure of, each in
/// its stretches between blanks. A bare number is one from end to end.
pub fn gaps(marks: &[Mark], picture: &Picture, strip: &Strip) -> Vec<Vec<Gap>> {
    let ink = ink(picture, strip);
    between(marks, &pieces(&ink), ink.len())
}

/// The piece `m` stands on: the one it covers most of; beside every piece it comes at the end of
/// its letter, seldom before it.
fn piece_of(m: &Mark, pieces: &[Range<usize>], columns: usize) -> usize {
    let n = columns.max(1) as f32;
    let (from, to) = (m.from * n, m.to * n);
    let on = |p: &Range<usize>| (to.min(p.end as f32) - from.max(p.start as f32)).max(0.0);
    let away = |p: &Range<usize>| (p.start as f32 - from).max(from - p.end as f32).max(0.0);
    let near = |(_, a): &(usize, &Range<usize>), (_, b): &(usize, &Range<usize>)| {
        let most = on(b).total_cmp(&on(a));
        most.then(away(a).total_cmp(&away(b)))
    };
    pieces.iter().enumerate().min_by(near).map_or(0, |(i, _)| i)
}

/// Those of the pieces `inside` that stand apart from the words beside them: what is close to a
/// word and has a blank to the rest is part of the word.
fn apart(mut inside: Range<usize>, pieces: &[Range<usize>]) -> Range<usize> {
    let blank = |i: usize| match i.checked_sub(1) {
        Some(before) => pieces.get(i).map(|p| p.start - pieces[before].end),
        None => None,
    };
    let of_word = |word: Option<usize>, rest: Option<usize>| {
        word.is_some_and(|w| w < BLANK) && rest.is_some_and(|r| r >= BLANK)
    };
    while inside.len() > 1 && of_word(blank(inside.start), blank(inside.start + 1)) {
        inside.start += 1;
    }
    while inside.len() > 1 && of_word(blank(inside.end), blank(inside.end - 1)) {
        inside.end -= 1;
    }
    inside
}

/// The gaps between `marks`, from the pieces of ink of a line `columns` long.
pub(crate) fn between(
    marks: &[Mark],
    pieces: &[Range<usize>],
    columns: usize,
) -> Vec<Vec<Gap>> {
    let stands = |m: &Mark| piece_of(m, pieces, columns);
    let sure = marks.iter().enumerate().filter(|(_, m)| sure_letter(m));
    let letters: Vec<(usize, usize)> = sure.map(|(i, m)| (i, stands(m))).collect();
    // the marks between two letters, and the pieces between theirs
    let mut places = Vec::new();
    match (letters.first(), letters.last()) {
        (Some(first), Some(last)) => {
            places.push((0..first.0, 0..first.1));
            places.extend(letters.windows(2).map(|w| {
                let (a, b) = (w[0], w[1]);
                (a.0 + 1..b.0, a.1 + 1..b.1)
            }));
            places.push((last.0 + 1..marks.len(), last.1 + 1..pieces.len()));
        }
        _ if bare(marks) => places.push((0..marks.len(), 0..pieces.len())),
        _ => {}
    }
    let gap = |(mut own, inside): (Range<usize>, Range<usize>)| {
        if inside.is_empty() {
            return Vec::new();
        }
        let inside = apart(inside, pieces);
        // a letter the model was not sure of stays with the word whose ink it stands on
        let at = |i: usize| {
            let letter = !is(&marks[i], |c| c == ' ' || read::digit(c));
            letter.then(|| stands(&marks[i]))
        };
        while !own.is_empty() && at(own.start).is_some_and(|p| p < inside.start) {
            own.start += 1;
        }
        while !own.is_empty() && at(own.end - 1).is_some_and(|p| p >= inside.end) {
            own.end -= 1;
        }
        // (a speck is nothing)
        if pieces[inside.end - 1].end < pieces[inside.start].start + SPECK {
            return Vec::new();
        }
        let cut = |(marks, inside)| cut_out(marks, &inside, pieces, columns);
        let parts = stretches(own, inside, pieces, |i| stands(&marks[i]));
        parts.into_iter().map(cut).collect()
    };
    let places = places.into_iter().map(gap);
    places.filter(|place| !place.is_empty()).collect()
}

/// The pieces `inside` in stretches between blanks, each with its share of the `marks`: those
/// before the first that `stands` behind it.
fn stretches(
    marks: Range<usize>,
    inside: Range<usize>,
    pieces: &[Range<usize>],
    stands: impl Fn(usize) -> usize,
) -> Vec<(Range<usize>, Range<usize>)> {
    let mut found = Vec::new();
    let (mut mark, mut piece) = (marks.start, inside.start);
    for next in inside.start + 1..inside.end {
        if pieces[next].start - pieces[next - 1].end >= BLANK {
            let end = (mark..marks.end).find(|i| stands(*i) >= next);
            let end = end.unwrap_or(marks.end);
            found.push((mark..end, piece..next));
            (mark, piece) = (end, next);
        }
    }
    found.push((mark..marks.end, piece..inside.end));
    found
}

/// The place of the pieces `inside` (at least one), with the marks the line gave there.
fn cut_out(
    marks: Range<usize>,
    inside: &Range<usize>,
    pieces: &[Range<usize>],
    columns: usize,
) -> Gap {
    let n = columns.max(1) as f32;
    let (a, b) = (&pieces[inside.start], &pieces[inside.end - 1]);
    let before = inside.start.checked_sub(1).map(|i| pieces[i].end);
    let behind = pieces.get(inside.end).map(|p| p.start);
    // at most half of the blank to the letter beside it
    let left = before.map_or(MARGIN, |e| ((a.start - e) / 2).min(MARGIN));
    let right = behind.map_or(MARGIN, |s| ((s - b.end) / 2).min(MARGIN));
    Gap {
        marks,
        ink: (a.start as f32 / n, b.end as f32 / n),
        cut: (
            a.start.saturating_sub(left) as f32 / n,
            (b.end + right).min(columns) as f32 / n,
        ),
        blank: (
            before.map(|e| a.start - e >= BLANK),
            behind.map(|s| s - b.end >= BLANK),
        ),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A line as the models see it: characters, how sure they are, where they stand.
    pub fn line(marks: &[(&str, f32, f32)]) -> Vec<Mark> {
        let mark = |(text, sure, at): &(&str, f32, f32)| Mark {
            text: (*text).to_owned(),
            sure: *sure,
            from: *at,
            to: *at + 0.02,
        };
        marks.iter().map(mark).collect()
    }

    /// The first of `places`, from end to end.
    pub fn one(places: Vec<Vec<Gap>>) -> Gap {
        Gap::over(&places[0]).unwrap_or_else(|| unreachable!())
    }

    /// Ink of a line 1000 columns long: a word, a number, a word.
    pub const INK: [Range<usize>; 5] = [0..250, 300..340, 350..360, 370..500, 560..1000];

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
        // three stretches, for there are blanks between them: "2", "." and "0"
        let marks: Vec<_> = found[0].iter().map(|gap| gap.marks.clone()).collect();
        assert_eq!(marks, [2..3, 3..3, 3..4]);
        let gap = &one(found);
        assert_eq!((gap.marks.clone(), gap.ink), (2..4, (0.3, 0.5)));
        assert_eq!(gap.cut, (0.294, 0.506));
        assert_eq!(gap.blank, (Some(true), Some(true)));
        // a line without letters is no Arabic line
        assert!(between(&line(&[("1", 0.9, 0.5)]), &INK, 1000).is_empty());
        // ink before the first letter belongs to nobody as well
        let end = between(&line(&[("ر", 0.99, 0.57)]), &INK, 1000);
        assert_eq!(end.len(), 1);
        assert_eq!(one(end).ink, (0.0, 0.5));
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
        let gap = one(found);
        assert_eq!((gap.ink, gap.marks), ((0.053, 0.105), 0..0));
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
        let gap = one(gaps(&marks, &picture, &strip));
        assert!((gap.cut.0 - 0.3875).abs() < 0.005 && (gap.cut.1 - 0.5625).abs() < 0.005);
    }
}
