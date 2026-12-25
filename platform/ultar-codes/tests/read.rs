//! Codes as a camera sees them: straight, upside down, on their side, slanted, out of focus, in
//! the shade, printed with too much ink. The patterns come from another program.

mod drawing;

use drawing::{over, runs, samples, shot, side, Shot, PLAIN};
use ultar_codes::{read, Code, Kind};

fn said(code: Option<Code>) -> Option<(Kind, String)> {
    code.map(|c| (c.kind, c.text))
}

/// The module that lets `pattern` fill `share` of a picture `w` wide.
fn module(pattern: &str, w: usize, share: f32) -> f32 {
    w as f32 * share / runs(pattern).iter().sum::<f32>()
}

#[test]
fn every_code_is_read_straight_upside_down_and_on_its_side() {
    for (kind, text, pattern) in samples() {
        for share in [0.5, 0.85] {
            let s = Shot {
                w: 700,
                h: 220,
                module: module(pattern, 700, share),
                ..PLAIN
            };
            let wanted = Some((kind, text.clone()));
            let picture = shot(pattern, s);
            assert_eq!(said(read(&picture, s.w, s.h)), wanted, "{share}");
            assert_eq!(
                said(read(&over(&picture), s.w, s.h)),
                wanted,
                "over, {share}"
            );
            let on_side = side(&picture, s.w, s.h);
            assert_eq!(
                said(read(&on_side, s.h, s.w)),
                wanted,
                "on its side, {share}"
            );
        }
    }
}

#[test]
fn a_bar_may_be_one_and_a_half_pixels_wide() {
    for (kind, text, pattern) in samples() {
        let s = Shot {
            module: 1.6,
            noise: 4.0,
            ..PLAIN
        };
        assert_eq!(said(read(&shot(pattern, s), s.w, s.h)), Some((kind, text)));
    }
}

#[test]
fn slanted_blurred_shaded_and_printed_badly() {
    // module, height, turned, out of focus, noise, shadow, ink
    let bad = [
        ("slanted", [3.0, 160.0, 9.0, 0.0, 0.0, 1.0, 0.0]),
        ("slanted back", [3.0, 160.0, -7.0, 0.0, 6.0, 1.0, 0.0]),
        ("out of focus", [4.0, 160.0, 0.0, 2.0, 3.0, 1.0, 0.0]),
        ("in the shade", [3.0, 160.0, 0.0, 0.0, 3.0, 0.25, 0.0]),
        ("noisy", [3.0, 160.0, 0.0, 0.0, 25.0, 1.0, 0.0]),
        ("too much ink", [3.0, 160.0, 0.0, 0.0, 4.0, 1.0, 0.3]),
        ("too bright", [3.0, 160.0, 0.0, 0.0, 4.0, 1.0, -0.3]),
        ("low bars", [3.0, 24.0, 1.0, 0.0, 0.0, 1.0, 0.0]),
    ];
    for (how, held) in bad {
        let [size, high, turned, blur, noise, shadow, ink]: [f32; 7] = held;
        for (kind, text, pattern) in samples() {
            let s = Shot {
                w: 760,
                h: 240,
                module: size.min(module(pattern, 760, 0.9)),
                high,
                turned,
                blur: blur as usize,
                noise,
                shadow,
                ink,
                seed: 3,
            };
            let read = said(read(&shot(pattern, s), s.w, s.h));
            assert_eq!(read, Some((kind, text)), "{how}");
        }
    }
}

/// The strip lies on the bars, clockwise from the top left of the picture, however it is held.
#[test]
fn the_corners_lie_on_the_bars() {
    let pattern = samples()[0].2;
    let picture = shot(pattern, PLAIN);
    let long = runs(pattern).iter().sum::<f32>() * PLAIN.module;
    let (left, right) = ((640.0 - long) / 2.0, (640.0 + long) / 2.0);
    for picture in [picture.clone(), over(&picture)] {
        let [a, b, c, d] = read(&picture, 640, 360).unwrap().corners;
        for (x, wanted) in [(a.0, left), (b.0, right), (c.0, right), (d.0, left)] {
            assert!((x - wanted).abs() < 3.0, "{x} {wanted}");
        }
        assert!(a.1 == b.1 && c.1 == d.1 && a.1 < c.1);
        assert!([a.1, c.1].iter().all(|y| (y - 180.0).abs() < 80.0));
    }
    let [a, b, c, d] = read(&side(&picture, 640, 360), 360, 640).unwrap().corners;
    assert!(
        a.0 == d.0 && b.0 == c.0 && a.0 < b.0,
        "{a:?} {b:?} {c:?} {d:?}"
    );
    assert!((a.1 - left).abs() < 3.0 && (c.1 - right).abs() < 3.0);
}

/// Counter-check: a digit that does not fit, bars without quiet edges, one readable line.
#[test]
fn what_is_not_sure_is_not_said() {
    let pattern = samples()[0].2;
    // the last digit another one: the check does not fit
    let wrong = pattern.replace("2221111", "2122111");
    assert_eq!(read(&shot(&wrong, PLAIN), 640, 360), None);
    // bars right beside the code
    let crowded = format!("{pattern}1111");
    assert_eq!(read(&shot(&crowded, PLAIN), 640, 360), None);
    // only one line is left of the code
    let mut picture = shot(pattern, PLAIN);
    for (i, p) in picture.iter_mut().enumerate() {
        if !(179..=181).contains(&(i / 640)) {
            *p = 215;
        }
    }
    assert_eq!(read(&picture, 640, 360), None);
}

/// "ULTAR 0815", made with reportlab as well.
const QR: &str = "#######..##.#.#######
#.....#.##....#.....#
#.###.#.#.##..#.###.#
#.###.#.###...#.###.#
#.###.#..##.#.#.###.#
#.....#...##..#.....#
#######.#.#.#.#######
........##...........
#.....#.####.##..###.
###.##.#.#.###..#..#.
..#..##..##.#.##....#
#.#....#..#####.####.
..#.#####.#########.#
........#.#.#..#####.
#######..#.#.#.#.#.#.
#.....#...#...#.#.###
#.###.#..#.#.#.#.#.#.
#.###.#...#####......
#.###.#...####..#####
#.....#..#.####..#..#
#######.##..#..#..#..";

#[test]
fn a_qr_code_comes_first() {
    let (w, h, module) = (320, 240, 6);
    let bars = Shot {
        w,
        h,
        high: 30.0,
        module: 2.0,
        ..PLAIN
    };
    let mut picture = shot(samples()[10].2, bars);
    for (y, row) in QR.lines().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            for i in 0..module * module {
                let (x, y) = (x * module + i % module, y * module + i / module);
                picture[(50 + y) * w + 100 + x] = if c == b'#' { 20 } else { 230 };
            }
        }
    }
    let code = read(&picture, w, h).unwrap();
    assert_eq!((code.kind, code.text.as_str()), (Kind::Qr, "ULTAR 0815"));
    let (x, y) = code.corners[0];
    assert!((x - 100.0).abs() < 8.0 && (y - 50.0).abs() < 8.0);
}
