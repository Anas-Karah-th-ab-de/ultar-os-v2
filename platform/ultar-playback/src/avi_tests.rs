#![allow(clippy::unwrap_used)]
use super::*;
use crate::fixtures::{camera_avi, camera_avi_sound, shade};
use crate::player::{Player, Status};
use crate::source::Bytes;
use crate::video::VideoStream;
use std::io::Cursor;
use std::sync::Arc;
use std::time::Instant;

fn source(bytes: Vec<u8>) -> Source {
    Source::Memory(Bytes(Arc::new(bytes)))
}

/// The colour of a picture's first pixel (red, green, blue).
fn colour(p: &Picture) -> [u8; 3] {
    [p.xrgb[2], p.xrgb[1], p.xrgb[0]]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 24)
}

/// Every picture of a video: when it is shown and its colour.
fn all(v: &mut VideoStream) -> Vec<(Duration, [u8; 3])> {
    std::iter::from_fn(|| v.next_picture())
        .map(|(at, p)| (at, colour(&p)))
        .collect()
}

#[test]
fn a_camera_recording_gives_its_pictures_in_time() {
    // ten pictures in one second, as the camera writes them
    let mut v = VideoStream::open(source(camera_avi(10, 64, 48, 1_000_000))).unwrap();
    assert_eq!(v.size, (64, 48));
    assert_eq!(v.duration(), Some(Duration::from_secs(1)));
    let shown = all(&mut v);
    assert_eq!(shown.len(), 10);
    for (n, (at, rgb)) in shown.iter().enumerate() {
        assert_eq!(*at, Duration::from_millis(100 * n as u64));
        assert!(near(*rgb, shade(n as u32, 10)), "{n}: {rgb:?}");
    }
    assert!(decode(b"\xFF\xD8 not a picture").is_none());
}

#[test]
fn moving_in_a_recording_is_exact() {
    let mut v = VideoStream::open(source(camera_avi(20, 32, 32, 2_000_000))).unwrap();
    for _ in 0..3 {
        v.next_picture().unwrap();
    }
    // every picture is a key picture: decoding goes on at the picture of that time
    v.seek(Duration::from_millis(1450));
    let (at, p) = v.next_picture().unwrap();
    assert_eq!(at, Duration::from_millis(1400));
    assert!(near(colour(&p), shade(14, 20)), "{:?}", colour(&p));
    v.seek(Duration::ZERO);
    assert_eq!(v.next_picture().unwrap().0, Duration::ZERO);
    // behind the end: the last picture
    v.seek(Duration::from_secs(99));
    assert_eq!(v.next_picture().unwrap().0, Duration::from_millis(1900));
    assert!(v.next_picture().is_none());
    assert_eq!(v.sample_at(Duration::from_millis(1450)), 15);
    assert_eq!(v.sample_at(Duration::from_secs(99)), 20);
}

#[test]
fn a_cut_recording_plays_what_is_there() {
    let avi = camera_avi(10, 64, 48, 1_000_000);
    let index = avi.len() - 8 - 10 * 16;
    assert_eq!(&avi[index..index + 4], b"idx1");
    // without its index: the pictures are found in the `movi` list
    let mut v = VideoStream::open(source(avi[..index].to_vec())).unwrap();
    assert_eq!(v.duration(), Some(Duration::from_secs(1)));
    assert_eq!(all(&mut v).len(), 10);
    // cut in the middle of the pictures: the whole ones before the cut
    let mut v = VideoStream::open(source(avi[..index * 6 / 10].to_vec())).unwrap();
    let shown = all(&mut v);
    assert!((4..=6).contains(&shown.len()), "{}", shown.len());
    assert_eq!(
        v.duration(),
        Some(Duration::from_millis(100 * shown.len() as u64))
    );
    // a recording that was never finished: no index, no length, no rate in the head
    let mut file = Cursor::new(Vec::new());
    let mut rec = ultar_mjpeg::avi::Recorder::new(&mut file, 32, 32).unwrap();
    let whole = camera_avi(3, 32, 32, 300_000);
    let at = |n: usize| ultar_mjpeg::avi::movi_start() as usize + 4 + n;
    let first_len = u32_at(&whole, at(4)) as usize;
    rec.frame(&whole[at(8)..at(8) + first_len]).unwrap();
    rec.frame(&whole[at(8)..at(8) + first_len]).unwrap();
    drop(rec);
    let mut v = VideoStream::open(source(file.into_inner())).unwrap();
    assert_eq!(v.duration(), Some(DEFAULT_EACH * 2));
    assert_eq!(all(&mut v).len(), 2);
}

/// `avi` with `with` written at `at`.
fn patched(avi: &[u8], at: usize, with: &[u8]) -> Vec<u8> {
    let mut out = avi.to_vec();
    out[at..at + with.len()].copy_from_slice(with);
    out
}

#[test]
fn damaged_files_are_errors() {
    let avi = camera_avi(4, 32, 32, 400_000);
    let open = |bytes: Vec<u8>| VideoStream::open(source(bytes)).err();
    assert_eq!(
        open(b"RIFF\0\0\0\0AVI ".to_vec()),
        Some(VideoError::NoVideo)
    );
    assert_eq!(open(avi[..100].to_vec()), Some(VideoError::NoVideo));
    assert_eq!(open(avi[..230].to_vec()), Some(VideoError::Damaged));
    // another codec is named; the pictures replaced by noise are damage
    let xvid = patched(&patched(&avi, 112, b"XVID"), 188, b"XVID");
    assert_eq!(open(xvid), Some(VideoError::Codec("XVID".into())));
    let movi = ultar_mjpeg::avi::movi_start() as usize;
    let mut noise = avi.clone();
    let index = avi.len() - 8 - 4 * 16;
    for b in &mut noise[movi + 12..index] {
        *b = 0x55;
    }
    assert_eq!(open(noise), Some(VideoError::Damaged));
    // lengths far beyond the file read nothing beyond it
    let huge = u32::MAX.to_le_bytes();
    let wild = patched(&patched(&avi, index + 4, &huge), index + 20, &huge);
    assert!(VideoStream::open(source(wild)).is_ok());
    assert_eq!(open(patched(&avi, movi - 4, &huge)), None);
}

#[test]
fn hostile_recordings_never_panic() {
    let avi = camera_avi(5, 16, 16, 500_000);
    let mut seed = 0x2545_F491_u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for round in 0..300 {
        let mut bytes = avi.clone();
        for _ in 0..1 + round % 8 {
            let at = next() as usize % bytes.len();
            bytes[at] = next() as u8;
        }
        bytes.truncate(bytes.len() - next() as usize % 64 * (round % 2));
        if let Ok(mut v) = VideoStream::open(source(bytes)) {
            v.seek(Duration::from_millis(u64::from(next() % 900)));
            while v.next_picture().is_some() {}
        }
    }
}

fn until(p: &Player, done: impl Fn(&Status) -> bool) -> Status {
    let start = Instant::now();
    loop {
        let st = p.status();
        if done(&st) || start.elapsed() > Duration::from_secs(20) {
            return st;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_player_plays_a_camera_recording_and_names_a_damaged_one() {
    let avi = camera_avi(12, 64, 48, 600_000);
    let p = Player::open_with(source(avi.clone()), "video/x-msvideo", None, "/nonexistent");
    assert_eq!(until(&p, |s| *s == Status::Playing), Status::Playing);
    assert_eq!(p.position().1, Some(Duration::from_millis(600)));
    p.toggle();
    p.seek(Duration::from_millis(500));
    let start = Instant::now();
    while p
        .picture()
        .1
        .is_none_or(|pic| !near(colour(&pic), shade(10, 12)))
    {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "no picture at 0.5 s"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    p.toggle();
    assert_eq!(until(&p, |s| *s == Status::Ended), Status::Ended);
    let (_, last) = p.picture();
    assert!(near(colour(&last.unwrap()), shade(11, 12)));
    let broken = avi[..avi.len() / 20].to_vec();
    let p = Player::open_with(source(broken), "video/x-msvideo", None, "/nonexistent");
    assert_eq!(
        until(&p, |s| matches!(s, Status::Unsupported(_))),
        Status::Unsupported("video/x-msvideo".into())
    );
}

/// A recording with the microphone's sound (OFFEN-PLAN 4.1c): the pictures are the same, in the
/// same time, the sound chunks between them are passed over.
#[test]
fn a_recording_with_sound_gives_the_same_pictures() {
    let mut v = VideoStream::open(source(camera_avi_sound(10, 64, 48, 1_000_000, true))).unwrap();
    assert_eq!(v.size, (64, 48));
    assert_eq!(v.duration(), Some(Duration::from_secs(1)));
    let shown = all(&mut v);
    assert_eq!(shown.len(), 10);
    for (n, (at, rgb)) in shown.iter().enumerate() {
        assert_eq!(*at, Duration::from_millis(100 * n as u64));
        assert!(near(*rgb, shade(n as u32, 10)), "{n}: {rgb:?}");
    }
}
