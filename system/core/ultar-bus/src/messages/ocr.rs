//! Contract of the text recognition service (`ultar-ocrd`).
//!
//! A caller hands over a picture (JPEG or PNG, at most [`MAX_PICTURE`] bytes so that it fits a
//! bus frame) and gets the lines of text found in it, from the top down, each with its place
//! in the picture. Everything happens on the device. The service keeps nothing.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "ocr";
/// Largest picture file taken.
pub const MAX_PICTURE: usize = 900 * 1024;
/// Largest side of a picture in pixels.
pub const MAX_SIDE: u32 = 4096;

/// How the picture is stored.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coding {
    /// A JPEG file.
    Jpeg,
    /// A PNG file.
    Png,
}

/// `ocr.read` – read the text in a picture.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Read {
    /// How `data` is stored.
    pub coding: Coding,
    /// The picture file.
    pub data: Vec<u8>,
    /// A picture of a screen (a screenshot, what is on this device's own now): its text stands
    /// level and never upside down.
    pub screen: bool,
}

/// One line of text and where it is in the picture (pixels): the upright rectangle around it, and
/// how it lies in there.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct TextLine {
    /// The text in reading order.
    pub text: String,
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width.
    pub w: u32,
    /// Height.
    pub h: u32,
    /// How sure the reading is, in percent.
    pub sure: u8,
    /// Which way the line runs, in tenths of a degree clockwise from level: 0 for level text, 900
    /// for text that runs down, 1800 for text that lies upside down.
    pub turn: u16,
    /// Height of the line across the way it runs (0: that of the rectangle).
    pub high: u32,
    /// Where each character of `text` stands on the line: its middle, from the end the line is seen
    /// from left to right (0) to the other (65535). Empty: not known.
    pub places: Vec<u16>,
}

impl TextLine {
    /// The same line in a picture `per` times as large.
    pub fn scaled(self, per: f32) -> TextLine {
        let up = |v: u32| (v as f32 * per).round() as u32;
        TextLine {
            x: up(self.x),
            y: up(self.y),
            w: up(self.w).max(1),
            h: up(self.h).max(1),
            high: up(self.high),
            ..self
        }
    }

    /// The middle of the line.
    pub fn middle(&self) -> (f32, f32) {
        (
            self.x as f32 + self.w as f32 / 2.0,
            self.y as f32 + self.h as f32 / 2.0,
        )
    }

    /// Which way the line runs: cosine and sine of its angle.
    pub fn way(&self) -> (f32, f32) {
        let (sin, cos) = (f32::from(self.turn) / 10.0).to_radians().sin_cos();
        (cos, sin)
    }

    /// Length along the line and height across it.
    pub fn size(&self) -> (f32, f32) {
        let (w, h) = (self.w as f32, self.h as f32);
        if self.turn == 0 || self.high == 0 {
            return (w, h);
        }
        let (cos, sin) = (self.way().0.abs(), self.way().1.abs());
        let high = self.high as f32;
        let long = if cos > sin {
            (w - high * sin) / cos
        } else {
            (h - high * cos) / sin
        };
        (long.max(1.0), high)
    }

    /// The corners of the line, from the upper one at its start as it is read, clockwise.
    pub fn corners(&self) -> [(f32, f32); 4] {
        let ((x, y), (cos, sin), (long, high)) = (self.middle(), self.way(), self.size());
        let (a, b) = (long / 2.0, high / 2.0);
        [(-a, -b), (a, -b), (a, b), (-a, b)]
            .map(|(u, v)| (x + u * cos - v * sin, y + u * sin + v * cos))
    }

    /// Whether the place `x`, `y` is on the line.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        let (u, v) = self.seen_from((x, y));
        let (long, high) = self.size();
        u.abs() <= long / 2.0 && v.abs() <= high / 2.0
    }

    /// Where the place `to` lies, seen from the middle of the line: along it and across it.
    pub fn seen_from(&self, to: (f32, f32)) -> (f32, f32) {
        let ((x, y), (cos, sin)) = (self.middle(), self.way());
        let (dx, dy) = (to.0 - x, to.1 - y);
        (dx * cos + dy * sin, dy * cos - dx * sin)
    }

    /// Whether the line is written from the right: `Some(true)` with Arabic letters, `None` without
    /// any letters.
    fn starts_right(&self) -> Option<bool> {
        let arabic = |c: char| matches!(c as u32, 0x0620..=0x064A | 0x066E..=0x06D3);
        match self.text.chars().any(arabic) {
            true => Some(true),
            false => self.text.chars().any(char::is_alphabetic).then_some(false),
        }
    }
}

/// Whether the text of `lines` is written from the right: more of them Arabic than not.
pub fn from_the_right(lines: &[TextLine]) -> bool {
    let sides = lines.iter().filter_map(TextLine::starts_right);
    sides
        .map(|right| if right { 1i64 } else { -1 })
        .sum::<i64>()
        > 0
}

/// How reading went.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum ReadOutcome {
    /// The lines, from the top down (none: no text in the picture).
    Lines(Vec<TextLine>),
    /// The device has no recognition models.
    NoModels,
    /// Not a picture of the named coding, or larger than [`MAX_SIDE`].
    BadPicture,
    /// The picture file is larger than [`MAX_PICTURE`].
    TooLarge,
    /// Other pictures are being read; try again.
    Busy,
}

/// Answer to [`Read`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ReadReply {
    /// The result.
    pub outcome: ReadOutcome,
}

/// The lines as plain text, one line each.
pub fn plain(lines: &[TextLine]) -> String {
    let text: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    text.join("\n")
}

/// The rows of a page, by the numbers of their lines: what lies at about the same height is one
/// row, from its start (on the right where the text is Arabic). A page that lies slanted is seen
/// as it lies.
pub fn rows(lines: &[TextLine]) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let row = rows.iter_mut().find(|r| {
            let first = r.first().map(|f| &lines[*f]);
            first.is_some_and(|f| f.seen_from(line.middle()).1.abs() <= f.size().1 / 2.0)
        });
        match row {
            Some(row) => row.push(i),
            None => rows.push(vec![i]),
        }
    }
    let side = if from_the_right(lines) { -1.0 } else { 1.0 };
    for row in &mut rows {
        let first = &lines[row[0]];
        let place = |i: usize| first.seen_from(lines[i].middle()).0 * side;
        row.sort_by(|a, b| place(*a).total_cmp(&place(*b)));
    }
    rows
}

/// The lines as a table: the cells of a row ([`rows`]) are separated by tabs, rows by line breaks
/// (pastes into a sheet).
pub fn table(lines: &[TextLine]) -> String {
    let cells = |row: &Vec<usize>| {
        let cells: Vec<&str> = row.iter().map(|i| lines[*i].text.as_str()).collect();
        cells.join("\t")
    };
    let rows: Vec<String> = rows(lines).iter().map(cells).collect();
    rows.join("\n")
}

impl Message for Read {
    const VERSION: u16 = 2;
}
impl Message for ReadReply {
    const VERSION: u16 = 1;
}
impl Call for Read {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "read";
    type Reply = ReadReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    fn line(text: &str, x: u32, y: u32) -> TextLine {
        TextLine {
            text: text.to_owned(),
            x,
            y,
            w: 80,
            h: 20,
            sure: 97,
            ..TextLine::default()
        }
    }

    #[test]
    fn messages_round_trip() {
        let r = ReadReply {
            outcome: ReadOutcome::Lines(vec![line("a", 1, 2)]),
        };
        assert_eq!(decode::<ReadReply>(&encode(&r).unwrap()).unwrap(), r);
        let c = Read {
            coding: Coding::Png,
            data: vec![1, 2, 3],
            screen: true,
        };
        assert_eq!(decode::<Read>(&encode(&c).unwrap()).unwrap(), c);
    }

    #[test]
    fn lines_become_text_and_a_table() {
        let lines = [
            line("Name", 10, 10),
            line("Price", 200, 12),
            line("Tea", 10, 40),
            line("3,50", 200, 41),
            line("Total", 10, 90),
        ];
        assert_eq!(plain(&lines), "Name\nPrice\nTea\n3,50\nTotal");
        assert_eq!(table(&lines), "Name\tPrice\nTea\t3,50\nTotal");
        assert_eq!(table(&[]), "");
    }

    /// `line` turned by `tenths` of a degree around the place 300, 300, with its new bounds.
    fn turned(line: &TextLine, tenths: u16) -> TextLine {
        let (sin, cos) = (f32::from(tenths) / 10.0).to_radians().sin_cos();
        let (x, y) = (line.middle().0 - 300.0, line.middle().1 - 300.0);
        let (x, y) = (300.0 + x * cos - y * sin, 300.0 + x * sin + y * cos);
        let (long, high) = (line.w as f32, line.h as f32);
        let w = long * cos.abs() + high * sin.abs();
        let h = long * sin.abs() + high * cos.abs();
        TextLine {
            x: (x - w / 2.0).round() as u32,
            y: (y - h / 2.0).round() as u32,
            w: w.round() as u32,
            h: h.round() as u32,
            turn: tenths,
            high: line.h,
            ..line.clone()
        }
    }

    #[test]
    fn a_slanted_page_gives_the_same_table() {
        let level = [
            line("Name", 210, 210),
            line("Price", 400, 212),
            line("Tea", 210, 240),
            line("3,50", 400, 241),
        ];
        for tenths in [30, 120, 450, 900, 1800, 2700, 3480] {
            let page: Vec<TextLine> = level.iter().map(|l| turned(l, tenths)).collect();
            assert_eq!(table(&page), "Name\tPrice\nTea\t3,50", "{tenths}");
            let (long, high) = page[0].size();
            assert!(
                (long - 80.0).abs() < 2.5 && high == 20.0,
                "{tenths}: {long}"
            );
            // its own middle is on the line, that of the next row is not
            let (x, y) = page[0].middle();
            assert!(page[0].holds(x, y));
            let (x, y) = page[2].middle();
            assert!(!page[0].holds(x, y));
            let corner = page[0].corners()[0];
            let (dx, dy) = (corner.0 - page[0].middle().0, corner.1 - page[0].middle().1);
            assert!((dx.hypot(dy) - 41.2).abs() < 1.5, "{tenths}");
        }
    }

    #[test]
    fn the_first_cell_of_an_arabic_table_is_on_the_right() {
        let page = [
            line("السعر", 200, 10),
            line("الاسم", 400, 12),
            line("3,50", 200, 40),
            line("شاي", 400, 41),
        ];
        assert!(from_the_right(&page));
        assert_eq!(table(&page), "الاسم\tالسعر\nشاي\t3,50");
        // numbers have no side; as many of both: from the left
        assert!(!from_the_right(&page[2..3]));
        assert!(!from_the_right(&[line("شاي", 1, 1), line("Tea", 1, 40)]));
    }
}
