//! Target `office`: Word documents and workbooks (`apps/ultar-office`, `docx` and `xlsx`) – from
//! mail, downloads, sticks.
//!
//! The input is the kind of document, then the parts of its package, divided by 0xFF, a byte no XML
//! has: `name 0x00 content`. The package around them is made here, so that the fuzzer changes the
//! text of the parts instead of packed bytes; a kind of its own takes the bytes as the file.
//!
//! A document is looked through for what would be lost, read, a workbook's formulas are worked out,
//! and it is written: what Ultar wrote, it reads again.

use std::io::{Cursor, Read, Write};
use ultar_office::sheet::Workbook;
use ultar_office::sheet_refs::{MAX_COLS, MAX_ROWS};
use ultar_office::{docx, xlsx};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Divides the parts, and the name of a part from what is in it.
const PART: u8 = 0xFF;
const NAME: u8 = 0;
/// The kind: a workbook (else a Word document), and the bytes are the file.
const BOOK: u8 = 1;
const FILE: u8 = 2;
/// Most parts of a package, and most formulas worked out in a sheet.
const PARTS: usize = 64;
const FORMULAS: usize = 50;
/// Largest part of a seed: hundreds of styles nobody uses would only be carried along.
const LARGEST: usize = 32 << 10;
/// A day of 2026, for `TODAY()`.
const NOW: f64 = 46_381.5;

/// The package with the parts that stand in `parts`.
fn package(parts: &[u8]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let how = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for part in parts.split(|b| *b == PART).take(PARTS) {
        let name = part.split(|b| *b == NAME).next().unwrap_or_default();
        let content = part.get(name.len() + 1..).unwrap_or_default();
        let name = String::from_utf8_lossy(name);
        if zip.start_file(name.as_ref(), how).is_ok() {
            let _ = zip.write_all(content);
        }
    }
    zip.finish().map(Cursor::into_inner).unwrap_or_default()
}

fn word(file: &[u8]) {
    let _ = docx::lossy_features(file);
    let Ok(document) = docx::read(file) else {
        return;
    };
    if let Ok(written) = docx::write(&document) {
        assert!(docx::read(&written).is_ok(), "cannot read what it wrote");
    }
}

fn formulas(book: &Workbook) {
    for (i, sheet) in book.sheets.iter().enumerate().take(3) {
        // the window and the printer count on it (apps/ultar-sheet; a list read from a CSV may be
        // longer than a sheet, never wider)
        assert!(sheet.frozen_rows < MAX_ROWS && sheet.frozen_cols < MAX_COLS);
        let inside = |(_, col): &(u32, u32)| *col < MAX_COLS;
        assert!(sheet.cells.keys().all(inside), "a cell beside the sheet");
        let formula = |(_, raw): &(&(u32, u32), &String)| raw.starts_with('=');
        for ((row, col), _) in sheet.cells.iter().filter(formula).take(FORMULAS) {
            let _ = book.value_at(i, *row, *col, NOW);
        }
    }
}

fn workbook(file: &[u8]) {
    let _ = xlsx::lossy_features(file);
    let Ok(book) = xlsx::read(file) else {
        return;
    };
    formulas(&book);
    if let Ok(written) = xlsx::write(&book) {
        assert!(xlsx::read(&written).is_ok(), "cannot read what it wrote");
    }
}

/// One document.
pub fn run(data: &[u8]) {
    let Some((kind, rest)) = data.split_first() else {
        return;
    };
    let file = match kind & FILE {
        0 => package(rest),
        _ => rest.to_vec(),
    };
    match kind & BOOK {
        0 => word(&file),
        _ => workbook(&file),
    }
}

/// The document `file` as an input: its parts, those that are text.
fn taken_apart(kind: u8, file: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    let Ok(mut zip) = ZipArchive::new(Cursor::new(file)) else {
        return out;
    };
    for i in 0..zip.len() {
        let mut content = Vec::new();
        let Ok(mut part) = zip.by_index(i) else {
            continue;
        };
        let read = part.read_to_end(&mut content).is_ok() && content.len() <= LARGEST;
        if !read || std::str::from_utf8(&content).is_err() {
            continue;
        }
        let Ok(name) = part.name() else {
            continue;
        };
        if out.len() > 1 {
            out.push(PART);
        }
        out.extend(name.bytes());
        out.push(NAME);
        out.extend(content);
    }
    out
}

/// Documents of the tests of `ultar-office`, taken apart, and one of each kind as a file.
pub fn seeds() -> Vec<Vec<u8>> {
    macro_rules! file {
        ($name:literal) => {
            include_bytes!(concat!("../../../apps/ultar-office/tests/fixtures/", $name))
        };
    }
    let (letter, sheet): (&[u8], &[u8]) = (file!("word-style.docx"), file!("excel-like.xlsx"));
    vec![
        taken_apart(0, letter),
        taken_apart(0, file!("libreoffice.docx")),
        taken_apart(BOOK, sheet),
        taken_apart(BOOK, file!("excel-shared.xlsx")),
        taken_apart(BOOK, file!("xlsxwriter-rich.xlsx")),
        taken_apart(BOOK, file!("poi/StructuredReferences.xlsx")),
        [&[FILE][..], letter].concat(),
        [&[FILE | BOOK][..], sheet].concat(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_are_whole_documents() {
        let seeds = seeds();
        for seed in &seeds[..6] {
            let file = package(&seed[1..]);
            match seed[0] {
                0 => assert!(!docx::read(&file).unwrap().blocks.is_empty()),
                _ => assert!(!xlsx::read(&file).unwrap().sheets[0].cells.is_empty()),
            }
        }
        seeds.iter().for_each(|seed| run(seed));
    }
}
