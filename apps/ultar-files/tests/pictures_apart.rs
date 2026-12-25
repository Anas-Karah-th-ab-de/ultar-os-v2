//! Pictures are read by a helper without rights (N-142). A picture that ends its helper has no
//! thumbnail; the ones after it have theirs. (A test of its own: the program that reads is set
//! once for the whole process.)
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use ultar_files::fs::{pictures, AreaId};
use ultar_files::glance::{self, Glance, PICTURE_EDGE};
use ultar_files::jobs::thumbnails;

fn png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut to = png::Encoder::new(&mut out, width, height);
    to.set_color(png::ColorType::Rgb);
    to.set_depth(png::BitDepth::Eight);
    let mut to = to.write_header().unwrap();
    let all = rgb.repeat((width * height) as usize);
    to.write_image_data(&all).unwrap();
    to.finish().unwrap();
    out
}

#[test]
fn a_picture_that_ends_its_reader_costs_only_its_thumbnail() {
    let root = Root::new();
    for (name, red) in [("a", 50), ("b", 100), ("c", 150), ("d", 200)] {
        let file = png(300, 100, [red, 9, 9]);
        root.write(&format!("media-pictures/{name}.png"), &file);
    }
    // the first helper breaks off at its first picture, every other one is the program itself
    let (script, first) = (root.0.join("reader"), root.0.join("first"));
    let real = env!("CARGO_BIN_EXE_ultar-files");
    let (first, line) = (first.display(), format!("exec {real} \"$@\""));
    let break_off = format!("if mkdir {first} 2>/dev/null; then kill -SEGV $$; fi");
    std::fs::write(&script, format!("#!/bin/sh\n{break_off}\n{line}\n")).unwrap();
    std::fs::set_permissions(&script, PermissionsExt::from_mode(0o700)).unwrap();
    pictures::read_apart(script);
    let names = ["a.png", "b.png", "none.png", "c.png", "d.png"];
    let names = names.map(str::to_owned).to_vec();
    let made = thumbnails(Arc::new(root.fs()), loc(AreaId::Pictures, &[]), names);
    let made: Vec<_> = made.iter().map(|(_, name, p)| (name, p)).collect();
    let seen: Vec<_> = made.iter().map(|(n, p)| (n.as_str(), p.rgba[0])).collect();
    assert_eq!(seen, [("b.png", 100), ("c.png", 150), ("d.png", 200)]);
    assert!(made.iter().all(|(_, p)| (p.width, p.height) == (96, 32)));
    // the quick look: larger, from a helper of its own; a damaged file shows its facts
    root.write("media-pictures/large.png", &png(2000, 1000, [7, 8, 9]));
    root.write("media-pictures/bad.png", &png(300, 100, [1, 2, 3])[..60]);
    let look = |name| glance::of(&root.fs(), &loc(AreaId::Pictures, &[name]));
    let Glance::Picture(shot) = look("large.png") else {
        panic!("{:?}", look("large.png"));
    };
    assert_eq!((shot.width, shot.height), (PICTURE_EDGE, PICTURE_EDGE / 2));
    assert_eq!(shot.rgba[..4], [7, 8, 9, 255]);
    assert_eq!(look("bad.png"), Glance::Facts);
}
