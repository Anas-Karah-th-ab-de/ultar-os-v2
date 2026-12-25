//! The pictures of a document are read in a process apart: one that ends its reader is a frame, in
//! the window and on paper. The window, the other pictures and what was typed are still there. (A
//! test of its own: the program of the helper is set once.)
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use ultar_apart::testkit::{StandIn, Start};
use ultar_doc::export::to_pdf;
use ultar_doc::picture::{PictureCache, Reader, HELPER};
use ultar_doc::state::Doc;
use ultar_i18n::Lang;
use ultar_office::doc::{Block, Document, Picture};
use ultar_ui::tokens::ThemeKind;

fn photo(colour: [u8; 3]) -> Vec<u8> {
    let rgb = colour.repeat(64 * 48);
    let mut out = Vec::new();
    let encoder = jpeg_encoder::Encoder::new(&mut out, 90);
    let kind = jpeg_encoder::ColorType::Rgb;
    encoder.encode(&rgb, 64, 48, kind).unwrap();
    out
}

fn has(bytes: &[u8], what: &[u8]) -> bool {
    bytes.windows(what.len()).any(|w| w == what)
}

#[test]
fn a_picture_that_ends_its_reader_costs_only_itself() {
    let areas = areas("apart");
    // every other one of them dies with its first picture
    let does = [Start::Dies, Start::Works].repeat(4);
    let helper = StandIn::new(&areas, env!("CARGO_BIN_EXE_ultar-doc"), &does).unwrap();
    HELPER.set(helper.program());
    let starts = || helper.started().len();
    let (bad, good) = (photo([200, 30, 20]), photo([20, 30, 200]));
    // one is lost, the next comes; nobody asks for the lost one again
    let mut cache = PictureCache::default();
    assert!(cache.get(&bad).is_none());
    let shown = cache.get(&good).unwrap();
    assert_eq!((shown.w, shown.h, starts()), (64, 48, 2));
    assert!(cache.get(&bad).is_none() && cache.get(&good).is_some());
    assert_eq!(starts(), 2);
    // what cannot be shown is no loss of the reader
    let mut reader = Reader::default();
    assert!(reader.read(&bad).is_err());
    assert!(reader.read(&good).unwrap().is_some());
    assert!(reader.read(b"no picture").unwrap().is_none());
    assert_eq!(starts(), 4);
    // the window with both: what is typed stays, and is saved
    let mut document = Document::from_text("before");
    for (name, bytes) in [("bad.jpg", &bad), ("good.jpg", &good)] {
        document.blocks.push(Block::Picture(Picture {
            bytes: bytes.clone(),
            name: name.into(),
            width_pt: Some(64.0),
            height_pt: Some(48.0),
        }));
    }
    let doc = Doc::from_document(document);
    let mut app = app_with(&areas, doc, Lang::En, ThemeKind::Dark, (1280.0, 800.0));
    app.draw().unwrap();
    assert_eq!(starts(), 6, "the window asked for both");
    type_text(&mut app, "typed ");
    app.draw().unwrap();
    // on paper the lost one is left out: whoever prints would read it again
    let pdf = to_pdf(&app.doc, "x").unwrap();
    assert!(has(&pdf, &good) && !has(&pdf, &bad));
    chord(&mut app, 's');
    answer_name(&mut app, "both");
    let back = Doc::open(&areas.join("documents/both.docx")).unwrap();
    let pictures = back.document.blocks.iter().filter_map(|b| match b {
        Block::Picture(p) => Some(p.bytes.clone()),
        _ => None,
    });
    let saved: Vec<_> = pictures.collect();
    assert_eq!(saved, [bad, good], "saved as they were");
    assert!(text(&app, 0).contains("typed "));
    let _ = std::fs::remove_dir_all(&areas);
}
