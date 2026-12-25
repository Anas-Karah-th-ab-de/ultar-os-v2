//! How well lines are read, counted on a series (OFFEN-PLAN 5.7): words and numbers of both
//! scripts, drawn by the system's own text renderer, light and dark, every third page shrunk and
//! grainy as on a poor photo. One line says little about a model; a series shows whether a change
//! makes the reading better or worse. (What stays: a zero of Arabic alone between two words is a
//! dot, and read as one.) Needs the model files (`ULTAR_OCR_MODELS=<dir>`); without
//! them the test says so and passes. `ULTAR_OCR_SERIES=<pages>` for more than the usual twelve.
#![allow(clippy::unwrap_used)]

mod common;

use common::{distance, page};
use ultar_ocr::{Engine, Line, Picture};
use ultar_ui::tokens::ThemeKind;

const ARABIC: [&str; 24] = [
    "الفاتورة",
    "رقم",
    "بتاريخ",
    "المبلغ",
    "الهاتف",
    "الساعة",
    "في",
    "الغرفة",
    "العدد",
    "القائمة",
    "الخصم",
    "حتى",
    "الغد",
    "الوزن",
    "كيلو",
    "الصفحة",
    "من",
    "السعر",
    "يورو",
    "الطابق",
    "رحلة",
    "درجة",
    "الحرارة",
    "نسخة",
];
const LATIN: [&str; 14] = [
    "Rechnung", "Nr.", "vom", "Größe", "Preis", "Seite", "von", "Raum", "Invoice", "total", "page",
    "room", "until", "weight",
];

/// A small generator of lines: the same series every time.
struct Dice {
    state: u64,
    /// Only Arabic lines, their numbers written with the digits of Arabic.
    arabic: bool,
}

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state % n
    }

    fn words(&mut self, all: &[&str], most: u64) -> Vec<String> {
        let count = self.below(most + 1);
        let word = |_| all[self.below(all.len() as u64) as usize].to_owned();
        (0..count).map(word).collect()
    }

    fn number(&mut self) -> String {
        let (day, month) = (self.below(28) + 1, self.below(12) + 1);
        match self.below(8) {
            0 => self.below(10).to_string(),
            1 => (10 + self.below(90)).to_string(),
            2 => (100 + self.below(9900)).to_string(),
            3 => format!("{day:02}.{month:02}.{}", 1990 + self.below(40)),
            4 => format!("{:02}:{:02}", self.below(24), self.below(60)),
            5 => format!("{},{:02}", 1 + self.below(999), self.below(100)),
            6 => format!("{}%", 1 + self.below(100)),
            _ => format!("{}.{}", self.below(10), self.below(10)),
        }
    }

    /// A line with one number among its words; in an Arabic one it is written with the digits of
    /// Arabic every third time.
    fn line(&mut self) -> String {
        let latin = self.below(4) == 0 && !self.arabic;
        let words: &[&str] = if latin { &LATIN } else { &ARABIC };
        let mut line = self.words(words, 2);
        line.push(words[self.below(words.len() as u64) as usize].to_owned());
        let number = self.number();
        line.push(match !latin && (self.arabic || self.below(3) == 0) {
            true => number.chars().map(arabic).collect(),
            false => number,
        });
        line.extend(self.words(words, 2));
        line.join(" ")
    }
}

/// The digit or sign of a number as Arabic writes it.
fn arabic(c: char) -> char {
    match c {
        '0'..='9' => char::from_u32(0x660 + (c as u32 - '0' as u32)).unwrap(),
        ',' => '٫',
        '%' => '٪',
        _ => c,
    }
}

/// `picture` shrunk to `part` of its size, with grain.
fn poor(picture: &Picture, part: f32, dice: &mut Dice) -> Picture {
    let (w, h) = (
        (picture.w as f32 * part) as usize,
        (picture.h as f32 * part) as usize,
    );
    let mut rgb = Vec::with_capacity(w * h * 3);
    for i in 0..w * h {
        let (x, y) = ((i % w) as f32 / part, (i / w) as f32 / part);
        let grain = dice.below(17) as f32 - 8.0;
        let near = [(0.2, 0.2), (0.8, 0.2), (0.2, 0.8), (0.8, 0.8)];
        let seen = near.map(|(a, b)| picture.sample(x + a / part, y + b / part));
        let mean = |c: usize| seen.iter().map(|s| s[c]).sum::<f32>() / 4.0;
        rgb.extend([0, 1, 2].map(|c| (mean(c) + grain).clamp(0.0, 255.0) as u8));
    }
    Picture::new(w, h, rgb).unwrap()
}

/// What was read in the `rows` rows of a page `high` pixels high ([`page`]): a line that was found
/// in two pieces counts as they stand beside each other.
fn in_rows(read: &[Line], high: usize, rows: usize) -> Vec<String> {
    let mut text = vec![String::new(); rows];
    for line in read {
        // in points: the middle of the first row, and from one row to the next
        let at = line.strip.y / high as f32 * (80.0 + 44.0 * rows as f32);
        let row = ((at - 35.5) / 39.0).round().clamp(0.0, rows as f32 - 1.0);
        let row = &mut text[row as usize];
        *row = format!("{row} {}", line.text.trim()).trim().to_owned();
    }
    text
}

/// What of a series was read right.
#[derive(Default, Debug)]
struct Count {
    lines: usize,
    exact: usize,
    /// ... with at most one character wrong.
    near: usize,
    /// ... with every digit.
    digits: usize,
}

impl Count {
    fn add(&mut self, read: &str, wanted: &str) {
        let digits = |s: &str| s.chars().filter(|c| c.is_numeric()).collect::<String>();
        let (d, same) = (distance(read, wanted), digits(read) == digits(wanted));
        self.lines += 1;
        self.exact += usize::from(d == 0);
        self.near += usize::from(d <= 1);
        self.digits += usize::from(same);
        if d > 0 {
            eprintln!("  {d} wrong: {read}   <=   {wanted}");
        }
    }
}

/// Reads a series of pages with the lines of `dice`; `None`: the models are not there.
fn read_series(mut dice: Dice) -> Option<Count> {
    let Some(dir) = std::env::var_os("ULTAR_OCR_MODELS") else {
        eprintln!("ULTAR_OCR_MODELS not set: the models are not tested");
        return None;
    };
    let pages = std::env::var("ULTAR_OCR_SERIES").ok();
    let pages = pages.and_then(|p| p.parse().ok()).unwrap_or(12);
    let mut engine = Engine::load(std::path::Path::new(&dir)).unwrap();
    let mut count = Count::default();
    for n in 0..pages {
        let wanted: Vec<String> = (0..5).map(|_| dice.line()).collect();
        let theme = [ThemeKind::Light, ThemeKind::Dark][n % 2];
        let lines: Vec<&str> = wanted.iter().map(String::as_str).collect();
        let mut picture = page(&lines, theme);
        if n % 3 == 2 {
            let part = 0.5 + dice.below(40) as f32 / 100.0;
            picture = poor(&picture, part, &mut dice);
        }
        let read = engine.recognize(&picture, false).unwrap();
        let read = in_rows(&read, picture.h, wanted.len());
        let lines = read.iter().zip(&wanted);
        lines.for_each(|(read, wanted)| count.add(read, wanted));
    }
    eprintln!("SERIES: {count:?}");
    Some(count)
}

/// At least so many of a hundred lines without a mistake, and with every digit.
fn assert_right(count: Option<Count>, least: usize) {
    let Some(count) = count else { return };
    let part = |n: usize| n * 100 / count.lines.max(1);
    let (exact, digits) = (part(count.exact), part(count.digits));
    assert!(exact >= least && digits >= least, "{count:?}");
}

#[test]
fn most_lines_of_a_series_are_read_right() {
    let (state, arabic) = (0x9e37_79b9_7f4a_7c15, false);
    assert_right(read_series(Dice { state, arabic }), 95);
}

#[test]
fn most_numbers_in_the_digits_of_arabic_are_read_right() {
    let (state, arabic) = (4711, true);
    assert_right(read_series(Dice { state, arabic }), 90);
}
