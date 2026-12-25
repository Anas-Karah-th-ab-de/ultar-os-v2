#![allow(clippy::unwrap_used)]
use super::*;
use crate::fixtures::subtitles::{blu_ray, dvd, idx, sub, sup, Spots};
use crate::source::Bytes;
use std::sync::Arc;
use ultar_subpictures::MAX_PIXELS;

const WHITE: [u8; 4] = [255, 255, 255, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

fn source(data: Vec<u8>) -> Source {
    Source::from(Bytes(Arc::new(data)))
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The colour of the picture at a place of its own.
fn at(patch: &Patch, x: u32, y: u32) -> [u8; 4] {
    let from = ((y * patch.width + x) * 4) as usize;
    patch.bgra[from..from + 4].try_into().unwrap()
}

/// The one picture of `drawn`: a black frame, white in its first half, red in the second.
fn is_framed(drawn: &Drawn, place: (u32, u32), size: (u32, u32), red: [u8; 4]) {
    let [patch] = drawn.patches.as_slice() else {
        panic!("{} pictures", drawn.patches.len());
    };
    assert_eq!((patch.x, patch.y), place);
    assert_eq!((patch.width, patch.height), size);
    assert_eq!(patch.bgra.len() as u32, size.0 * size.1 * 4);
    for y in 0..size.1 {
        for x in 0..size.0 {
            let edge = x == 0 || y == 0 || x + 1 == size.0 || y + 1 == size.1;
            let wanted = match edge {
                true => BLACK,
                false if x < size.0 / 2 => WHITE,
                false => red,
            };
            let seen = at(patch, x, y);
            let near = seen.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 2);
            assert!(near, "{x} {y}: {seen:?}, not {wanted:?}");
        }
    }
}

fn blu_ray_file() -> Vec<u8> {
    let (wide, small) = (Spots::framed(700, 40), Spots::framed(9, 5));
    let canvas = (1920, 1080);
    sup(&[
        (1000, blu_ray(canvas, Some((&wide, (610, 980))))),
        (2500, blu_ray(canvas, None)),
        (4000, blu_ray(canvas, Some((&small, (3, 7))))),
        (5000, blu_ray(canvas, Some((&wide, (0, 0))))),
    ])
}

#[test]
fn a_blu_rays_lines_are_shown_in_their_time_and_place() {
    let track = sup_track(&source(blu_ray_file()), &Effort::default()).unwrap();
    assert_eq!(track.len(), 3, "the set that clears the screen is no line");
    for (now, wanted) in [
        (0, None),
        (999, None),
        (1000, Some((1000, 2500))),
        (2499, Some((1000, 2500))),
        (2500, None),
        (4000, Some((4000, 5000))),
        // the last one has no end of its own
        (9999, Some((5000, 10_000))),
        (10_000, None),
    ] {
        let time = track.at(ms(now)).and_then(|n| track.time(n));
        assert_eq!(time, wanted.map(|(a, b)| (ms(a), ms(b))), "at {now}");
    }
    let red = [0, 0, 255, 128];
    let drawn = track.draw(track.at(ms(1000)).unwrap()).unwrap();
    assert_eq!(drawn.canvas, (1920, 1080));
    is_framed(&drawn, (610, 980), (700, 40), red);
    let drawn = track.draw(track.at(ms(4500)).unwrap()).unwrap();
    is_framed(&drawn, (3, 7), (9, 5), red);
    assert_eq!(track.draw(1), None, "a cleared screen");
    assert_eq!(track.draw(99), None);
}

/// A line of a Blu-ray stays until a later set clears it, one of a DVD without an end of its own
/// not for ever.
#[test]
fn a_line_stays_as_long_as_its_disc_says() {
    let spots = Spots::framed(9, 5);
    let canvas = (1920, 1080);
    let sets = [
        (1000, blu_ray(canvas, Some((&spots, (3, 7))))),
        (91_000, blu_ray(canvas, None)),
    ];
    let track = sup_track(&source(sup(&sets)), &Effort::default()).unwrap();
    assert_eq!(track.time(0), Some((ms(1000), ms(91_000))));
    let line = |stop| dvd(&spots, (3, 7), stop);
    let (packets, places) = sub(&[(0, 0, line(None)), (0, 0, line(Some(879)))]);
    let lines = [(1000, places[0]), (91_000, places[1])];
    let index = idx((720, 576), &[("de", 0, &lines)]);
    let track = &idx_tracks(&index, &source(packets), &Effort::default())[0];
    assert_eq!(track.time(0), Some((ms(1000), ms(6000))));
    assert_eq!(track.time(1).unwrap().1.as_secs(), 101);
}

/// The packets of two languages stand between each other's: each line is put together from its own.
#[test]
fn packets_of_other_languages_are_left_out() {
    let spots = |step: usize| {
        let mut spots = Spots::framed(200, 60);
        for (i, colour) in spots.colours.iter_mut().enumerate() {
            *colour = (i * step % 13 % 4) as u8;
        }
        spots
    };
    let lines = [7, 5].map(|step| dvd(&spots(step), (0, 0), None));
    let alone = |number: u8| sub(&[(number, 0, lines[usize::from(number)].clone())]).0;
    let (first, second) = (alone(0), alone(1));
    assert!(
        first.len().min(second.len()) >= 2 * 2048,
        "more than one packet each"
    );
    let mut packs = [first.chunks(2048), second.chunks(2048)];
    let mut mixed = Vec::new();
    while mixed.len() < first.len() + second.len() {
        for pack in &mut packs {
            mixed.extend_from_slice(pack.next().unwrap_or_default());
        }
    }
    let index = idx((720, 576), &[("de", 0, &[(0, 0)]), ("ar", 1, &[(0, 2048)])]);
    let tracks = idx_tracks(&index, &source(mixed), &Effort::default());
    for (track, line) in tracks.iter().zip(&lines) {
        let whole = vobsub::draw(line, &vobsub::Head::read(&index));
        assert!(whole.is_some() && track.draw(0) == whole, "{track:?}");
    }
    assert_eq!(tracks.len(), 2);
}

/// A later set of an epoch names only what is new: the object comes from the set before it.
#[test]
fn an_object_stays_for_the_whole_epoch() {
    let spots = Spots::framed(8, 4);
    let first = blu_ray((720, 480), Some((&spots, (10, 10))));
    // the same object somewhere else, and only its middle: no object, no palette
    let mut moved = first[0].1.clone();
    moved[7] = 0;
    moved[14] = 0x80;
    moved[15..19].copy_from_slice(&[0, 50, 0, 60]);
    moved.extend([0, 1, 0, 1, 0, 6, 0, 2]);
    let file = sup(&[(0, first), (1000, vec![(0x16, moved), (0x80, vec![])])]);
    let track = sup_track(&source(file), &Effort::default()).unwrap();
    let drawn = track.draw(track.at(ms(1000)).unwrap()).unwrap();
    let patch = &drawn.patches[0];
    assert_eq!(
        (patch.x, patch.y, patch.width, patch.height),
        (50, 60, 6, 2)
    );
    assert_eq!((at(patch, 0, 0), at(patch, 5, 1)[3]), (WHITE, 128));
}

#[test]
fn a_dvds_lines_come_out_of_their_packets() {
    let (wide, small) = (Spots::framed(601, 61), Spots::framed(8, 4));
    // longer than one packet: the noise does not pack well
    let mut noise = Spots::framed(200, 60);
    for (i, colour) in noise.colours.iter_mut().enumerate() {
        *colour = (i * 7 % 13 % 4) as u8;
    }
    let long = dvd(&noise, (10, 20), Some(88));
    assert!(long.len() > 4000, "{} bytes", long.len());
    let (packets, places) = sub(&[
        (0, 1000, dvd(&wide, (60, 500), Some(176))),
        (1, 1000, dvd(&small, (0, 0), None)),
        (0, 7000, long),
        (1, 9000, dvd(&small, (5, 6), Some(88))),
    ]);
    let index = idx(
        (720, 576),
        &[
            ("de", 0, &[(1000, places[0]), (7000, places[2])]),
            ("ar", 1, &[(1000, places[1]), (9000, places[3])]),
        ],
    );
    let file = source(packets);
    let tracks = idx_tracks(&index, &file, &Effort::default());
    let names: Vec<&str> = tracks.iter().map(|t| t.language.as_str()).collect();
    assert_eq!(names, ["de", "ar"]);
    let (german, arabic) = (&tracks[0], &tracks[1]);
    // 176 steps of 1024/90 000 s are two seconds
    let (from, to) = german.time(german.at(ms(1500)).unwrap()).unwrap();
    assert_eq!((from, to.as_millis()), (ms(1000), 3002));
    let red = [0, 0, 255, 255];
    let drawn = german.draw(0).unwrap();
    assert_eq!(drawn.canvas, (720, 576));
    is_framed(&drawn, (60, 500), (601, 61), red);
    let patch = &german.draw(1).unwrap().patches[0];
    for (i, colour) in noise.colours.iter().enumerate() {
        let wanted = [[0, 0, 0, 0], WHITE, BLACK, red][usize::from(*colour)];
        assert_eq!(at(patch, i as u32 % 200, i as u32 / 200), wanted, "{i}");
    }
    // without an end of its own a line stays five seconds
    assert_eq!(arabic.time(0), Some((ms(1000), ms(6000))));
    is_framed(&arabic.draw(1).unwrap(), (5, 6), (8, 4), red);
    // without its text: the first language, in greys
    let alone = sub_track(&file, &Effort::default()).unwrap();
    assert_eq!((alone.len(), alone.time(0)), (2, german.time(0)));
    let patch = &alone.draw(0).unwrap().patches[0];
    assert_eq!((patch.x, patch.y), (60, 500));
    assert_eq!(at(patch, 1, 1), [17, 17, 17, 255]);
}

#[test]
fn what_is_no_subtitle_file_gives_nothing() {
    for data in [
        vec![],
        b"PG".to_vec(),
        vec![0; 4096],
        b"no subtitles".to_vec(),
    ] {
        let (file, effort) = (source(data), Effort::default());
        assert!(sup_track(&file, &effort).is_none());
        assert!(sub_track(&file, &effort).is_none());
        let index = idx((720, 576), &[("de", 0, &[(0, 0), (1, u64::MAX)])]);
        assert!(idx_tracks(&index, &file, &effort).is_empty());
    }
    let effort = Effort::default();
    effort.stop();
    assert!(sup_track(&source(blu_ray_file()), &effort).is_none());
}

/// Pictures that claim more than a film can show are not drawn, and cost nothing.
#[test]
fn sizes_are_looked_at_before_anything_is_drawn() {
    let spots = Spots::framed(8, 4);
    let set = |change: &dyn Fn(&mut Vec<Vec<u8>>)| {
        let pieces = blu_ray((720, 480), Some((&spots, (0, 0))));
        let mut contents: Vec<Vec<u8>> = pieces.iter().map(|p| p.1.clone()).collect();
        change(&mut contents);
        let pieces = pieces.iter().map(|p| p.0).zip(contents).collect();
        let track = sup_track(&source(sup(&[(0, pieces)])), &Effort::default()).unwrap();
        track.draw(0)
    };
    assert!(set(&|_| {}).is_some());
    // an object of 65 535 × 65 535, one of no height, a canvas beyond every film
    assert_eq!(set(&|c| c[2][7..11].fill(0xFF)), None);
    assert_eq!(set(&|c| c[2][9..11].fill(0)), None);
    assert_eq!(set(&|c| c[0][0] = 0xFF), None);
    // a palette or an object that never came
    assert_eq!(set(&|c| c[0][9] = 5), None);
    assert_eq!(set(&|c| c[0][12] = 5), None);
}

/// Files with a few changed bytes, and cut ones: never a crash, never more than the limits.
#[test]
fn damaged_files_never_crash() {
    let spots = Spots::framed(60, 20);
    let (packets, places) = sub(&[
        (0, 0, dvd(&spots, (1, 2), Some(88))),
        (0, 3000, dvd(&spots, (3, 4), None)),
    ]);
    let index = idx(
        (720, 576),
        &[("de", 0, &[(0, places[0]), (3000, places[1])])],
    );
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below.max(1) as u64) as usize
    };
    let mut drawn = 0;
    for round in 0..600 {
        let whole = if round % 2 == 0 {
            blu_ray_file()
        } else {
            packets.clone()
        };
        let mut data = whole;
        for _ in 0..=random(4) {
            let at = random(data.len());
            data[at] = random(256) as u8;
        }
        data.truncate(
            data.len()
                - if round % 3 == 0 {
                    random(data.len())
                } else {
                    0
                },
        );
        let file = source(data);
        let mut tracks = idx_tracks(&index, &file, &Effort::default());
        tracks.extend(sup_track(&file, &Effort::default()));
        tracks.extend(sub_track(&file, &Effort::default()));
        for track in tracks {
            for n in 0..track.lines.len().min(8) {
                let Some(shown) = track.draw(n) else { continue };
                drawn += 1;
                for p in &shown.patches {
                    let pixels = p.width as usize * p.height as usize;
                    assert!(pixels <= MAX_PIXELS && p.bgra.len() == pixels * 4);
                }
            }
        }
    }
    assert!(
        drawn > 500,
        "only {drawn} pictures: the damage is too large to mean anything"
    );
}

/// `ffmpeg` packed and wrote it: the pictures of `bframes.mkv`, the same lines as a German track
/// of a Blu-ray and, coded by `ffmpeg` itself, as an Arabic one of a DVD.
const FILM: &[u8] = include_bytes!("../testdata/pictures.mkv");

#[test]
fn both_kinds_come_out_of_a_matroska_file() {
    let found = crate::mkv::subtitle_tracks(&source(FILM.to_vec()), &Effort::default());
    let tracks: Vec<Track> = found
        .into_iter()
        .map(|t| match t {
            crate::mkv::Subtitles::Pictures(track) => track,
            other => panic!("{other:?}"),
        })
        .collect();
    let names: Vec<&str> = tracks.iter().map(|t| t.language.as_str()).collect();
    assert_eq!(names, ["ger", "ara"]);
    // (the red of a film this small is a DVD's; ffmpeg shows the same 233)
    for (track, red) in tracks.iter().zip([[2, 0, 233, 128], [0, 0, 255, 136]]) {
        let shown = |now| track.at(ms(now)).map(|n| track.draw(n).unwrap());
        assert!(shown(199).is_none(), "{track:?}");
        let wide = shown(200).unwrap();
        assert_eq!(wide.canvas, (64, 48));
        is_framed(&wide, (12, 36), (40, 9), red);
        is_framed(&shown(1500).unwrap(), (3, 7), (9, 5), red);
    }
    // the Blu-ray's track clears the screen; the lines of the other one name no end: they stay
    // until the next one, the last one for a while
    let ends = |now| {
        let end = tracks.iter().map(|t| t.time(t.at(ms(now)).unwrap()));
        end.map(|time| time.unwrap().1).collect::<Vec<_>>()
    };
    assert_eq!(ends(500), [ms(900), ms(1100)]);
    assert_eq!(ends(1500), [ms(1600), ms(6100)]);
}
