#![allow(clippy::unwrap_used)]
use super::*;
use crate::source::Bytes;
use crate::text::{Line, Track};
use crate::video::tests::brighter_each;
use crate::video::VideoStream;
use crate::Effort;
use std::sync::Arc;

/// `ffmpeg`: the pictures of `bframes.mp4`, an Arabic `S_TEXT/UTF8` and an English
/// `S_TEXT/ASS` track, clusters of at most 700 ms.
const FILE: &[u8] = include_bytes!("testdata/bframes.mkv");

fn source(data: Vec<u8>) -> Source {
    Source::from(Bytes(Arc::new(data)))
}

fn all_tracks(data: Vec<u8>, stop: bool) -> Vec<Subtitles> {
    let effort = Effort::default();
    if stop {
        effort.stop();
    }
    subtitle_tracks(&source(data), &effort)
}

/// The text tracks alone.
fn tracks(data: Vec<u8>) -> Vec<Track> {
    let text = |t| match t {
        Subtitles::Text(track) => Some(track),
        Subtitles::Pictures(_) => None,
    };
    let all = all_tracks(data, false);
    all.into_iter().filter_map(text).collect()
}

/// An element with a size of eight bytes.
fn el(id: u32, content: &[u8]) -> Vec<u8> {
    let id = id.to_be_bytes();
    let skip = id.iter().take_while(|b| **b == 0).count();
    let mut out = id[skip..].to_vec();
    out.push(0x01);
    out.extend_from_slice(&(content.len() as u64).to_be_bytes()[1..]);
    out.extend_from_slice(content);
    out
}

/// The entry of the subtitle track `number` of `codec` (more of its parts in `more`).
pub(crate) fn entry(number: u8, codec: &str, more: &[u8]) -> Vec<u8> {
    let mut entry = el(TRACK_NUMBER, &[number]);
    entry.extend(el(TRACK_TYPE, &[0x11]));
    entry.extend(el(CODEC_ID, codec.as_bytes()));
    entry.extend_from_slice(more);
    el(TRACK_ENTRY, &entry)
}

/// A file with the tracks of `entries` and the clusters `clusters`.
pub(crate) fn file(entries: &[Vec<u8>], clusters: &[Vec<u8>]) -> Vec<u8> {
    let mut segment = el(TRACKS, &entries.concat());
    segment.extend(clusters.concat());
    let mut file = el(EBML, &[]);
    file.extend(el(SEGMENT, &segment));
    file
}

/// A file with one text track.
fn text_file(codec: &str, more: &[u8], clusters: &[Vec<u8>]) -> Vec<u8> {
    file(&[entry(1, codec, more)], clusters)
}

/// A block of the track 1.
fn block(ticks: i16, text: &[u8]) -> Vec<u8> {
    of_track(1, ticks, text)
}

/// A block of the track `number`.
pub(crate) fn of_track(number: u8, ticks: i16, text: &[u8]) -> Vec<u8> {
    let mut b = vec![0x80 | number];
    b.extend_from_slice(&ticks.to_be_bytes());
    b.push(0x80);
    b.extend_from_slice(text);
    b
}

fn group(ticks: i16, length: u8, text: &[u8]) -> Vec<u8> {
    let mut g = el(BLOCK, &block(ticks, text));
    g.extend(el(BLOCK_DURATION, &[length]));
    el(BLOCK_GROUP, &g)
}

pub(crate) fn cluster(ticks: u16, blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut c = el(CLUSTER_TIME, &ticks.to_be_bytes());
    c.extend(blocks.concat());
    el(CLUSTER, &c)
}

/// A block that stands alone.
pub(crate) fn simple(block: &[u8]) -> Vec<u8> {
    el(SIMPLE_BLOCK, block)
}

/// The part of a track's entry that says how its blocks are packed (0: zlib, 3: `settings` was
/// left out of each).
pub(crate) fn packed(algo: u8, settings: &[u8]) -> Vec<u8> {
    let mut c = el(COMPRESSION_ALGO, &[algo]);
    c.extend(el(COMPRESSION_SETTINGS, settings));
    el(ENCODINGS, &el(ENCODING, &el(COMPRESSION, &c)))
}

fn seen(t: &Track) -> Vec<(u128, u128, &str)> {
    let line = |l: &Line| (l.from.as_millis(), l.to.as_millis());
    let mut out = Vec::new();
    for l in &t.lines {
        let (from, to) = line(l);
        out.push((from, to, l.text.as_str()));
    }
    out
}

#[test]
fn the_pictures_of_a_matroska_file_come_in_the_order_of_showing() {
    let mut v = VideoStream::open(source(FILE.to_vec())).unwrap();
    assert_eq!(v.size, (64, 48));
    assert_eq!(v.duration().map(|d| d.as_millis()), Some(2000));
    let shown: Vec<_> = std::iter::from_fn(|| v.next_picture()).collect();
    brighter_each(&shown, 0);
    assert_eq!(shown.len(), 50);
    // moved forward and back: from a key picture (0, 800 or 1600 ms) at or before the place on
    for (to, first) in [(1700, 40), (900, 20), (30, 0)] {
        v.seek(Duration::from_millis(to));
        let shown: Vec<_> = std::iter::from_fn(|| v.next_picture()).collect();
        assert!(shown[0].0 <= Duration::from_millis(to), "{to}");
        let n = u32::try_from(shown[0].0.as_millis() / 40).unwrap();
        assert!(n <= first && n % 20 == 0, "from {n}, not a key picture");
        brighter_each(&shown, n);
    }
}

#[test]
fn both_text_tracks_become_lines_in_time() {
    let t = tracks(FILE.to_vec());
    assert_eq!(t.len(), 2);
    assert_eq!(
        (t[0].language.as_str(), t[1].language.as_str()),
        ("ara", "eng")
    );
    let first = [(200, 900, "مرحبا\nبكم"), (1000, 1500, "<i>Second</i>")];
    assert_eq!(seen(&t[0]), first);
    assert_eq!(seen(&t[1]), [(500, 1200, "{\\an8}One,\ntwo")]);
}

#[test]
fn a_webm_file_names_its_codec_and_gives_its_text() {
    let file = include_bytes!("testdata/vp9.webm").to_vec();
    let opened = VideoStream::open(source(file.clone()));
    assert_eq!(opened.err(), Some(VideoError::Codec("VP9".into())));
    let t = tracks(file);
    assert_eq!(t.len(), 1);
    assert!(t[0].lines[0].text.contains("مرحبا"));
}

#[test]
fn lines_without_a_length_packed_text_and_live_files() {
    let c = [cluster(
        1000,
        &[
            el(SIMPLE_BLOCK, &block(0, b"one")),
            el(SIMPLE_BLOCK, &block(500, b"two")),
            group(600, 100, b""),
        ],
    )];
    let t = tracks(text_file("S_TEXT/UTF8", &[], &c));
    // the next line ends one without a length, the last one ends after five seconds
    assert_eq!(seen(&t[0]), [(1000, 1500, "one"), (1500, 6500, "two")]);
    assert_eq!(t[0].language, "eng", "the format's default");
    // zlib and stripped first bytes
    let zlib = miniz_oxide::deflate::compress_to_vec_zlib(b"packed", 6);
    let c = [cluster(0, &[group(0, 100, &zlib)])];
    let t = tracks(text_file("S_TEXT/UTF8", &packed(0, &[]), &c));
    assert_eq!(seen(&t[0]), [(0, 100, "packed")]);
    let c = [cluster(0, &[group(0, 100, b"rest")])];
    let t = tracks(text_file("S_TEXT/UTF8", &packed(3, b"the "), &c));
    assert_eq!(seen(&t[0]), [(0, 100, "the rest")]);
    assert!(tracks(text_file("S_TEXT/UTF8", &packed(9, &[]), &c)).is_empty());
    // a live recording: segment and clusters without a size
    let mut live = text_file("S_TEXT/UTF8", &[], &[]);
    let open = |file: &mut Vec<u8>, blocks: &[Vec<u8>]| {
        file.extend_from_slice(&CLUSTER.to_be_bytes());
        file.push(0xFF);
        file.extend(blocks.concat());
    };
    let at = live.windows(4).position(|w| w == SEGMENT.to_be_bytes());
    let size = at.unwrap() + 4..at.unwrap() + 12;
    live[size].copy_from_slice(&[1, 255, 255, 255, 255, 255, 255, 255]);
    open(&mut live, &[el(CLUSTER_TIME, &[0]), group(0, 50, b"a")]);
    open(&mut live, &[el(CLUSTER_TIME, &[100]), group(0, 50, b"b")]);
    assert_eq!(seen(&tracks(live)[0]), [(0, 50, "a"), (100, 150, "b")]);
}

#[test]
fn damaged_files_end_early_and_never_panic() {
    assert!(tracks(Vec::new()).is_empty());
    assert!(tracks(b"not matroska".to_vec()).is_empty());
    let stopped = all_tracks(FILE.to_vec(), true);
    assert!(stopped.is_empty(), "stopped");
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    for round in 0..400 {
        let mut data = FILE.to_vec();
        if round % 4 == 0 {
            data.truncate(random() % data.len());
        }
        for _ in 0..(round % 8) {
            let at = random() % data.len().max(1);
            if let Some(b) = data.get_mut(at) {
                *b = random() as u8;
            }
        }
        let _ = tracks(data.clone());
        if let Ok(mut v) = VideoStream::open(source(data)) {
            let mut n = 0;
            while v.next_picture().is_some() && n < 200 {
                n += 1;
            }
            v.seek(Duration::from_millis(900));
            let _ = v.next_picture();
        }
    }
}
