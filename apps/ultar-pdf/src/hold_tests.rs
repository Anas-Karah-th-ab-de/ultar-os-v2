use super::*;

const PAGE: (f32, f32) = (200.0, 100.0);

#[test]
fn a_moved_box_stays_on_the_page() {
    let r = [20.0, 20.0, 60.0, 40.0];
    assert_eq!(moved(r, (10.0, 5.0), PAGE), [30.0, 25.0, 70.0, 45.0]);
    assert_eq!(moved(r, (999.0, -999.0), PAGE), [160.0, 0.0, 200.0, 20.0]);
    // larger than the page: it may slide as far as it covers the page
    let wide = [0.0, 0.0, 300.0, 50.0];
    assert_eq!(moved(wide, (50.0, 0.0), PAGE)[0], 0.0);
    assert_eq!(moved(wide, (-500.0, 0.0), PAGE)[0], -100.0);
}

#[test]
fn a_corner_keeps_the_opposite_one_and_the_ratio() {
    let r = [20.0, 20.0, 60.0, 40.0];
    let near = |a: Box4, b: Box4| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01);
    // the upper corner with the larger x, pulled out by half: 40 × 20 becomes 60 × 30
    let out = sized(r, (true, true), (80.0, 41.0), PAGE, true);
    assert!(near(out, [20.0, 20.0, 80.0, 50.0]), "{out:?}");
    // free: each side by itself
    let free = sized(r, (true, true), (80.0, 41.0), PAGE, false);
    assert!(near(free, [20.0, 20.0, 80.0, 41.0]), "{free:?}");
    // the other corner: the far one stays
    let low = sized(r, (false, false), (40.0, 30.0), PAGE, true);
    assert!(near(low, [40.0, 30.0, 60.0, 40.0]), "{low:?}");
    // not beyond the page, not to nothing, not turned over
    let most = sized(r, (true, true), (999.0, 999.0), PAGE, true);
    assert!(near(most, [20.0, 20.0, 180.0, 100.0]), "{most:?}");
    let least = sized(r, (true, true), (-50.0, -50.0), PAGE, true);
    assert!(near(least, [20.0, 20.0, 28.0, 24.0]), "{least:?}");
    let least = sized(r, (true, false), (-50.0, 90.0), PAGE, false);
    assert!(near(least, [20.0, 32.0, 28.0, 40.0]), "{least:?}");
}

#[test]
fn growing_goes_from_the_middle_and_ends_at_the_page() {
    let r = [20.0, 20.0, 60.0, 40.0];
    assert_eq!(grown(r, 1.5, PAGE), [10.0, 15.0, 70.0, 45.0]);
    let mut big = r;
    for _ in 0..60 {
        big = grown(big, GROW, PAGE);
    }
    assert!(big[2] - big[0] <= 200.01 && big[0] >= -0.01 && big[3] <= 100.01);
    let mut small = r;
    for _ in 0..60 {
        small = grown(small, 1.0 / GROW, PAGE);
    }
    assert!((small[2] - small[0] - MIN_SIDE).abs() < 0.01, "{small:?}");
}

#[test]
fn an_arrow_moves_as_the_screen_shows_it() {
    use crate::state::page_to_px;
    let step = (6.0, 3.0);
    for rot in [Rot::None, Rot::Cw, Rot::Half, Rot::Ccw] {
        let by = on_page(step, rot);
        let from = page_to_px((50.0, 50.0), PAGE, 1.0, rot);
        let to = page_to_px((50.0 + by.0, 50.0 + by.1), PAGE, 1.0, rot);
        assert_eq!((to.0 - from.0, to.1 - from.1), step, "{rot:?}");
    }
}
