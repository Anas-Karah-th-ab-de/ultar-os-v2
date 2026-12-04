#![allow(clippy::unwrap_used)]
use super::*;
use crate::fixtures::mp4_file;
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
