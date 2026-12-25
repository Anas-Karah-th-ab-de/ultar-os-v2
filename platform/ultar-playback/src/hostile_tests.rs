//! Subtitle files made to keep a processor busy (N-143): the search for all tracks of a film ends
//! when its sum of work is spent, and what was found until then counts. Without the sum each of
//! these files takes minutes (one ten times as large: hours).

#![allow(clippy::unwrap_used)]

use crate::fixtures::subtitles::{bare, blu_ray, dvd, idx, sub, Spots};
use crate::mkv::tests::{cluster, entry, file, of_track, packed, simple};
use crate::mkv::{subtitle_tracks, Subtitles};
use crate::pictures::{idx_tracks, sub_track};
use crate::source::{Bytes, Source};
use crate::text::MAX_BYTES;
use crate::Effort;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn source(data: Vec<u8>) -> Source {
    Source::from(Bytes(Arc::new(data)))
}

/// The smallest packet of a `.sub` file, and it is nobody's.
const NOBODYS: [u8; 6] = [0, 0, 1, 0xBE, 0, 0];

/// Runs `search` with work for 20 ms: it must use it up, and not go on for long after that.
fn cut_short<T>(search: impl FnOnce(&Effort) -> T) -> T {
    let (effort, began) = (Effort::new(Duration::from_millis(20)), Instant::now());
    let found = search(&effort);
    assert!(effort.is_spent());
    let took = began.elapsed();
    assert!(took < Duration::from_secs(10), "went on for {took:?}");
    found
}

fn deflated(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// A picture that does not pack well.
fn noise(width: u16, height: u16) -> Spots {
    let mut noise = Spots::framed(width, height);
    for (i, colour) in noise.colours.iter_mut().enumerate() {
        *colour = (i * 7 % 13 % 4) as u8;
    }
    noise
}

/// A block of the track `number` that stands alone.
fn one(number: u8, ticks: i16, data: &[u8]) -> Vec<u8> {
    simple(&of_track(number, ticks, data))
}

/// A Matroska file: a track of plain text, the others of `codecs` packed with zlib.
fn film(codecs: &[&str], clusters: &[Vec<u8>]) -> Source {
    let mut entries = vec![entry(1, "S_TEXT/UTF8", &[])];
    for (codec, number) in codecs.iter().zip(2..) {
        entries.push(entry(number, codec, &packed(0, &[])));
    }
    source(file(&entries, clusters))
}

/// Every line of every language begins before a megabyte of packets that are nobody's: the walk
/// goes through all of them each time.
#[test]
fn an_index_that_names_the_same_place_over_and_over_ends() {
    let line = dvd(&Spots::framed(8, 4), (0, 0), Some(88));
    let (mut packets, places) = sub(&[(0, 0, line)]);
    let hole = packets.len() as u64;
    packets.extend(NOBODYS.repeat(200_000));
    let packets = source(packets);
    let again: Vec<(u32, u64)> = (0..500).map(|n| (n, hole)).collect();
    let index = idx(
        (720, 576),
        &[("de", 0, &[(1000, places[0])]), ("ar", 1, &again)],
    );
    let tracks = cut_short(|effort| idx_tracks(&index, &packets, effort));
    let names: Vec<_> = tracks.iter().map(|t| t.language.as_str()).collect();
    assert_eq!(names, ["de"], "what came before is there");
    assert!(tracks[0].draw(0).is_some());
}

/// More tracks do not buy more time: as many lines are found of eight languages as of 32.
#[test]
fn all_tracks_draw_on_one_sum() {
    let (packets, places) = sub(&[(0, 0, dvd(&noise(200, 60), (0, 0), Some(88)))]);
    let packets = source(packets);
    let lines: Vec<(u32, u64)> = (0..2000).map(|n| (n, places[0])).collect();
    let found = |languages: usize| {
        let index = idx((720, 576), &vec![("de", 0, lines.as_slice()); languages]);
        let tracks = cut_short(|effort| idx_tracks(&index, &packets, effort));
        tracks.iter().map(|t| t.len()).sum::<usize>()
    };
    let (few, many) = (found(8), found(32));
    assert_eq!(few, many);
    let some = 2000..8 * 2000;
    assert!(some.contains(&few), "{few}: more than one track, not all");
}

/// Without an index every packet with a time may begin a line; here none ever ends.
#[test]
fn lines_without_an_end_do_not_keep_the_search_going() {
    // two bytes that say "65 535 bytes follow", then a hundred packets that are nobody's
    let mut begins = vec![0, 0, 1, 0xBD, 0, 11, 0x81, 0x80, 5, 0x21, 0, 1, 0, 1, 0x20];
    begins.extend([0xFF, 0xFF]);
    begins.extend(NOBODYS.repeat(100));
    let packets = source(begins.repeat(2_200));
    assert_eq!(cut_short(|effort| sub_track(&packets, effort)), None);
}

/// Two million empty elements between two lines.
#[test]
fn a_film_of_countless_tiny_parts_ends_early() {
    let parts = [0xEC, 0x80].repeat(2 << 20);
    let blocks = [one(1, 0, b"before"), parts, one(1, 9, b"behind")];
    let film = film(&[], &[cluster(0, &blocks)]);
    let found = cut_short(|effort| subtitle_tracks(&film, effort));
    let [Subtitles::Text(track)] = found.as_slice() else {
        panic!("{found:?}");
    };
    let lines = track.lines.iter().map(|l| l.text.as_str());
    assert_eq!(lines.collect::<Vec<_>>(), ["before"]);
}

/// Four kilobytes that unpack to four megabytes, a hundred times for each of three tracks.
#[test]
fn a_film_full_of_packed_nothing_ends_and_keeps_its_good_track() {
    let bomb = deflated(&vec![0; 4 << 20]);
    let mut blocks = vec![one(1, 0, b"good")];
    blocks.extend((0..300).map(|n| one(2 + (n % 3) as u8, n, &bomb)));
    let film = film(&["S_VOBSUB"; 3], &[cluster(0, &blocks)]);
    let found = cut_short(|effort| subtitle_tracks(&film, effort));
    let [Subtitles::Text(good)] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(good.lines[0].text, "good");
}

/// A twentieth of a film of three hours – 24 pictures and 1200 pieces of sound a second, 32
/// tracks of 1500 packed lines – with a fortieth of the sum.
#[test]
fn a_long_film_with_many_tracks_is_found_whole() {
    let line = dvd(&noise(150, 50), (0, 0), Some(88));
    assert!(line.len() > 3500, "{} bytes", line.len());
    let line = deflated(&line);
    let sound = one(40, 0, &[0; 8]).repeat(1224);
    let mut clusters = Vec::new();
    for second in 0..540u16 {
        let mut blocks = vec![sound.clone()];
        let shown = (2..34u8).filter(|n| (second + u16::from(*n)) % 7 == 0);
        blocks.extend(shown.map(|n| one(n, 0, &line)));
        clusters.push(cluster(second * 100, &blocks));
    }
    let film = film(&["S_VOBSUB"; 32], &clusters);
    let effort = Effort::new(Duration::from_millis(250));
    let found = subtitle_tracks(&film, &effort);
    assert!(!effort.is_spent(), "{} tracks", found.len());
    assert_eq!(found.len(), 32);
    for track in &found {
        let Subtitles::Pictures(track) = track else {
            panic!("{track:?}");
        };
        assert!(track.len() >= 77, "{} lines", track.len());
    }
}

/// The lines of a text track take no more memory than an unpacked one's may.
#[test]
fn packed_text_does_not_fill_the_memory() {
    let line = deflated(&vec![b'x'; 16 << 10]);
    let blocks: Vec<_> = (0..2000).map(|n| one(2, n, &line)).collect();
    let film = film(&["S_TEXT/UTF8"], &[cluster(0, &blocks)]);
    let found = subtitle_tracks(&film, &Effort::default());
    let [Subtitles::Text(track)] = found.as_slice() else {
        panic!("{} tracks", found.len());
    };
    let held: usize = track.lines.iter().map(|l| l.text.len()).sum();
    assert!(held as u64 <= MAX_BYTES && held > 1 << 20, "{held} bytes");
}

/// A line that lies behind sixty display sets of four megabytes is not drawn; one that begins
/// its own epoch is.
#[test]
fn a_line_that_takes_too_much_work_is_not_drawn() {
    let spots = Spots::framed(9, 5);
    let set = blu_ray((1920, 1080), Some((&spots, (3, 7))));
    let mut later = set.clone();
    later[0].1[7] = 0;
    let heavy = [bare(&later), bare(&vec![(0x17, vec![0; 65_000]); 60])].concat();
    let (first, heavy) = (deflated(&bare(&set)), deflated(&heavy));
    let mut blocks = vec![one(2, 0, &first)];
    blocks.extend((1..60).map(|n| one(2, n * 100, &heavy)));
    let film = film(&["S_HDMV/PGS"], &[cluster(0, &blocks)]);
    let found = subtitle_tracks(&film, &Effort::default());
    let [Subtitles::Pictures(track)] = found.as_slice() else {
        panic!("{found:?}");
    };
    let whole = track.draw(0);
    assert!(whole.is_some());
    assert_eq!(track.draw(1), whole, "each alone is fine");
    assert_eq!(track.draw(59), None);
}
