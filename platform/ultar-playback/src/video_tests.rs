#![allow(clippy::unwrap_used)]
use super::*;
use crate::fixtures::{mp4_file, wide_files};
use crate::h264::to_annex_b;
use crate::source::Bytes;
use std::sync::Arc;

#[test]
fn an_h264_mp4_gives_its_pictures_in_time() {
    let mut v = VideoStream::open(Bytes(Arc::new(mp4_file(10)))).unwrap();
    assert_eq!(v.size, (64, 48));
    let mut shown = Vec::new();
    while let Some((at, p)) = v.next_picture() {
        assert_eq!((p.width, p.height, p.xrgb.len()), (64, 48, 64 * 48 * 4));
        shown.push((at, p));
    }
    assert!(shown.len() >= 9, "{}", shown.len());
    assert_eq!(shown[1].0, Duration::from_millis(40));
    // the first picture is red, the last one mostly blue (bytes: blue, green, red, x)
    let first = &shown[0].1.xrgb;
    assert!(first[2] > 200 && first[0] < 60, "{:?}", &first[..4]);
    let last = &shown.last().unwrap().1.xrgb;
    assert!(last[0] > last[2], "{:?}", &last[..4]);
}

#[test]
fn a_dvds_film_is_shown_wider_than_its_pixels() {
    for (name, file) in wide_files() {
        let mut v = VideoStream::open(Bytes(Arc::new(file))).unwrap();
        let shown: Vec<_> = std::iter::from_fn(|| v.next_picture()).collect();
        assert_eq!(shown.len(), 50, "{name}: also those held to the end");
        for (_, p) in shown {
            assert_eq!((p.width, p.height, p.shape), (64, 48, (85, 48)), "{name}");
        }
    }
    let mut v = VideoStream::open(Bytes(Arc::new(mp4_file(2)))).unwrap();
    assert_eq!(v.next_picture().unwrap().1.shape, (64, 48));
}

#[test]
fn a_side_a_matroska_file_leaves_out_is_that_of_the_points() {
    const NOTHING: [u8; 4] = [0xEC, 0x82, 0, 0];
    let said = [[0x54, 0xB0, 0x81, 16], [0x54, 0xBA, 0x81, 9]].concat();
    let [_, (_, file)] = wide_files();
    let at = file.windows(8).position(|w| *w == said).unwrap();
    let shape = |sides: [[u8; 4]; 2], unit: u8| {
        let mut file = file.clone();
        file[at..at + 8].copy_from_slice(&sides.concat());
        file[at + 8..at + 12].copy_from_slice(&[0x54, 0xB2, 0x81, unit]);
        let mut v = VideoStream::open(Bytes(Arc::new(file))).unwrap();
        v.next_picture().unwrap().1.shape
    };
    let (wide, high) = ([0x54, 0xB0, 0x81, 85], [0x54, 0xBA, 0x81, 96]);
    assert_eq!(shape([wide, NOTHING], 0), (85, 48));
    assert_eq!(shape([NOTHING, high], 0), (64, 96));
    assert_eq!(shape([NOTHING, NOTHING], 0), (64, 48));
    assert_eq!(shape([wide, high], 4), (64, 48), "in no known measure");
}

#[test]
fn not_an_mp4() {
    assert_eq!(
        VideoStream::open(Bytes(Arc::new(b"not a video".to_vec()))).err(),
        Some(VideoError::NoVideo)
    );
    assert_eq!(to_annex_b(&[0, 0, 0, 2, 9, 9], 4), [0, 0, 0, 1, 9, 9]);
}

#[test]
fn the_pictures_go_on_where_they_are_moved_to() {
    let mut v = VideoStream::open(Bytes(Arc::new(mp4_file(20)))).unwrap();
    assert_eq!(v.duration(), Some(Duration::from_millis(800)));
    // read on a little, then back and forth
    for _ in 0..3 {
        v.next_picture().unwrap();
    }
    v.seek(Duration::from_millis(480));
    let mut times = Vec::new();
    while let Some((at, _)) = v.next_picture() {
        times.push(at);
    }
    // the only key picture is the first one: decoding starts there again and reaches the end
    assert_eq!(times.first(), Some(&Duration::ZERO));
    assert_eq!(times.last(), Some(&Duration::from_millis(760)));
    assert_eq!(v.sample_at(Duration::from_millis(480)), 13);
    assert_eq!(v.sample_at(Duration::from_secs(99)), 20);
}

/// An MP4 file of x264 with three B pictures in a row and a key picture every 20 (`ffmpeg`,
/// 50 pictures of 64×48 at 25 a second, each four steps brighter than the one before).
#[test]
fn pictures_that_refer_to_later_ones_come_in_the_order_of_showing() {
    let file = include_bytes!("testdata/bframes.mp4").to_vec();
    let mut v = VideoStream::open(Bytes(Arc::new(file))).unwrap();
    let shown: Vec<_> = std::iter::from_fn(|| v.next_picture()).collect();
    brighter_each(&shown, 0);
    assert_eq!(shown.len(), 50, "none is lost at the end");
    // moved: from the key picture before it on
    v.seek(Duration::from_millis(1000));
    let shown: Vec<_> = std::iter::from_fn(|| v.next_picture()).collect();
    brighter_each(&shown, 20);
    assert_eq!(shown.len(), 30);
}

/// The pictures of the test files from number `first` on: 40 ms apart, each brighter.
pub(crate) fn brighter_each(shown: &[(Duration, Picture)], first: u32) {
    for (i, (at, p)) in (first..).zip(shown) {
        assert_eq!(at.as_millis(), u128::from(i) * 40, "picture {i}");
        // luma 20 + 4 n in limited range
        let want = (f64::from(4 + 4 * i) * 1.164) as i32;
        let got = i32::from(p.xrgb[(24 * p.width as usize + 32) * 4]);
        assert!((got - want).abs() <= 6, "picture {i}: {got}, not {want}");
    }
}
