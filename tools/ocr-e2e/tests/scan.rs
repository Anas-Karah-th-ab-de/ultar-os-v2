//! From paper to a document that can be searched (OFFEN-PLAN 5.2b and 5.7), with the real models: a
//! sheet on a table as the camera sees it, straightened, read and saved as a PDF by the camera app;
//! its words are found in both scripts, and what is blacked out is gone from the file: neither the
//! search finds it nor the recognition in the picture. Needs the model files
//! (`ULTAR_OCR_MODELS=<dir>`); without them the test says so and passes.
#![allow(clippy::unwrap_used)]

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use ultar_bus::messages::ocr::{Coding, Read, ReadOutcome, TextLine};
use ultar_camera::frame::Frame;
use ultar_camera::pdf::{self, Page};
use ultar_camera::scan::{self, Tone};
use ultar_ocr::{OcrService, Picture};
use ultar_office::pdf::PdfDoc;
use ultar_office::pdfedit::lay_text;
use ultar_office::pdfedit::redact::{ink, redact, Blackout};
use ultar_textscan::{words, Reader, Shot, TextError};
use ultar_ui::tokens::ThemeKind;

const LINES: [&str; 4] = [
    "Ultar OS runs on your own hardware",
    "Rechnung Nr. 4711 vom 02.12.2026",
    "مرحبا بكم في نظام التشغيل",
    "Größe: 42 MB, Preis 19,90 €",
];

/// Words of it that are looked for.
const WORDS: [&str; 6] = ["hardware", "Rechnung", "4711", "19,90", "مرحبا", "التشغيل"];

/// The text recognition service with the models of `dir`.
fn reader(dir: PathBuf) -> Arc<Reader> {
    let service = OcrService::new(dir);
    Arc::new(move |data: Vec<u8>| {
        let coding = Coding::Jpeg;
        match service.read_now(&Read { coding, data }) {
            ReadOutcome::Lines(lines) => Ok(lines),
            _ => Err(TextError::Failed),
        }
    })
}

/// `sheet` on a dark table, turned by `degrees`, as a camera sees it.
fn on_a_table(sheet: &Picture, degrees: f32) -> Frame {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (w, h) = (sheet.w as f32, sheet.h as f32);
    let (wide, high) = ((w * 1.25) as u32, (h * 1.6) as u32);
    let rgb = (0..wide * high).flat_map(|i| {
        let x = (i % wide) as f32 + 0.5 - wide as f32 / 2.0;
        let y = (i / wide) as f32 + 0.5 - high as f32 / 2.0;
        let (px, py) = (x * cos + y * sin + w / 2.0, y * cos - x * sin + h / 2.0);
        let on = (1.0..w - 1.0).contains(&px) && (1.0..h - 1.0).contains(&py);
        match on {
            true => sheet.sample(px - 0.5, py - 0.5).map(|v| v.round() as u8),
            false => [48, 40, 34],
        }
    });
    Frame::new(wide, high, rgb.collect()).unwrap()
}

/// The sheet as a page of the camera's document, read.
fn scanned(photo: &Frame, reader: &Reader) -> Page {
    let quad = scan::detect(photo);
    assert!(quad.is_some(), "the sheet is found on the table");
    let page = scan::page(photo, quad, Tone::Gray);
    let jpeg = page.to_jpeg(85, true).unwrap();
    let (w, h, rgb) = (page.w, page.h, page.rgb);
    let text = Shot { w, h, rgb }.read(reader).unwrap();
    let said = |l: &TextLine| format!("  {:.1} degrees: {}", f32::from(l.turn) / 10.0, l.text);
    eprintln!("{}", text.iter().map(said).collect::<Vec<_>>().join("\n"));
    assert_eq!(text.len(), LINES.len(), "every line is found");
    let (gray, text) = (true, Some(text));
    Page {
        w,
        h,
        jpeg,
        gray,
        text,
    }
}

#[test]
fn paper_becomes_a_document_that_can_be_searched_and_blacked_out() {
    let Some(dir) = std::env::var_os("ULTAR_OCR_MODELS") else {
        eprintln!("ULTAR_OCR_MODELS not set: the models are not tested");
        return;
    };
    let reader = reader(PathBuf::from(dir));
    let photo = on_a_table(&common::page(&LINES, ThemeKind::Light), 3.0);
    let file = pdf::write(&[scanned(&photo, &*reader)]).unwrap();
    let doc = PdfDoc::open(file.clone()).unwrap();
    for word in WORDS {
        assert_eq!(doc.search(word, 9).len(), 1, "{word}: {}", doc.page_text(0));
    }
    let secret = doc.page_words(0).into_iter();
    let secret = secret.filter(|w| w.text.contains("4711") || w.text.contains("مرحبا"));
    let boxes: Vec<[f32; 4]> = secret.map(|w| ink(&w)).collect();
    assert_eq!(boxes.len(), 2);
    // (the file is only given out when its boxes are black and nothing can be read in them)
    let black = redact(&Arc::new(file), &[Blackout { page: 0, boxes }]).unwrap();
    let doc = PdfDoc::open(black.clone()).unwrap();
    // the hidden text of the page goes as a whole: nobody sees what else it says
    assert!(doc.page_words(0).is_empty(), "{}", doc.page_text(0));
    // "Read text" of the PDF app reads the page again, from its picture
    let (w, h, rgb) = doc.render_print(0, 200, true).unwrap();
    let again = Shot { w, h, rgb }.read(&*reader).unwrap();
    let hidden = |l: &TextLine| words::hidden(l, (w, h), doc.page_size(0));
    let lines = again.iter().map(hidden).collect();
    let new = lay_text(&Arc::new(black), &[(0, lines)]).unwrap();
    let doc = PdfDoc::open(new).unwrap();
    for word in WORDS {
        let gone = ["4711", "مرحبا"].contains(&word);
        let found = doc.search(word, 9).len();
        assert_eq!(found, usize::from(!gone), "{word}: {}", doc.page_text(0));
    }
}
