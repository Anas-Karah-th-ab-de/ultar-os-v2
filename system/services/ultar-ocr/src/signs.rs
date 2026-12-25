//! What stands between Arabic digits, told by the shape of its ink.
//!
//! The model reads the digits of Arabic well and the signs between them badly: the dots of a date
//! or a time are left out or taken for the zero (which is a dot itself), a slash for the one, and
//! the blank between two groups is lost. Where the ink stands says it: a zero hangs in the middle
//! of the line of digits, a dot lies on its ground, a colon is two of them, a slash leans. So the
//! number is taken apart into its pieces of ink, and the digits the model read are dealt out to
//! those that can be digits. Only when they come out even is the number put together anew. What
//! the model takes for each other because it looks alike in Latin the ink tells apart as well: the
//! round five and the zero, the six and the seven.

use crate::gaps::Gap;
use crate::ink::{Ink, Piece, ROWS};
use crate::picture::{Picture, Strip};
use crate::read::{self, Mark};
use std::ops::Range;

/// A piece lower and narrower than this part of a digit is a zero or a sign.
const SMALL: f32 = 0.42;
/// A piece at least this high (parts of a digit) is no zero.
const HIGH: f32 = 0.6;
/// A foot this far along the width of a digit stands on its right.
const RIGHT: f32 = 0.7;
/// A stroke leans when its upper end stands so far to the right of its lower one (parts of a
/// digit).
const LEAN: f32 = 0.2;
/// ... and is a stroke when it is nowhere wider than this.
const STROKE: f32 = 0.34;
/// Two digits have a blank between them when they stand so much farther apart than the others ...
const FAR: f32 = 1.35;
/// ... and so much of a digit is free between them.
const FREE: f32 = 0.3;
/// So much of a digit's height is cut out beside a digit that is read alone.
const ROOM: f32 = 0.25;
/// How sure a sign is that was told by its shape.
const TOLD: f32 = 0.9;
/// The signs of the percentage: as large as a digit.
const PERCENT: &str = "%\u{66a}";

/// What a piece of ink is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shape {
    /// A digit that is no zero.
    Digit,
    Zero,
    Dot,
    Colon,
    /// The sign of the decimals or the thousands: it reaches below the ground of the digits.
    Comma,
    Slash,
}

/// The rows from the top of the digits to their ground: of the pieces nearly as high as the
/// highest.
fn band<'a>(pieces: impl Iterator<Item = &'a Piece> + Clone) -> Range<usize> {
    let high = pieces.clone().map(|p| p.y.len()).max().unwrap_or(1);
    let big = pieces.filter(|p| p.y.len() * 5 >= high * 4);
    let (top, ground) = big.fold((ROWS, 0), |(t, g), p| (t.min(p.y.start), g.max(p.y.end)));
    top..ground.max(top + 1)
}

/// What the pieces are, and how high a digit is; `None`: one of them is nothing known here.
fn shapes(pieces: &[Piece]) -> Option<(Vec<Shape>, f32)> {
    let all = band(pieces.iter());
    let high = all.len() as f32;
    let slash = |p: &Piece| {
        let long = p.y.len() as f32 >= 0.6 * high && p.parts().len() == 1;
        let begins = p.y.start as f32 - all.start as f32 <= 0.3 * high;
        let lean = p.lean(STROKE * high).filter(|_| long && begins);
        lean.is_some_and(|l| l >= LEAN * high)
    };
    let leaning: Vec<bool> = pieces.iter().map(slash).collect();
    let digits = pieces.iter().zip(&leaning).filter(|(_, l)| !**l);
    let band = band(digits.map(|(p, _)| p));
    let high = band.len() as f32;
    let shape = |(p, leaning): (&Piece, &bool)| {
        let (w, h) = (p.x.len() as f32 / high, p.y.len() as f32 / high);
        let middle = ((p.y.start + p.y.end) as f32 / 2.0 - band.start as f32) / high;
        let begins = (p.y.start as f32 - band.start as f32) / high;
        let below = (p.y.end as f32 - band.end as f32) / high;
        let parts = p.parts();
        let dots = parts.iter().all(|r| r.len() as f32 <= 0.35 * high);
        Some(match () {
            () if *leaning => Shape::Slash,
            () if parts.len() == 2 && w < 0.4 && dots => Shape::Colon,
            () if begins >= 0.35 && below >= 0.15 => Shape::Comma,
            () if w >= SMALL || h >= SMALL => Shape::Digit,
            () if middle < 0.25 => return None,
            () if middle < 0.74 => Shape::Zero,
            () if h <= 0.34 && below <= 0.12 => Shape::Dot,
            () => Shape::Comma,
        })
    };
    let shapes: Option<Vec<Shape>> = pieces.iter().zip(&leaning).map(shape).collect();
    Some((shapes?, high))
}

/// Whether `m` is the zero of Arabic.
pub fn zero(m: &Mark) -> bool {
    one_of(m, "\u{660}\u{6f0}")
}

fn one_of(m: &Mark, chars: &str) -> bool {
    let mut own = m.text.chars();
    own.next().is_some_and(|c| chars.contains(c)) && own.next().is_none()
}

/// The digits of `marks` for the pieces that are digits, in their order; `None`: they do not come
/// out even. The sign of the percentage is as large as a digit and counts as one. A one read where
/// a slash stands is the slash. `at`: where a piece stands on the line.
fn dealt(marks: &[Mark], shapes: &[Shape], at: impl Fn(usize) -> f32) -> Option<Vec<Mark>> {
    let digit = |c: char| read::digit(c) && !"\u{660}\u{6f0}".contains(c);
    let is = |c: char| digit(c) || "/-".contains(c) || PERCENT.contains(c);
    let solid: Vec<&Mark> = (marks.iter())
        .filter(|m| m.text.chars().all(is) && !m.text.is_empty())
        .collect();
    let digits = shapes.iter().filter(|s| **s == Shape::Digit).count();
    let mut more = solid.len().checked_sub(digits)?;
    let mut left = solid.into_iter().peekable();
    let mut dealt = Vec::with_capacity(digits);
    for (i, shape) in shapes.iter().enumerate() {
        match shape {
            Shape::Digit => dealt.push(left.next().filter(|m| !one_of(m, "/-"))?.clone()),
            Shape::Slash => {
                let next = (i + 1..shapes.len()).find(|j| shapes[*j] == Shape::Digit);
                let nearer = |m: &Mark| {
                    let middle = (m.from + m.to) / 2.0;
                    next.is_none_or(|j| (middle - at(i)).abs() <= (middle - at(j)).abs())
                };
                let own = |m: &&Mark| {
                    one_of(m, "/") || more > 0 && one_of(m, "\u{661}\u{6f1}1") && nearer(m)
                };
                if left.next_if(own).is_some() {
                    more = more.saturating_sub(1);
                }
            }
            _ => {}
        }
    }
    left.next().is_none().then_some(dealt)
}

/// Every digit of `marks` on a piece of its own: a five is as round as the zero, but as high as
/// the others - whether one is, `high` says. `None`: there are more digits or fewer than pieces,
/// or another digit than the zero stands on a dot.
fn paired(marks: &[Mark], shapes: &[Shape], high: impl Fn(usize) -> bool) -> Option<Vec<Mark>> {
    let digits = |m: &&Mark| m.text.chars().all(|c| read::digit(c) || PERCENT.contains(c));
    let mut read = marks.iter().filter(digits);
    let mut paired = Vec::with_capacity(shapes.len());
    for (i, shape) in shapes.iter().enumerate() {
        match shape {
            Shape::Digit => {
                let mut mark = read.next()?.clone();
                if zero(&mark) && high(i) {
                    mark.text = "\u{665}".to_owned();
                }
                paired.push(mark);
            }
            Shape::Zero => drop(read.next().filter(|m| zero(m))?),
            _ => {}
        }
    }
    read.next().is_none().then_some(paired)
}

/// The number `marks` (its digits are those of Arabic) that stands in `part` of the line in
/// `strip`: with the signs, zeros and blanks its ink shows; `None`: the two do not fit together.
pub fn told(
    marks: &[Mark],
    picture: &Picture,
    strip: &Strip,
    part: (f32, f32),
) -> Option<Vec<Mark>> {
    let ink = Ink::of(picture, strip, part);
    let pieces = ink.pieces();
    let on = |column: usize| part.0 + (part.1 - part.0) * column as f32 / ink.columns as f32;
    let one = pieces.len() == 1;
    let (shapes, high) = match &pieces[..] {
        // (nothing beside it says how large a digit is here)
        [digit] => (vec![Shape::Digit], digit.y.len() as f32),
        _ => shapes(&pieces)?,
    };
    let middle = |i: usize| (on(pieces[i].x.start) + on(pieces[i].x.end)) / 2.0;
    let high_one = |i: usize| pieces[i].y.len() as f32 >= HIGH * high;
    let digits = dealt(marks, &shapes, middle);
    let digits = digits.or_else(|| paired(marks, &shapes, high_one).filter(|_| !one))?;
    let blanks = blanks(&pieces, &shapes, high);
    let mut digits = digits.into_iter();
    let mut out = Vec::with_capacity(pieces.len());
    for (i, (piece, shape)) in pieces.iter().zip(&shapes).enumerate() {
        let (from, to) = (on(piece.x.start), on(piece.x.end));
        let mark = |text: &str, sure: f32| Mark {
            text: text.to_owned(),
            sure,
            from,
            to,
        };
        if blanks.contains(&i) {
            out.push(Mark {
                to: from,
                ..mark(" ", TOLD)
            });
        }
        out.push(match shape {
            Shape::Digit => {
                let digit = digits.next()?;
                let own = six(&digit, piece).or_else(|| look_alike(&digit.text));
                mark(own.unwrap_or(&digit.text), digit.sure)
            }
            Shape::Zero => mark("\u{660}", TOLD),
            Shape::Dot => mark(".", TOLD),
            Shape::Colon => mark(":", TOLD),
            Shape::Comma => mark("\u{66b}", TOLD),
            Shape::Slash => mark("/", TOLD),
        });
    }
    Some(out)
}

/// Where the digits of the number in `gap` of the line in `strip` stand that are no zeros, each cut
/// out alone (parts of the line's length); none: its ink shows shapes nobody knows.
pub fn digits(picture: &Picture, strip: &Strip, gap: &Gap) -> Vec<(f32, f32)> {
    let ink = Ink::of(picture, strip, gap.ink);
    let pieces = ink.pieces();
    let Some((shapes, high)) = shapes(&pieces) else {
        return Vec::new();
    };
    let on = |column: f32| {
        gap.ink.0 + (gap.ink.1 - gap.ink.0) * column / ink.columns as f32
    };
    // at most half of the way to the piece beside it
    let room = |from: usize, to: usize| ((to as f32 - from as f32) / 2.0).clamp(0.0, ROOM * high);
    let place = |i: usize| {
        let x = &pieces[i].x;
        let left = i.checked_sub(1).map_or(ROOM * high, |l| room(pieces[l].x.end, x.start));
        let right = pieces.get(i + 1).map_or(ROOM * high, |r| room(x.end, r.x.start));
        let (from, to) = (on(x.start as f32 - left), on(x.end as f32 + right));
        (from.max(0.0), to.min(1.0))
    };
    let digits = (0..pieces.len()).filter(|i| shapes[*i] == Shape::Digit);
    digits.map(place).collect()
}

/// The digit of Arabic that `read` is, or looks like: alone the model takes most of them for signs
/// and letters of Latin. (A seven is said to look like the six of Arabic; its own seven is a V.)
pub fn look_alike(read: &str) -> Option<&'static str> {
    const ALIKE: [(&str, &str); 10] = [
        ("\u{661}\u{6f1}1Il|!()/\\\u{627}", "\u{661}"),
        ("\u{662}\u{6f2}2", "\u{662}"),
        ("\u{663}\u{6f3}3", "\u{663}"),
        ("\u{664}\u{6f4}4", "\u{664}"),
        ("\u{665}\u{6f5}\u{660}\u{6f0}0Oo\u{647}", "\u{665}"),
        ("\u{666}\u{6f6}7", "\u{666}"),
        ("\u{667}\u{6f7}Vv", "\u{667}"),
        ("\u{668}\u{6f8}^\u{2206}\u{394}\u{39b}", "\u{668}"),
        ("\u{669}\u{6f9}9q", "\u{669}"),
        ("%\u{66a}", "\u{66a}"),
    ];
    let mut chars = read.chars();
    let one = chars.next().filter(|_| chars.next().is_none())?;
    let alike = ALIKE.iter().find(|(all, _)| all.contains(one))?;
    Some(alike.1)
}

/// A six that was read as a seven (it looks like the one of Latin): the foot of the seven of
/// Arabic stands in its middle, that of the six on its right.
fn six(digit: &Mark, piece: &Piece) -> Option<&'static str> {
    let seven = one_of(digit, "\u{667}\u{6f7}");
    (seven && piece.foot() >= RIGHT).then_some("\u{666}")
}

/// The pieces with a blank before them: digits farther from the one before than digits stand here.
fn blanks(pieces: &[Piece], shapes: &[Shape], high: f32) -> Vec<usize> {
    let digit = |i: usize| matches!(shapes[i], Shape::Digit | Shape::Zero);
    let pairs: Vec<usize> = (1..pieces.len())
        .filter(|i| digit(i - 1) && digit(*i))
        .collect();
    let far = |i: usize| pieces[i].middle() - pieces[i - 1].middle();
    let mut usual: Vec<f32> = pairs.iter().map(|i| far(*i)).collect();
    usual.sort_by(f32::total_cmp);
    let Some(usual) = usual.get(usual.len().saturating_sub(1) / 2).copied() else {
        return Vec::new();
    };
    let free = |i: usize| pieces[i].x.start as f32 - pieces[i - 1].x.end as f32;
    let blank = |i: &usize| far(*i) >= FAR * usual && free(*i) >= FREE * high;
    pairs.into_iter().filter(blank).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::Rect;

    /// Digits stand from here to there.
    const DIGIT: (usize, usize) = (10, 34);

    /// A line of one kind of piece after the other, drawn from the left: `d` a digit, `6` one that
    /// has its foot on the right, `0` a zero,
    /// `.`, `:`, `,` and `/` the signs, a blank a blank. `ground`, `ink`: how light they are.
    fn drawn(line: &str, ground: u8, ink: u8) -> (Picture, Strip) {
        let (w, h) = (line.len() * 20 + 10, ROWS);
        let mut rgb = vec![ground; w * h * 3];
        let mut fill = |x: Range<usize>, y: Range<usize>| {
            for (x, y) in y.flat_map(|y| x.clone().map(move |x| (x, y))) {
                rgb[(y * w + x) * 3..][..3].fill(ink);
            }
        };
        let (top, ground) = DIGIT;
        for (i, c) in line.chars().enumerate() {
            let x = 10 + i * 20;
            match c {
                'd' => fill(x..x + 12, top..ground),
                '6' => {
                    fill(x..x + 12, top..top + 4);
                    fill(x + 9..x + 12, top..ground);
                }
                '0' => fill(x + 3..x + 9, 19..25),
                '.' => fill(x + 3..x + 7, ground - 4..ground),
                ',' => fill(x + 3..x + 7, ground - 4..ground + 6),
                ':' => {
                    fill(x + 3..x + 7, ground - 4..ground);
                    fill(x + 3..x + 7, ground - 18..ground - 14);
                }
                '/' => (top..ground).for_each(|y| {
                    let lean = (ground - y) / 3;
                    fill(x + lean..x + lean + 3, y..y + 1);
                }),
                _ => {}
            }
        }
        let picture = Picture::new(w, h, rgb).unwrap_or_else(|| unreachable!());
        let strip = Strip::upright(Rect {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
        });
        (picture, strip)
    }

    /// What the model read on such a line: each character with the piece it was named at.
    fn read(marks: &[(&str, usize)], line: &str) -> Vec<Mark> {
        let w = (line.len() * 20 + 10) as f32;
        let mark = |(text, i): &(&str, usize)| Mark {
            text: (*text).to_owned(),
            sure: 0.9,
            from: (12 + i * 20) as f32 / w,
            to: (18 + i * 20) as f32 / w,
        };
        marks.iter().map(mark).collect()
    }

    fn told_as(line: &str, marks: &[(&str, usize)]) -> String {
        let (picture, strip) = drawn(line, 245, 20);
        let one = told(&read(marks, line), &picture, &strip, (0.0, 1.0));
        // light letters on dark ground are read alike
        let (picture, strip) = drawn(line, 30, 230);
        let other = told(&read(marks, line), &picture, &strip, (0.0, 1.0));
        let [one, other] = [one, other].map(|told| told.map(|marks| read::seen(&marks)));
        assert_eq!(one, other);
        one.unwrap_or_default()
    }

    #[test]
    fn dots_colons_and_zeros_come_from_the_ink() {
        // the time 14:30: the model saw neither the colon nor the zero
        let time = [("١", 0), ("٤", 1), ("٣", 3)];
        assert_eq!(told_as("dd:d0", &time), "١٤:٣٠");
        // the date 02.12.2026: it took the dots for zeros, and one zero is missing
        let date = [("٠", 0), ("٢", 1), ("٠", 2), ("١", 3), ("٢", 4), ("٠", 5)];
        let year = [("٢", 6), ("٢", 8), ("٦", 9)];
        let date = [&date[..], &year].concat();
        assert_eq!(told_as("0d.dd.d0dd", &date), "٠٢.١٢.٢٠٢٦");
        // decimals: the sign reaches below the ground
        assert_eq!(told_as("d,d", &[("٣", 0), ("ر", 1), ("٥", 2)]), "٣٫٥");
    }

    #[test]
    fn a_slash_read_as_a_one_is_a_slash() {
        let date = [("٢", 0), ("٨", 1), ("١", 2), ("١", 3), ("٢", 4), ("١", 5)];
        let year = [("٢", 6), ("٠", 7), ("٢", 8), ("٦", 9)];
        let read = [&date[..], &year].concat();
        assert_eq!(told_as("dd/dd/d0dd", &read), "٢٨/١٢/٢٠٢٦");
        // ... or was left out, or read as what it is
        let some: Vec<_> = read.iter().filter(|m| m.1 != 2).copied().collect();
        assert_eq!(told_as("dd/dd/d0dd", &some), "٢٨/١٢/٢٠٢٦");
        assert_eq!(told_as("d/d", &[("٣", 0), ("/", 1), ("٤", 2)]), "٣/٤");
    }

    #[test]
    fn a_wider_gap_is_a_blank() {
        let read = [("٥", 0), ("١", 1), ("٢", 3), ("٣", 4), ("٤", 5)];
        assert_eq!(told_as("dd ddd", &read), "٥١ ٢٣٤");
        // beside a sign there is none
        assert_eq!(
            told_as("dd. dd", &[("٥", 0), ("١", 1), ("٢", 4), ("٣", 5)]),
            "٥١.٢٣"
        );
    }

    #[test]
    fn every_digit_of_a_number_can_be_cut_out_alone() {
        let line = "0d.dd";
        let (picture, strip) = drawn(line, 245, 20);
        let gap = Gap {
            marks: 0..0,
            ink: (0.0, 1.0),
            cut: (0.0, 1.0),
            blank: (None, None),
        };
        // (12 wide, 20 apart; the zero and the dot are known by their shape)
        let w = (line.len() * 20 + 10) as f32;
        let found = digits(&picture, &strip, &gap);
        assert_eq!(found.len(), 3, "{found:?}");
        for (place, at) in found.iter().zip([30.0, 70.0, 90.0]) {
            let (from, to) = (place.0 * w, place.1 * w);
            assert!(from < at && from > at - 8.0 && to > at + 12.0 && to < at + 20.0, "{found:?}");
        }
        // what the model names them then
        let alike = ["I", ")", "2", "O", "7", "V", "^", "q", "%"].map(look_alike);
        assert_eq!(alike.map(Option::unwrap_or_default).concat(), "١١٢٥٦٧٨٩٪");
        assert_eq!((look_alike("x"), look_alike("12")), (None, None));
    }

    #[test]
    fn what_does_not_come_out_even_is_not_told() {
        // a digit more than there are pieces, one less
        assert_eq!(told_as("dd", &[("٥", 0), ("١", 1), ("٢", 1)]), "");
        assert_eq!(told_as("ddd", &[("٥", 0), ("١", 1)]), "");
        assert_eq!(told_as("d", &[("٥", 0)]), "٥");
    }

    #[test]
    fn a_five_is_no_zero_and_a_six_no_seven() {
        // "٥٥٫٦١": the round five was read as a zero, which is a dot
        let read = [("٠", 0), ("٠", 1), ("٦", 3), ("١", 4)];
        assert_eq!(told_as("dd,dd", &read), "٥٥٫٦١");
        assert_eq!(told_as("d0", &[("٠", 0), ("٠", 1)]), "٥٠");
        // ... but another digit on a dot, or a zero too many, is none of that
        assert_eq!(told_as("d00", &[("٥", 0), ("٠", 1), ("٧", 2)]), "");
        assert_eq!(told_as("dd", &[("٠", 0), ("٠", 1), ("٠", 1)]), "");
        // the foot on the right: a six; `d` stands on its whole width
        assert_eq!(told_as("6", &[("٧", 0)]), "٦");
        assert_eq!(told_as("d6", &[("٧", 0), ("٧", 1)]), "٧٦");
    }
}
