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
}

/// One line of text and where it is in the picture (pixels).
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

/// The lines as a table: lines at about the same height are the cells of one row, from the
/// start of the row; cells are separated by tabs, rows by line breaks (pastes into a sheet).
pub fn table(lines: &[TextLine]) -> String {
    let mut rows: Vec<Vec<&TextLine>> = Vec::new();
    for line in lines {
        let middle = line.y + line.h / 2;
        let row = rows.iter_mut().find(|r| {
            r.first()
                .is_some_and(|f| middle >= f.y && middle <= f.y + f.h)
        });
        match row {
            Some(row) => row.push(line),
            None => rows.push(vec![line]),
        }
    }
    let text = rows.iter_mut().map(|row| {
        row.sort_by_key(|l| l.x);
        let cells: Vec<&str> = row.iter().map(|l| l.text.as_str()).collect();
        cells.join("\t")
    });
    text.collect::<Vec<String>>().join("\n")
}

impl Message for Read {
    const VERSION: u16 = 1;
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
}
