//! The digits of Arabic, and what the models take for them.
//!
//! Alone or in small groups most of them are read as the signs of Latin they look like, and between
//! two of them stands no letter. ([`crate::numbers`] and [`crate::signs`] put a number together.)

use crate::gaps::{is, single};
use crate::read::{self, Mark};

/// The comma of Arabic, and the sign of the decimals between Arabic digits.
const COMMA: &str = "\u{60c}";
const DECIMALS: &str = "\u{66b}";

/// Whether `m` is the zero of Arabic.
pub fn zero(m: &Mark) -> bool {
    matches!(m.text.as_str(), "\u{660}" | "\u{6f0}")
}

/// The digit of Arabic that `read` is, or looks like: alone the model takes most of them for signs
/// and letters of Latin. (A seven is said to look like the six of Arabic; its own seven is a V.)
pub fn look_alike(read: &str) -> Option<&'static str> {
    const ALIKE: [(&str, &str); 13] = [
        ("\u{661}\u{6f1}1Il|!()/\\\u{627}", "\u{661}"),
        ("\u{662}\u{6f2}2", "\u{662}"),
        ("\u{663}\u{6f3}3", "\u{663}"),
        ("\u{664}4", "\u{664}"),
        ("\u{665}\u{660}\u{6f0}0Oo\u{647}", "\u{665}"),
        ("\u{666}7", "\u{666}"),
        ("\u{667}\u{6f7}Vv", "\u{667}"),
        ("\u{668}\u{6f8}^\u{2206}\u{394}\u{39b}", "\u{668}"),
        ("\u{669}\u{6f9}9q", "\u{669}"),
        ("%\u{66a}", "\u{66a}"),
        // (these three Persian writes in its own way)
        ("\u{6f4}", "\u{6f4}"),
        ("\u{6f5}", "\u{6f5}"),
        ("\u{6f6}", "\u{6f6}"),
    ];
    let mut chars = read.chars();
    let one = chars.next().filter(|_| chars.next().is_none())?;
    let alike = ALIKE.iter().find(|(all, _)| all.contains(one))?;
    Some(alike.1)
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
    let digit = |m: Option<&Mark>| m.is_some_and(|m| is(m, |c| read::digit(c) && !c.is_ascii()));
    let sign = |m: &Mark| match m.text.as_str() {
        "\u{631}" => Some(DECIMALS),
        "\u{647}" => Some("\u{665}"),
        "\u{627}" => Some("\u{661}"),
        _ => None,
    };
    let mut start = 0;
    while start < marks.len() {
        let run = marks[start..]
            .iter()
            .take_while(|m| sign(m).is_some())
            .count();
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
pub fn decimal_signs(number: &mut [Mark]) {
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
    use crate::gaps::tests::line;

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
    fn between_two_digits_stands_no_letter() {
        // a reh or an Arabic comma between digits is the sign of the decimals
        let number = [
            ("٣", 1.0, 0.1),
            ("ر", 0.8, 0.2),
            ("٥", 1.0, 0.3),
            ("ر", 0.9, 0.4),
        ];
        let mut number = line(&number);
        no_letters_in_numbers(&mut number);
        assert_eq!(read::seen(&number), "٣٫٥ر");
        let number = [
            ("٩", 1.0, 0.1),
            ("ر", 0.8, 0.2),
            ("ه", 0.8, 0.3),
            ("٣", 1.0, 0.4),
        ];
        let mut number = [line(&number), line(&[("ه", 0.9, 0.5)])].concat();
        no_letters_in_numbers(&mut number);
        assert_eq!(read::seen(&number), "٩٫٥٣ه");
        let mut decimals = line(&[("٣", 1.0, 0.1), ("،", 1.0, 0.2), ("٥", 1.0, 0.3)]);
        decimal_signs(&mut decimals);
        assert_eq!(read::seen(&decimals), "٣٫٥");
    }

    #[test]
    fn a_digit_is_known_by_what_it_looks_like() {
        let alike = ["I", ")", "2", "O", "7", "V", "^", "q", "%"].map(look_alike);
        assert_eq!(alike.map(Option::unwrap_or_default).concat(), "١١٢٥٦٧٨٩٪");
        assert_eq!((look_alike("x"), look_alike("12")), (None, None));
        assert_eq!((look_alike("۴"), look_alike("۷")), (Some("۴"), Some("٧")));
    }
}
