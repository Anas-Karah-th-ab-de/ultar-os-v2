//! The pictures of apps from other systems are read in a process apart: the service looks at them
//! at every start, one that ends its reader must not end the service each time. (A test of its
//! own: the program of the helper is set once.)
#![allow(clippy::unwrap_used)]

use std::path::Path;
use ultar_apart::testkit::{StandIn, Start};
use ultar_bus::messages::foreign_symbol::decode;
use ultar_foreign::state::AppRecord;
use ultar_foreign::symbol::{beside, refresh, HELPER};

fn png(path: &Path, value: u8) {
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, 4, 4);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[value; 16]).unwrap();
}

fn app(icon: &Path) -> AppRecord {
    AppRecord {
        id: "foreign.exe-x".into(),
        name: "X".into(),
        names: Vec::new(),
        source: "exe".into(),
        package: "x".into(),
        entry: "x".into(),
        version: "1".into(),
        icon: icon.to_string_lossy().into_owned(),
        exec: "/x".into(),
        args: Vec::new(),
        network: false,
        lan: false,
        folders: Vec::new(),
        microphone: false,
        apk: Default::default(),
    }
}

#[test]
fn a_picture_that_ends_its_reader_costs_only_its_symbol() {
    let folder = std::env::temp_dir().join(format!("ultar-symbol-{}", std::process::id()));
    let real = env!("CARGO_BIN_EXE_ultar-foreign");
    let does = [Start::Dies, Start::Works, Start::Dies];
    let helper = StandIn::new(&folder, real, &does).unwrap();
    HELPER.set(helper.program());
    let (bad, good) = (folder.join("bad.png"), folder.join("good.png"));
    png(&bad, 40);
    png(&good, 90);
    let apps = [app(&bad), app(&good)];
    assert_eq!(refresh(&apps), 1);
    assert!(!beside(&bad).exists());
    let symbol = std::fs::read(beside(&good)).unwrap();
    let (width, height, rgba) = decode(&symbol).unwrap();
    assert_eq!((width, height, &rgba[..4]), (4, 4, &[90, 90, 90, 255][..]));
    assert_eq!(helper.started().len(), 2);
    // the next start of the service: it is there, and asks only for what is missing
    assert_eq!(refresh(&apps), 0);
    assert_eq!(helper.started().len(), 3);
    assert_eq!(refresh(&apps), 1, "a reader that lives reads it");
    assert_eq!(refresh(&apps), 0);
    assert_eq!(helper.started().len(), 4, "nothing is asked for that is there");
    let _ = std::fs::remove_dir_all(folder);
}
