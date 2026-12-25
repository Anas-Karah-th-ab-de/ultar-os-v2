//! Pictures that are no code: patterns of a room say nothing, and no size or content panics.

mod drawing;

use drawing::Numbers;
use ultar_codes::read;

#[test]
fn a_wrong_size_and_tiny_pictures_have_no_code() {
    for (len, w, h) in [
        (0, 0, 0),
        (10, 5, 3),
        (1, usize::MAX, usize::MAX),
        (100, 100, 1),
        (100, 1, 100),
        (400, 20, 20),
        (441, 21, 21),
        (3 * 700, 700, 3),
        (3 * 700, 3, 700),
    ] {
        assert_eq!(read(&vec![90; len], w, h), None, "{len} {w} {h}");
    }
}

/// Blinds, a fence, a keyboard, a carpet, noise: thousands of lines that look like bars.
#[test]
fn a_room_says_nothing() {
    let (w, h) = (320, 200);
    let mut numbers = Numbers(7);
    for round in 0..120 {
        let period = 2 + (numbers.next() % 23) as usize;
        let duty = 1 + (numbers.next() % period as u64) as usize;
        let (kind, slope) = (round % 6, (numbers.next() % 5) as usize);
        let mut stripes = Vec::new();
        while stripes.len() < w {
            let (n, dark) = (1 + numbers.next() % 9, stripes.last() == Some(&200));
            stripes.extend(std::iter::repeat_n(if dark { 40 } else { 200 }, n as usize));
        }
        let mut one = |i: usize| -> u8 {
            let (x, y) = (i % w, i / w);
            match kind {
                0 => numbers.next() as u8,
                1 => 200 - 160 * u8::from((x + y * slope / 4) % period < duty),
                2 => 200 - 160 * u8::from((x / period + y / period).is_multiple_of(2)),
                3 => stripes[x],
                4 => stripes[(x + y / 7) % w],
                _ => (x * 255 / w) as u8,
            }
        };
        let picture: Vec<u8> = (0..w * h).map(&mut one).collect();
        assert_eq!(read(&picture, w, h), None, "round {round}, kind {kind}");
    }
}
