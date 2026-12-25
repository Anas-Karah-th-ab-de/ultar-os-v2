//! The words of a line that was read, with their places: to be picked one by one, and as the hidden
//! text of a page whose picture shows them.

use ultar_bus::messages::ocr::{from_the_right, TextLine}; // physical
use ultar_office::hidden::{HiddenLine, HiddenWord};

/// The words of `line` as they are read, each with where it begins and ends on the line (parts of
/// its length, from the end that is on the left when the line stands upright).
pub fn words(line: &TextLine) -> Vec<HiddenWord> {
    let chars: Vec<char> = line.text.chars().collect();
    let n = chars.len().max(1) as f32;
    let rtl = from_the_right(std::slice::from_ref(line)); // physical
                                                          // without the places of the characters they are spread evenly
    let known = line.places.len() == chars.len();
    let middle = |i: usize| match (known, rtl) {
        (true, _) => f32::from(line.places[i]) / f32::from(u16::MAX),
        (false, false) => (i as f32 + 0.5) / n,
        (false, true) => 1.0 - (i as f32 + 0.5) / n,
    };
    let (long, high) = line.size();
    let mut found: Vec<HiddenWord> = Vec::new();
    let mut at = 0;
    for run in chars.chunk_by(|a, b| a.is_whitespace() == b.is_whitespace()) {
        let here = at..at + run.len();
        at = here.end;
        if run[0].is_whitespace() {
            continue;
        }
        let places = here.clone().map(middle);
        let (from, to) = places.fold((1.0f32, 0.0f32), |(a, b), v| (a.min(v), b.max(v)));
        let half = match run.len() {
            1 => 0.25 * high / long.max(1.0),
            n => (to - from) / (n - 1) as f32 / 2.0,
        };
        found.push(HiddenWord {
            text: run.iter().collect(),
            from: (from - half).max(0.0),
            to: (to + half).min(1.0),
        });
    }
    part(&mut found);
    found
}

/// Words that reach into each other meet in the middle.
fn part(words: &mut [HiddenWord]) {
    let mut order: Vec<usize> = (0..words.len()).collect();
    order.sort_by(|a, b| words[*a].from.total_cmp(&words[*b].from));
    for pair in order.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if words[a].to > words[b].from {
            let middle = (words[a].to + words[b].from) / 2.0;
            words[a].to = middle;
            words[b].from = middle;
        }
    }
}

/// `line` of a picture `picture` pixels wide and high as hidden text of the page `page` points wide
/// and high the picture fills.
pub fn hidden(line: &TextLine, picture: (u32, u32), page: (f32, f32)) -> HiddenLine {
    let per = page.0 / picture.0.max(1) as f32;
    let (long, high) = line.size();
    let (cos, sin) = line.way();
    // the lower corner at the beginning of the line as it is read
    let (x, y) = line.corners()[3];
    HiddenLine {
        words: words(line),
        at: (x * per, page.1 - y * page.1 / picture.1.max(1) as f32),
        size: (long * per, high * per),
        // (on a page angles count the other way round: its height grows upwards)
        turn: -sin.atan2(cos),
    }
}

/// The four corners of the word `word` of `line` in the picture, around it as the line lies;
/// `more`: so much wider on every side, as a part of the line's height.
pub fn corners_of(line: &TextLine, word: &HiddenWord, more: f32) -> [(f32, f32); 4] {
    let (long, high) = line.size();
    let ((x, y), (cos, sin)) = (line.middle(), line.way());
    let more = more * high;
    let (a, b) = (
        (word.from - 0.5) * long - more,
        (word.to - 0.5) * long + more,
    );
    let v = high / 2.0 + more;
    let corners = [(a, -v), (b, -v), (b, v), (a, v)];
    corners.map(|(u, v)| (x + u * cos - v * sin, y + u * sin + v * cos))
}

/// The box around the word `word` of `line` in the picture, upright: left, top, right, bottom.
pub fn box_of(line: &TextLine, word: &HiddenWord) -> [f32; 4] {
    corners_of(line, word, 0.0)
        .iter()
        .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |r, (x, y)| {
            [r[0].min(*x), r[1].min(*y), r[2].max(*x), r[3].max(*y)]
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, places: &[f32]) -> TextLine {
        TextLine {
            text: text.to_owned(),
            x: 100,
            y: 50,
            w: 400,
            h: 40,
            sure: 90,
            places: places.iter().map(|p| (p * 65535.0) as u16).collect(),
            ..TextLine::default()
        }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn words_stand_where_their_characters_do() {
        // "سلام 15": the word on the right, the number on the left
        let line = line("سلام 15", &[0.9, 0.8, 0.7, 0.6, 0.45, 0.1, 0.2]);
        let words = words(&line);
        assert_eq!(words[0].text, "سلام");
        assert!(
            near(words[0].from, 0.55) && near(words[0].to, 0.95),
            "{words:?}"
        );
        assert_eq!(words[1].text, "15");
        assert!(
            near(words[1].from, 0.05) && near(words[1].to, 0.25),
            "{words:?}"
        );
        let r = box_of(&line, &words[1]);
        assert!(near(r[0], 120.0) && near(r[2], 200.0) && near(r[1], 50.0) && near(r[3], 90.0));
    }

    #[test]
    fn without_places_the_words_share_the_line() {
        let latin = words(&line("ab cd", &[]));
        assert!(
            near(latin[0].from, 0.0) && near(latin[0].to, 0.4),
            "{latin:?}"
        );
        assert!(near(latin[1].from, 0.6) && near(latin[1].to, 1.0));
        let arabic = words(&line("سل ام", &[]));
        assert!(
            near(arabic[0].from, 0.6),
            "the first word is on the right: {arabic:?}"
        );
        // words whose places reach into each other are parted
        let close = words(&line("ab c", &[0.1, 0.5, 0.55, 0.6]));
        assert!(close[0].to <= close[1].from, "{close:?}");
    }

    #[test]
    fn the_line_of_a_picture_lies_on_the_page() {
        // the picture has two pixels for every point of the page
        let level = hidden(&line("ab", &[]), (1200, 1600), (600.0, 800.0));
        assert_eq!(
            (level.at, level.size, level.turn),
            ((50.0, 755.0), (200.0, 20.0), 0.0)
        );
        // a line that runs down the page: on the page it turns clockwise, a quarter
        let down = TextLine {
            turn: 900,
            high: 40,
            w: 40,
            h: 400,
            ..line("ab", &[])
        };
        let down = hidden(&down, (1200, 1600), (600.0, 800.0));
        assert!(near(down.turn, -std::f32::consts::FRAC_PI_2));
        assert!(
            near(down.size.0, 200.0) && near(down.size.1, 20.0),
            "{down:?}"
        );
        assert!(near(down.at.0, 50.0) && near(down.at.1, 775.0), "{down:?}");
    }
}
