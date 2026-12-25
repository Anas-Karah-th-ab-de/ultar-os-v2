//! The pictures of a video call come from the network: a process apart reads them. One that ends
//! its reader, or that takes too long, costs only itself; the call goes on and the next picture is
//! shown. (A test of its own: the program of the helper is set once.)
#![allow(clippy::unwrap_used)]

mod common;

use common::{app, call, ready, with_calls};
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_apart::testkit::{StandIn, Start};
use ultar_bus::messages::call::Phase;
use ultar_phone::picture::{Reader, HELPER, MAX_SIDE};
use ultar_ui::canvas::Canvas;

/// A JPEG of one colour.
fn jpeg(width: u16, height: u16) -> Vec<u8> {
    let rgb = [30u8, 140, 60].repeat(usize::from(width) * usize::from(height));
    let mut out = Vec::new();
    let encoder = jpeg_encoder::Encoder::new(&mut out, 90);
    let colour = jpeg_encoder::ColorType::Rgb;
    encoder.encode(&rgb, width, height, colour).unwrap();
    out
}

fn size(canvas: Option<Canvas>) -> Option<(u32, u32)> {
    canvas.map(|c| (c.width(), c.height()))
}

#[test]
fn a_picture_that_ends_its_reader_costs_only_itself() {
    let folder = std::env::temp_dir().join(format!("ultar-phone-apart-{}", std::process::id()));
    let real = env!("CARGO_BIN_EXE_ultar-phone");
    let helper = StandIn::new(&folder, real, &[Start::Dies, Start::Hangs]).unwrap();
    HELPER.set(helper.program());
    let (mut reader, good) = (Reader::default(), jpeg(320, 240));
    let began = Instant::now();
    assert!(reader.canvas(&good, None).is_none(), "its reader died");
    assert!(reader.canvas(&good, None).is_none(), "its reader hangs");
    assert!(began.elapsed() < Duration::from_secs(20), "the call waits");
    assert_eq!(size(reader.canvas(&good, None)), Some((320, 240)));
    // from now on one reader reads them all; what is no picture is none
    let small = reader.canvas(&good, Some((160, 160)));
    assert_eq!(size(small), Some((160, 120)));
    assert!(reader.canvas(b"no picture", None).is_none());
    assert!(reader.canvas(&good[..30], None).is_none());
    let large = jpeg(MAX_SIDE as u16 + 1, 16);
    assert!(reader.canvas(&large, None).is_none());
    assert!(reader.canvas(&vec![0xFF; 1 << 20], None).is_none());
    assert_eq!(size(reader.canvas(&good, None)), Some((320, 240)));
    assert_eq!(helper.started().len(), 3, "one for each that was lost, and one");
    // it goes with the call
    let mut app = app(with_calls(vec![call(7, Phase::Active, true)]));
    assert!(app.set_picture(false, &good).unwrap());
    let id = helper.started()[3];
    let runs = || Path::new(&format!("/proc/{id}")).exists();
    assert!(runs());
    app.set_state(ready(), 210_000).unwrap();
    assert!(!runs());
    let _ = std::fs::remove_dir_all(folder);
}
