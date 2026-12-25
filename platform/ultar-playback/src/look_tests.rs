//! Colours and turns against films `ffmpeg` made from the same four squares.
#![allow(clippy::unwrap_used)]
use super::*;
use crate::fixtures::{coloured_files, turned_files, wide_files, SQUARES};
use crate::source::Bytes;
use crate::video::VideoStream;
use std::sync::Arc;

fn first(file: Vec<u8>) -> Picture {
    let mut film = VideoStream::open(Bytes(Arc::new(file))).unwrap();
    film.next_picture().unwrap().1
}

/// The colours in the middle of the four quarters, row by row, as numbers of [`SQUARES`].
fn quarters(p: &Picture) -> [Option<usize>; 4] {
    let (w, h) = (p.width as usize, p.height as usize);
    [(1, 1), (3, 1), (1, 3), (3, 3)].map(|(x, y)| {
        let at = (h * y / 4 * w + w * x / 4) * 4;
        let point = [p.xrgb[at + 2], p.xrgb[at + 1], p.xrgb[at]];
        let near = |square: &[u8; 3]| square.iter().zip(&point).all(|(a, b)| a.abs_diff(*b) <= 3);
        SQUARES.iter().position(near)
    })
}

/// `file` with the bytes `new` where `old` stood.
fn with(file: &[u8], old: &[u8], new: &[u8]) -> Vec<u8> {
    let at = file.windows(old.len()).position(|w| w == old).unwrap();
    [&file[..at], new, &file[at + old.len()..]].concat()
}

#[test]
fn colours_come_out_as_they_went_in() {
    for (name, file) in coloured_files() {
        let p = first(file);
        assert_eq!(quarters(&p), [0, 1, 2, 3].map(Some), "{name}");
        assert!(p.xrgb.chunks(4).all(|p| p[3] == 0xFF), "{name}");
    }
}

#[test]
fn a_film_recorded_upright_stands_upright() {
    for (name, file) in turned_files() {
        let p = first(file);
        assert_eq!((p.width, p.height, p.shape), (48, 64, (48, 64)), "{name}");
        assert_eq!(quarters(&p), [2, 0, 3, 1].map(Some), "{name}");
    }
}

#[test]
fn the_files_matrix_turns_and_mirrors() {
    let [(_, mp4), (_, mkv)] = turned_files();
    let words = |m: [i32; 4]| -> Vec<u8> {
        let words = [m[0], m[1], 0, m[2], m[3]].map(|n| n * 65_536);
        words.iter().flat_map(|n| n.to_be_bytes()).collect()
    };
    let cases: [([i32; 4], [usize; 4]); 9] = [
        ([1, 0, 0, 1], [0, 1, 2, 3]),
        ([0, 1, -1, 0], [2, 0, 3, 1]),
        ([-1, 0, 0, -1], [3, 2, 1, 0]),
        ([0, -1, 1, 0], [1, 3, 0, 2]),
        ([-1, 0, 0, 1], [1, 0, 3, 2]),
        ([1, 0, 0, -1], [2, 3, 0, 1]),
        ([0, 1, 1, 0], [0, 2, 1, 3]),
        ([0, -1, -1, 0], [3, 1, 2, 0]),
        // slanted: as it was recorded
        ([1, 1, -1, 1], [0, 1, 2, 3]),
    ];
    for (matrix, squares) in cases {
        let p = first(with(&mp4, &words([0, 1, -1, 0]), &words(matrix)));
        let size = if matrix[0] == 0 { (48, 64) } else { (64, 48) };
        assert_eq!((p.width, p.height), size, "{matrix:?}");
        assert_eq!(quarters(&p), squares.map(Some), "{matrix:?}");
    }
    for (degrees, squares) in [
        (90.0, [1, 3, 0, 2]),
        (-180.0, [3, 2, 1, 0]),
        (180.0, [3, 2, 1, 0]),
        (0.0, [0, 1, 2, 3]),
        (45.0, [0, 1, 2, 3]),
        (f64::NAN, [0, 1, 2, 3]),
    ] {
        let (old, new) = ((-90.0f64).to_be_bytes(), f64::to_be_bytes(degrees));
        let p = first(with(&mkv, &old, &new));
        assert_eq!(quarters(&p), squares.map(Some), "{degrees}");
    }
}

/// A picture of points that all differ, larger than the squares it is turned in.
#[test]
fn every_point_goes_to_its_place() {
    let (w, h) = (70usize, 41usize);
    let xrgb: Vec<u8> = (0..w * h)
        .flat_map(|n| (n as u32).to_le_bytes())
        .collect();
    let along = |n: usize, side: usize, step: i32| if step > 0 { n } else { side - 1 - n };
    for (s, t) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        for lying in [false, true] {
            let matrix = if lying { [0, s, t, 0] } else { [s, 0, 0, t] };
            let turned = Turn::of_matrix(matrix).turned(Picture {
                width: 70,
                height: 41,
                shape: (140, 41),
                xrgb: xrgb.clone(),
            });
            let (size, shape) = match lying {
                true => ((41, 70), (41, 140)),
                false => ((70, 41), (140, 41)),
            };
            assert_eq!((turned.width, turned.height), size);
            assert_eq!(turned.shape, shape);
            for (at, point) in turned.xrgb.chunks(4).enumerate() {
                let from = u32::from_le_bytes(point.try_into().unwrap()) as usize;
                let (x, y) = (from % w, from / w);
                let place = match lying {
                    true => (along(y, h, t), along(x, w, s)),
                    false => (along(x, w, s), along(y, h, t)),
                };
                let at = (at % size.0 as usize, at / size.0 as usize);
                assert_eq!(place, at, "{matrix:?}: {from}");
            }
        }
    }
}

/// An MP4 file whose stream says nothing about its points says it in its track's head; what the
/// stream says goes before it.
#[test]
fn the_head_of_the_track_gives_the_shape_when_the_stream_is_silent() {
    let sides = |w: u32, h: u32| [(w << 16).to_be_bytes(), (h << 16).to_be_bytes()].concat();
    let [(_, turned), _] = turned_files();
    let p = first(with(&turned, &sides(64, 48), &sides(85, 48)));
    assert_eq!((p.width, p.height, p.shape), (48, 64, (48, 85)));
    let p = first(with(&turned, &sides(64, 48), &sides(0, 0)));
    assert_eq!(p.shape, (48, 64));
    let [(_, wide), _] = wide_files();
    let at = wide.windows(4).position(|w| w == b"tkhd").unwrap() + 80;
    let mut wide = wide;
    wide[at..at + 8].copy_from_slice(&sides(64, 48));
    assert_eq!(first(wide).shape, (85, 48));
}

/// Planes with room behind every row, as the decoder has them.
struct Planes {
    size: (usize, usize),
    room: usize,
    data: [Vec<u8>; 3],
}

impl Planes {
    /// Blocks of `block` × `block` points of one brightness, of twice that of one colour.
    fn blocks(size: (usize, usize), block: usize, room: usize) -> Planes {
        let plane = |w: usize, h: usize, seed: usize| -> Vec<u8> {
            let point = |x: usize, y: usize| match x {
                x if x < w => ((x / block * 7 + y / block * 31 + seed) % 200 + 20) as u8,
                _ => 255,
            };
            let rows = (0..h).flat_map(|y| (0..w + room).map(move |x| (x, y)));
            rows.map(|(x, y)| point(x, y)).collect()
        };
        let (w, h) = size;
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        Planes {
            size,
            room,
            data: [plane(w, h, 0), plane(cw, ch, 50), plane(cw, ch, 90)],
        }
    }
}

impl YUVSource for Planes {
    fn dimensions(&self) -> (usize, usize) {
        self.size
    }
    fn strides(&self) -> (usize, usize, usize) {
        let colour = self.size.0.div_ceil(2) + self.room;
        (self.size.0 + self.room, colour, colour)
    }
    fn y(&self) -> &[u8] {
        &self.data[0]
    }
    fn u(&self) -> &[u8] {
        &self.data[1]
    }
    fn v(&self) -> &[u8] {
        &self.data[2]
    }
}

#[test]
fn full_hd_keeps_its_points_and_more_is_halved() {
    let look = Look::default();
    let hd = look.picture(&Planes::blocks((1920, 8), 1, 32));
    assert_eq!((hd.width, hd.height), (1920, 8));
    let large = look.picture(&Planes::blocks((3840, 16), 2, 0));
    assert_eq!((large.width, large.height), (1920, 8));
    assert_eq!(large.shape, (3840, 16));
    assert!(
        large.xrgb == hd.xrgb,
        "every second point of every second row"
    );
    // odd sides: the last column and the last row are there
    let odd = look.picture(&Planes::blocks((5, 3), 1, 3));
    assert_eq!(odd.xrgb.len(), 5 * 3 * 4);
    assert!(odd.xrgb.chunks(4).all(|p| p[3] == 0xFF));
}
