use super::*;

/// What a display with these numbers shows for an sRGB pixel after the map: light in the
/// connection space, worked out the long way.
fn seen(map: &ColourMap, colours: &Matrix, curve: impl Fn(f64) -> f64, px: [f64; 3]) -> [f64; 3] {
    let light = px.map(srgb_light);
    let m = |r: usize, c: usize| f64::from(map.matrix[r * 3 + c]) / 65_536.0;
    let wanted = [0, 1, 2].map(|r| (0..3).map(|c| m(r, c) * light[c]).sum::<f64>());
    let values = [0, 1, 2].map(|k| {
        let at = wanted[k].clamp(0.0, 1.0).sqrt() * 255.0;
        let i = (at as usize).min(254);
        let (a, b) = (map.curves[k][i], map.curves[k][i + 1]);
        (f64::from(a) + (f64::from(b) - f64::from(a)) * (at - i as f64)) / 65_535.0
    });
    colours.apply(values.map(curve))
}

/// Red, green, blue and white of a display with wide colours (P3, D65) as EDID gives them.
const WIDE: [(u16, u16); 4] = [(696, 328), (271, 707), (154, 61), (320, 337)];

#[test]
fn an_srgb_display_gets_its_values_unchanged() {
    let map = Shows::srgb().map([1.0; 3]).unwrap();
    for (i, m) in map.matrix.iter().enumerate() {
        let one = if i % 4 == 0 { 65_536 } else { 0 };
        assert!((m - one).abs() <= 1, "{i}: {m}");
    }
    let half = [0.5, 0.5, 0.5];
    let light = seen(&map, &SRGB, srgb_light, half);
    let want = SRGB.apply(half.map(srgb_light));
    for (a, b) in light.iter().zip(want) {
        assert!((a - b).abs() < 1e-3);
    }
}

#[test]
fn a_wide_display_shows_the_colours_meant_and_white_stays_white() {
    let shows = Shows::own(&WIDE, 220).unwrap();
    let map = shows.map([1.0; 3]).unwrap();
    let curve = |x: f64| x.powf(2.2);
    for px in [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.8, 0.5, 0.2],
        [0.5, 0.5, 0.5],
    ] {
        let light = seen(&map, &shows.colours, curve, px);
        let want = SRGB.apply(px.map(srgb_light));
        for (a, b) in light.iter().zip(want) {
            // (P3 holds all of sRGB; the white of a display is given in 1/1024)
            assert!((a - b).abs() < 0.006, "{px:?}: {light:?} {want:?}");
        }
    }
    // without the map red is far more colourful than meant
    let raw = shows.colours.apply([1.0, 0.0, 0.0]);
    assert!((raw[0] - SRGB.0[0][0]).abs() > 0.04, "{raw:?}");
    let row = |r: usize| map.matrix[r * 3..r * 3 + 3].iter().sum::<i32>();
    for r in 0..3 {
        assert!((row(r) - 65_536).abs() <= 2, "white {r}");
        assert_eq!(map.curves[r][255], 65_535);
        assert_eq!(map.curves[r][0], 0);
    }
}

#[test]
fn numbers_that_are_no_display_are_refused() {
    let line = [(300, 300), (310, 310), (320, 320), (310, 310)];
    assert!(Shows::own(&line, 220).is_none());
    assert!(Shows::own(&[(0, 0); 4], 220).is_none());
    let outside = [WIDE[0], WIDE[1], WIDE[2], (900, 100)];
    assert!(Shows::own(&outside, 220).is_none());
}

#[test]
fn the_correction_for_the_card_comes_last() {
    let mut shows = Shows::srgb();
    let dimmed = Curve::of(|x| x * 0.8);
    shows.card = Some([Curve::of(|x| x), dimmed, Curve::of(|x| x)]);
    let map = shows.map([1.0; 3]).unwrap();
    assert_eq!(map.curves[0][255], 65_535);
    assert!((i32::from(map.curves[1][255]) - 52_428).abs() <= 1);
}

#[test]
fn night_light_takes_blue_first_and_brightens_nothing() {
    assert_eq!(warmth(6500), [1.0; 3]);
    let mut before = [1.0; 3];
    for kelvin in (1700..6500).rev().step_by(100) {
        let now = warmth(kelvin);
        assert!((now[0] - 1.0).abs() < 1e-12, "{kelvin}: red stays");
        assert!(
            now[1] <= before[1] + 1e-9 && now[2] <= before[2] + 1e-9,
            "{kelvin}"
        );
        assert!(now[2] <= now[1], "{kelvin}: {now:?}");
        // no step on the way
        assert!(
            before[1] - now[1] < 0.04 && before[2] - now[2] < 0.04,
            "{kelvin}"
        );
        before = now;
    }
    // 4000 K: about 63 % of green and 35 % of blue light are left; at 1700 K nearly no blue
    let [_, g, b] = warmth(4000);
    assert!(
        (0.55..0.75).contains(&g) && (0.28..0.45).contains(&b),
        "{g} {b}"
    );
    assert!(warmth(1700)[2] < 0.01);
    let map = Shows::srgb().map(warmth(4000)).unwrap();
    assert!((f64::from(map.matrix[8]) / 65_536.0 - b).abs() < 1e-3);
    assert_eq!(map.matrix[0], 65_536);
}

#[test]
fn curves_rise_and_come_back() {
    let c = Curve::of(|x| x * x);
    for i in 0..=100 {
        let y = f64::from(i) / 100.0;
        assert!((c.at(c.place_of(y)) - y).abs() < 1e-4, "{y}");
    }
    // a flat start (a display that shows nothing for the first values): the first place that does
    let flat = Curve::of(|x| if x < 0.1 { 0.0 } else { (x - 0.1) / 0.9 });
    assert_eq!(flat.place_of(0.0), 0.0);
    assert!(flat.place_of(1e-6) > 0.09);
    // falling pieces are held
    let bent = Curve::of(|x| if x < 0.5 { x } else { 0.4 });
    assert!(bent.0.windows(2).all(|p| p[0] <= p[1]));
    assert_eq!(bent.place_of(0.9), 1.0);
    assert_eq!(Curve::through(&[]).at(0.5), 0.5);
}

#[test]
fn a_matrix_and_its_inverse_leave_everything() {
    let back = SRGB.inverse().unwrap().times(&SRGB);
    for (i, v) in back.0.iter().flatten().enumerate() {
        let one = if i % 4 == 0 { 1.0 } else { 0.0 };
        assert!((v - one).abs() < 1e-9);
    }
    assert!(Matrix([[1.0; 3]; 3]).inverse().is_none());
}
