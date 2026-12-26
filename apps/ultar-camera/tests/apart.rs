//! What lies in the gallery's folders need not be the camera's: a process apart reads it. A photo
//! or a video that ends its reader has no small picture, the others have theirs. (A test of its
//! own: the program of the helper is set once.)
#![allow(clippy::unwrap_used)]

use std::io::Cursor;
use std::time::{Instant, SystemTime};
use ultar_apart::testkit::{StandIn, Start};
use ultar_camera::frame::Frame;
use ultar_camera::gallery::{Kind, Reader, Shot, HELPER};
use ultar_camera::video::Recorder;

#[test]
fn a_shot_that_ends_its_reader_costs_only_its_small_picture() {
    let folder = std::env::temp_dir().join(format!("ultar-camera-apart-{}", std::process::id()));
    let real = env!("CARGO_BIN_EXE_ultar-camera");
    let does = [Start::Dies, Start::Hangs, Start::Hangs, Start::Works];
    let helper = StandIn::new(&folder, real, &does).unwrap();
    HELPER.set(helper.program());
    let frame = Frame::new(320, 240, vec![180; 320 * 240 * 3]).unwrap();
    let jpeg = frame.to_jpeg(90, false).unwrap();
    let shot = |name: &str, kind, bytes: &[u8]| {
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        let when = SystemTime::UNIX_EPOCH;
        Shot { path, kind, when }
    };
    let mut recorder = Recorder::new(Cursor::new(Vec::new()), 320, 240).unwrap();
    recorder.frame(&jpeg).unwrap();
    let film = recorder.finish(1_000_000).unwrap().into_inner();
    let photo = shot("a.jpg", Kind::Photo, &jpeg);
    let video = shot("b.avi", Kind::Video, &film);
    let other = shot("c.jpg", Kind::Photo, b"not a photo");
    let mut reader = Reader::default();
    assert!(reader.thumb(&photo).is_none(), "its reader died");
    // two that never end: the window waits for the second one half as long
    let waits = [(); 2].map(|()| {
        let began = Instant::now();
        assert!(reader.thumb(&photo).is_none(), "its reader hangs");
        began.elapsed()
    });
    assert!(waits[1] < waits[0], "{waits:?}");
    for shot in [&photo, &video] {
        let small = reader.thumb(shot).unwrap();
        assert_eq!((small.width(), small.height()), (96, 72));
        assert!(small.rgba()[0].abs_diff(180) < 4);
    }
    assert!(reader.thumb(&other).is_none());
    assert_eq!(helper.started().len(), 4, "one for all the others");
    let _ = std::fs::remove_dir_all(folder);
}
