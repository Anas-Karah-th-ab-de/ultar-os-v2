use super::*;
use alloc::vec::Vec;

const YUY2: &[u8; 16] = b"YUY2\x00\x00\x10\x00\x80\x00\x00\xaa\x00\x38\x9b\x71";
const NV12: &[u8; 16] = b"NV12\x00\x00\x10\x00\x80\x00\x00\xaa\x00\x38\x9b\x71";

fn iface(n: u8, alt: u8, sub: u8) -> Vec<u8> {
    vec![9, 4, n, alt, 1, 0x0E, sub, 0, 0]
}

/// VS_FRAME of an MJPEG (7) or an uncompressed (5) format.
fn frame(kind: u8, i: u8, w: u16, h: u16) -> Vec<u8> {
    let mut d = vec![30, 0x24, kind, i, 0];
    d.extend(w.to_le_bytes());
    d.extend(h.to_le_bytes());
    d.resize(30, 0);
    d
}

fn uncompressed(index: u8, guid: &[u8; 16]) -> Vec<u8> {
    let mut d = vec![27, 0x24, 4, index, 1];
    d.extend(guid);
    d.extend([16, 1, 0, 0, 0, 0]);
    d
}

fn endpoint(kind: u8, mps: u16) -> Vec<u8> {
    let m = mps.to_le_bytes();
    vec![7, 5, 0x81, kind, m[0], m[1], 1]
}

fn settings(cd: &mut Vec<u8>) {
    for (alt, mps) in [(1u8, 0x00c0u16), (3, 0x1400), (2, 0x0400)] {
        cd.extend(iface(1, alt, 2));
        cd.extend(endpoint(5, mps));
    }
}

fn start() -> Vec<u8> {
    let mut cd = vec![9, 2, 0, 0, 2, 1, 0, 0x80, 250];
    cd.extend(iface(0, 0, 1));
    cd.extend([13, 0x24, 1, 0x10, 0x01, 0, 0, 0, 0, 0, 0, 1, 1]);
    cd.extend(iface(1, 0, 2));
    cd
}

/// A camera as a C920 describes itself, cut down: an uncompressed format, then MJPEG with three
/// sizes, then H.264, three alternate settings.
fn camera() -> Vec<u8> {
    let mut cd = start();
    cd.extend(uncompressed(1, YUY2));
    cd.extend(frame(5, 1, 160, 120));
    cd.extend([11, 0x24, 6, 2, 3, 0, 1, 0, 0, 0, 0]);
    for (i, w, h) in [(1, 640, 480), (2, 320, 240), (3, 1280, 720)] {
        cd.extend(frame(7, i, w, h));
    }
    // frame based (H.264): its frames are none of these
    cd.extend([28, 0x24, 0x10, 3, 1]);
    cd.extend([0u8; 23]);
    cd.extend(frame(7, 1, 1920, 1080));
    settings(&mut cd);
    cd
}

#[test]
fn layout_of_a_camera() {
    let l = layout(&camera()).unwrap();
    assert_eq!(
        (l.vc, l.vs, l.uvc, l.kind, l.format),
        (0, 1, 0x0110, Kind::Mjpeg, 2)
    );
    assert_eq!((l.frame, l.full), ((2, 320, 240), (3, 1280, 720)));
    let alts: Vec<(u8, usize)> = l.alts.iter().map(|a| (a.alt, a.payload())).collect();
    assert_eq!(alts, [(1, 192), (2, 1024), (3, 3072)]);
    assert_eq!(probe_len(l.uvc), 34);
    // a cut descriptor ends the reading without a panic
    let cd = camera();
    (0..cd.len()).for_each(|cut| _ = layout(&cd[..cut]));
}

/// A camera without MJPEG: YUY2 before NV12, whatever its order; other codes and sizes nobody could use are passed over.
#[test]
fn a_camera_without_mjpeg_gives_uncompressed_pictures() {
    let mut cd = start();
    cd.extend(uncompressed(
        1,
        b"UYVY\x00\x00\x10\x00\x80\x00\x00\xaa\x00\x38\x9b\x71",
    ));
    cd.extend(frame(5, 1, 320, 240));
    cd.extend(uncompressed(2, NV12));
    cd.extend(frame(5, 1, 320, 240));
    let two = cd.clone();
    cd.extend(uncompressed(3, YUY2));
    // too many pixels, odd sides, none at all; then two that can be used
    for (i, w, h) in [
        (1, 1920, 1080),
        (2, 321, 240),
        (3, 0, 0),
        (4, 640, 480),
        (5, 1280, 720),
    ] {
        cd.extend(frame(5, i, w, h));
    }
    let of = |mut cd: Vec<u8>| {
        settings(&mut cd);
        layout(&cd).map(|l| (l.kind, l.format, l.frame, l.full))
    };
    assert_eq!(of(cd), Some((Kind::Yuy2, 3, (4, 640, 480), (5, 1280, 720))));
    assert_eq!(of(two), Some((Kind::Nv12, 2, (1, 320, 240), (1, 320, 240))));
    // a format with the right letters and a strange tail is not that format; no format at all is no camera
    let mut strange = start();
    strange.extend(uncompressed(
        1,
        b"YUY2\x00\x00\x10\x00\x80\x00\x00\xaa\x00\x38\x9b\x72",
    ));
    strange.extend(frame(5, 1, 320, 240));
    assert_eq!((of(strange), of(start())), (None, None));
}

/// A camera whose only video endpoint is a bulk one in setting 0; beside an isochronous one the bulk endpoint is not used.
#[test]
fn a_camera_with_a_bulk_endpoint_is_one_too() {
    let mut cd = camera();
    let first = cd.windows(4).position(|w| w == [9, 4, 1, 1]).unwrap();
    let rest = cd.split_off(first);
    cd.extend([7, 5, 0x82, 2, 0x00, 0x02, 0]);
    let l = layout(&cd).unwrap();
    let alt = l.alts[0];
    assert_eq!(
        (l.alts.len(), alt.alt, alt.ep, alt.bulk),
        (1, 0, 0x82, true)
    );
    assert_eq!(
        (l.frame, alt_order(&l.alts, 16_384)),
        ((2, 320, 240), vec![alt])
    );
    cd.extend(rest);
    let both = layout(&cd).unwrap().alts;
    assert!(both.len() == 3 && both.iter().all(|a| !a.bulk));
}

#[test]
fn sizes_and_settings() {
    assert_eq!(choose(&[(1, 640, 480), (2, 800, 600)]), Some((1, 640, 480)));
    assert_eq!(choose(&[(1, 160, 120), (2, 176, 144)]), Some((2, 176, 144)));
    assert_eq!(
        choose_full(&[(1, 640, 480), (2, 1920, 1080)]),
        Some((1, 640, 480))
    );
    assert_eq!(
        choose_full(&[(1, 1920, 1080), (2, 2560, 1440)]),
        Some((1, 1920, 1080))
    );
    assert_eq!(choose(&[]), None);
    let p = probe(26, 2, 3);
    assert_eq!((p[0], p[2], p[3], p.len()), (1, 2, 3, 26));
    assert_eq!(u32::from_le_bytes([p[4], p[5], p[6], p[7]]), 666_666);
    let mut answer = vec![0u8; 34];
    answer[22..26].copy_from_slice(&900u32.to_le_bytes());
    assert_eq!((max_payload(&answer), max_payload(&answer[..20])), (900, 0));
    let alts = layout(&camera()).unwrap().alts;
    let order = |n| {
        alt_order(&alts, n)
            .iter()
            .map(|a| a.alt)
            .collect::<Vec<u8>>()
    };
    assert_eq!((order(900), order(5000)), (vec![3, 2], vec![3]));
}

#[test]
fn pictures_from_payloads() {
    let mut f = Frames::default();
    // two pieces, the second ends the frame
    f.put(&[2, 0x00, 0xFF, 0xD8, 1, 2], true);
    f.put(&[2, 0x02, 3, 4, 0xFF, 0xD9], true);
    assert_eq!(
        f.ready.take(),
        Some(vec![0xFF, 0xD8, 1, 2, 3, 4, 0xFF, 0xD9])
    );
    // the frame id changes without an end bit: the earlier picture ends there
    f.put(&[2, 0x01, 0xFF, 0xD8, 9, 9, 9], true);
    f.put(&[2, 0x00, 0xFF, 0xD8, 7, 7], true);
    assert_eq!(f.ready.take(), Some(vec![0xFF, 0xD8, 9, 9, 9]));
    // a lost piece or the error bit drops the picture
    f.put(&[], false);
    f.put(&[2, 0x02, 8, 8], true);
    assert_eq!(f.ready.take(), None);
    f.put(&[2, 0x41, 0xFF, 0xD8, 1, 1], true);
    f.put(&[2, 0x03], true);
    assert_eq!(f.ready.take(), None);
    // not a JPEG, a header longer than the payload, an empty payload
    f.put(&[2, 0x02, 1, 2, 3, 4, 5], true);
    f.put(&[9, 0x02, 1], true);
    f.put(&[], true);
    assert_eq!((f.ready.take(), f.counts[2]), (None, 3));
    // too large: dropped, the next one is whole again
    let mut piece = vec![2, 0x00, 0xFF, 0xD8];
    piece.extend([0u8; 4096]);
    (0..frames::JPEG_MAX / 4096 + 2).for_each(|_| f.put(&piece, true));
    f.put(&[2, 0x02], true);
    assert_eq!(f.ready.take(), None);
    f.put(&[2, 0x03, 0xFF, 0xD8, 5, 5, 5], true);
    assert_eq!(f.ready.take(), Some(vec![0xFF, 0xD8, 5, 5, 5]));
}

#[test]
fn uncompressed_pictures_are_whole_or_not_there() {
    let mut f = Frames::default();
    f.begin(Kind::Yuy2, (4, 2));
    f.put(&[2, 0x00, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10], true);
    f.put(&[2, 0x02, 11, 12, 13, 14, 15, 16], true);
    let pic = f.ready.take().unwrap();
    let p = raw::read(&pic).unwrap();
    assert_eq!(
        (p.kind, p.width, p.height, pic.len()),
        (Kind::Yuy2, 4, 2, raw::HEAD + 16)
    );
    assert!(
        usable(&pic)
            && !usable(&pic[..pic.len() - 1])
            && pic[raw::HEAD..] == Vec::from_iter(1..=16)
    );
    // a piece missing, a piece too many: dropped; a payload with nothing in it is no picture
    f.put(&[2, 0x01, 1, 2, 3, 4], true);
    f.put(&[2, 0x03], true);
    f.put(&[&[2, 0x02][..], &[7; 17]].concat(), true);
    f.put(&[2, 0x03], true);
    assert_eq!(f.ready.take(), None);
    f.put(&[&[2, 0x02][..], &[7; 16]].concat(), true);
    assert!(f.ready.take().is_some());
    // the same payloads for a JPEG: nothing
    f.begin(Kind::Mjpeg, (4, 2));
    f.put(&[&[2, 0x02][..], &[7; 16]].concat(), true);
    assert_eq!(f.ready.take(), None);
}

#[test]
fn bulk_payloads_are_put_together_from_transfers() {
    let (mut f, mut p) = (Frames::default(), Payload::new(12));
    // ends at the length the camera said (three transfers of 4), the next one short
    p.add(&[2, 0x00, 0xFF, 0xD8], false, true, &mut f);
    p.add(&[1, 2, 3, 4], false, true, &mut f);
    assert_eq!(f.counts[0], 0, "not whole yet");
    p.add(&[5, 6, 7, 8], false, true, &mut f);
    assert_eq!(f.counts[0], 12);
    p.add(&[2, 0x02, 9], true, true, &mut f);
    assert_eq!(
        f.ready.take(),
        Some(vec![0xFF, 0xD8, 1, 2, 3, 4, 5, 6, 7, 8, 9])
    );
    // an error in the middle: this picture is dropped, the payload's rest is no header
    p.add(&[2, 0x01, 0xFF, 0xD8], false, true, &mut f);
    p.add(&[], false, false, &mut f);
    p.add(&[2, 0x03, 7], true, true, &mut f);
    assert_eq!(f.ready.take(), None);
    p.add(&[2, 0x03], true, true, &mut f);
    // longer than announced: given up, and the one after it is whole again
    let mut p = Payload::new(8);
    p.add(&[2, 0x00, 0xFF, 0xD8, 1, 1], false, true, &mut f);
    p.add(&[1, 1, 1, 1], false, true, &mut f);
    p.add(&[2, 0x02], true, true, &mut f);
    assert_eq!(f.ready.take(), None);
    p.add(&[2, 0x01, 0xFF, 0xD8, 3, 3], true, true, &mut f);
    p.add(&[2, 0x03, 3], true, true, &mut f);
    assert_eq!(f.ready.take(), Some(vec![0xFF, 0xD8, 3, 3, 3]));
}

/// The colours of a JPEG from both formats: black, white, and the colours beside them (values from the formulas of BT.601:
/// (Y − 16)·255/219, (C − 128)·255/224 + 128).
#[test]
fn colours_for_a_jpeg() {
    let picture = |kind, w, h, data: &[u8]| [&raw::head(kind, w, h)[..], data].concat();
    // two rows of four pixels: black, white, grey 126 · red (Y 81, U 90, V 240) twice
    let row = [16, 128, 235, 128, 126, 128, 126, 128];
    let red = [81, 90, 81, 240, 81, 90, 81, 240];
    let yuy2 = picture(Kind::Yuy2, 4, 2, &[row, red].concat());
    let out = raw::read(&yuy2).unwrap().ycbcr();
    assert_eq!(
        out[..12],
        [0, 128, 128, 255, 128, 128, 128, 128, 128, 128, 128, 128]
    );
    assert_eq!(
        (out.len(), &out[12..15], &out[21..]),
        (24, &[76, 85, 255][..], &[76, 85, 255][..])
    );
    // NV12: brightness of every pixel, then one pair for each square of four
    let nv12 = picture(
        Kind::Nv12,
        4,
        2,
        &[16, 235, 81, 81, 16, 235, 81, 81, 128, 128, 90, 240],
    );
    let out = raw::read(&nv12).unwrap().ycbcr();
    let pixel = |x: usize, y: usize| &out[(y * 4 + x) * 3..][..3];
    assert_eq!(
        (pixel(0, 1), pixel(1, 0)),
        (&[0, 128, 128][..], &[255, 128, 128][..])
    );
    assert_eq!(
        (pixel(2, 0), pixel(3, 1)),
        (&[76, 85, 255][..], &[76, 85, 255][..])
    );
    // what lies outside the range stays inside a byte
    let out = raw::read(&picture(
        Kind::Yuy2,
        2,
        2,
        &[0, 0, 255, 255, 0, 0, 255, 255],
    ))
    .map(|p| p.ycbcr());
    assert_eq!(out.unwrap()[..6], [0, 0, 255, 255, 0, 255]);
    // a head that lies about its size, another magic
    let mut wrong = yuy2.clone();
    wrong[8] = 6;
    assert!(raw::read(&wrong).is_none() && raw::read(&yuy2[..10]).is_none());
    wrong = yuy2;
    wrong[0] = b'X';
    assert!(raw::read(&wrong).is_none());
}

#[test]
fn anything_at_all_is_read_without_a_panic() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..4000 {
        let mut cd = camera();
        for _ in 0..1 + next() % 6 {
            let at = next() as usize % cd.len();
            cd[at] = next() as u8;
        }
        if let Some(l) = layout(&cd) {
            alt_order(&l.alts, next() as usize % 5000);
            let mut f = Frames::default();
            f.begin(l.kind, (l.frame.1, l.frame.2));
            let mut p = Payload::new(next() as usize % 4096);
            for piece in cd.chunks(1 + next() as usize % 64) {
                p.add(piece, next() % 3 == 0, next() % 5 != 0, &mut f);
            }
        }
    }
}
