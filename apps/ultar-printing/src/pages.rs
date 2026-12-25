//! Which pages are printed: what the person types ("1-3, 5"), as parts from their first to
//! their last page.

use ultar_bus::messages::print::MAX_RANGES;

/// A comma as Arabic writes it.
const ARABIC_COMMA: char = '\u{060c}';
/// The dash many keyboards and office apps make of a hyphen.
const EN_DASH: char = '\u{2013}';

/// The value of a digit, European, Arabic or Persian.
fn digit(c: char) -> Option<u32> {
    match c {
        '\u{0660}'..='\u{0669}' => Some(c as u32 - 0x0660),
        '\u{06f0}'..='\u{06f9}' => Some(c as u32 - 0x06f0),
        _ => c.to_digit(10),
    }
}

fn number(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    text.chars()
        .try_fold(0u32, |n, c| n.checked_mul(10)?.checked_add(digit(c)?))
}

/// One part: `4`, `2-6`, `7-` (to the end) or `-3` (from the start).
fn part(text: &str, total: u32) -> Option<(u32, u32)> {
    let Some((a, b)) = text.split_once(['-', EN_DASH]) else {
        let n = number(text)?;
        return Some((n, n));
    };
    if a.trim().is_empty() && b.trim().is_empty() {
        return None;
    }
    let first = if a.trim().is_empty() { 1 } else { number(a)? };
    let last = if b.trim().is_empty() {
        total
    } else {
        number(b)?
    };
    Some((first, last))
}

/// What the person typed, as parts in the order of the pages, none twice; a part that goes
/// beyond the end stops there. `None`: nothing that can be printed of `total` pages.
pub fn parse(text: &str, total: u32) -> Option<Vec<(u32, u32)>> {
    let mut parts = Vec::new();
    for piece in text.split([',', ';', ARABIC_COMMA]) {
        if piece.trim().is_empty() {
            continue;
        }
        let (first, last) = part(piece, total)?;
        if first == 0 || first > last || first > total {
            return None;
        }
        parts.push((first, last.min(total)));
    }
    parts.sort_unstable();
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (first, last) in parts {
        match out.last_mut() {
            Some(before) if first <= before.1.saturating_add(1) => before.1 = before.1.max(last),
            _ => out.push((first, last)),
        }
    }
    (!out.is_empty() && out.len() <= MAX_RANGES).then_some(out)
}

/// How many pages `parts` are.
pub fn count(parts: &[(u32, u32)]) -> u32 {
    parts.iter().map(|(first, last)| last - first + 1).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_read_as_people_type_them() {
        for (typed, want) in [
            ("3", &[(3, 3)][..]),
            ("1-3, 5", &[(1, 3), (5, 5)]),
            ("5,1-3", &[(1, 3), (5, 5)]),
            (" 2 – 4 ; 9 ", &[(2, 4), (9, 9)]),
            ("7-", &[(7, 10)]),
            ("-2", &[(1, 2)]),
            // parts that touch or overlap are one, nothing is printed twice
            ("1-3,2-5,6", &[(1, 6)]),
            ("8-99", &[(8, 10)]),
            ("٢-٤، ٦", &[(2, 4), (6, 6)]),
            ("۷", &[(7, 7)]),
            ("1,,2,", &[(1, 2)]),
        ] {
            assert_eq!(parse(typed, 10).as_deref(), Some(want), "{typed}");
        }
        assert_eq!(count(&[(1, 3), (5, 5)]), 4);
    }

    #[test]
    fn what_is_no_page_is_not_guessed() {
        for typed in [
            "",
            " , ",
            "-",
            "0",
            "0-3",
            "4-2",
            "11",
            "11-12",
            "a",
            "1-b",
            "1 2",
            "1-2-3",
            "99999999999",
        ] {
            assert_eq!(parse(typed, 10), None, "{typed}");
        }
        let many: Vec<String> = (0..=MAX_RANGES).map(|n| (2 * n + 1).to_string()).collect();
        assert_eq!(
            parse(&many.join(","), 1_000),
            None,
            "more parts than a job may have"
        );
        assert!(parse(&many[1..].join(","), 1_000).is_some());
    }
}
