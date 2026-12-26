//! Frames and marks on the pixels of a picture an app draws itself (blue, green, red, opaque, row
//! after row): what lies between four corners, level or slanted, with soft edges.

/// Four corners around a place, one after the other.
pub type Corners = [(f32, f32); 4];

/// Red, green and blue.
pub type Colour = [u8; 3];

/// Lays `colour` over one pixel; `part`: how much of it (0 to 1).
fn blend(pixel: &mut [u8], colour: Colour, part: f32) {
    let part = part.clamp(0.0, 1.0);
    for (to, from) in pixel.iter_mut().zip([colour[2], colour[1], colour[0]]) {
        let (old, new) = (f32::from(*to), f32::from(from));
        *to = (old + (new - old) * part).round() as u8;
    }
}

/// The whole pixels from `low` to `high`, inside a side `long` pixels long.
fn pixels(low: f32, high: f32, long: u32) -> std::ops::Range<u32> {
    let end = high.ceil().clamp(0.0, long as f32) as u32;
    (low.floor().clamp(0.0, long as f32) as u32)..end
}

/// The corners of a level place on whole pixels (so that its edges are sharp), others as they are.
fn whole(corners: Corners) -> Corners {
    let level = |i: usize| {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        (a.0 - b.0).abs() < 0.5 || (a.1 - b.1).abs() < 0.5
    };
    match (0..4).all(level) {
        true => corners.map(|c| (c.0.round(), c.1.round())),
        false => corners,
    }
}

/// Lays `colour` over what is between the corners; `part`: how much of it.
pub fn tint(data: &mut [u8], area: (u32, u32), corners: Corners, colour: Colour, part: f32) {
    let corners = whole(corners);
    let ys = corners.map(|c| c.1);
    let (top, bottom) = ys
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(*y), b.max(*y)));
    for y in pixels(top, bottom, area.1) {
        // where the middle of this row of pixels goes in and out
        let middle = y as f32 + 0.5;
        let (mut from, mut to) = (f32::MAX, f32::MIN);
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            if (a.1 <= middle) != (b.1 <= middle) {
                let x = a.0 + (b.0 - a.0) * (middle - a.1) / (b.1 - a.1);
                (from, to) = (from.min(x), to.max(x));
            }
        }
        for x in pixels(from, to, area.0) {
            let covers = (to.min(x as f32 + 1.0) - from.max(x as f32)).clamp(0.0, 1.0);
            let at = (y as usize * area.0 as usize + x as usize) * 4;
            blend(&mut data[at..at + 3], colour, part * covers);
        }
    }
}

/// Draws the frame around the corners, `thick` pixels wide.
pub fn frame(data: &mut [u8], area: (u32, u32), corners: Corners, colour: Colour, thick: f32) {
    let thick = thick.round().max(1.0);
    // (one of an odd width goes through the middle of the pixels)
    let half = thick % 2.0 / 2.0;
    let corners = whole(corners).map(|c| (c.0 + half, c.1 + half));
    for i in 0..4 {
        edge(data, area, corners[i], corners[(i + 1) % 4], colour, thick);
    }
}

fn edge(
    data: &mut [u8],
    area: (u32, u32),
    a: (f32, f32),
    b: (f32, f32),
    colour: Colour,
    thick: f32,
) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    // along the longer way pixel by pixel, across it as many as the edge is thick there
    let lies = dx.abs() >= dy.abs();
    let turn = |p: (f32, f32)| if lies { p } else { (p.1, p.0) };
    let ((a0, a1), (b0, b1)) = (turn(a), turn(b));
    let (long, wide) = if lies { area } else { (area.1, area.0) };
    let way = (b0 - a0).abs().max(1e-3);
    let half = thick / 2.0 * dx.hypot(dy).max(way) / way;
    let (from, to) = (a0.min(b0) - thick / 2.0, a0.max(b0) + thick / 2.0);
    for i in pixels(from, to, long) {
        let there = (to.min(i as f32 + 1.0) - from.max(i as f32)).clamp(0.0, 1.0);
        let along = ((i as f32 + 0.5 - a0) / (b0 - a0 + f32::EPSILON)).clamp(0.0, 1.0);
        let middle = a1 + (b1 - a1) * along;
        for j in pixels(middle - half - 1.0, middle + half + 1.0, wide) {
            let covers = half + 0.5 - (j as f32 + 0.5 - middle).abs();
            let (x, y) = if lies { (i, j) } else { (j, i) };
            let at = (y as usize * area.0 as usize + x as usize) * 4;
            blend(&mut data[at..at + 3], colour, covers.min(1.0) * there);
        }
    }
}

/// Draws a round knob of the radius `round` pixels around `at`.
pub fn knob(data: &mut [u8], area: (u32, u32), at: (f32, f32), round: f32, colour: Colour) {
    for y in pixels(at.1 - round - 1.0, at.1 + round + 1.0, area.1) {
        for x in pixels(at.0 - round - 1.0, at.0 + round + 1.0, area.0) {
            let far = (x as f32 + 0.5 - at.0).hypot(y as f32 + 0.5 - at.1);
            let i = (y as usize * area.0 as usize + x as usize) * 4;
            blend(&mut data[i..i + 3], colour, round + 0.5 - far);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: (u32, u32) = (40, 30);

    /// The pixels that are (nearly) red on a black area.
    fn red(paint: impl Fn(&mut [u8])) -> Vec<(u32, u32)> {
        let mut data = [0, 0, 0, 255].repeat((AREA.0 * AREA.1) as usize);
        paint(&mut data);
        let seen = data.chunks_exact(4).enumerate().filter(|(_, p)| p[2] > 200);
        seen.map(|(i, _)| (i as u32 % AREA.0, i as u32 / AREA.0))
            .collect()
    }

    #[test]
    fn a_level_place_is_filled_to_its_edges_and_framed_around() {
        let corners = [(10.0, 5.0), (30.0, 5.0), (30.0, 15.0), (10.0, 15.0)];
        let full = red(|d| tint(d, AREA, corners, [255, 0, 0], 1.0));
        assert_eq!(full.len(), 200);
        assert!(full.contains(&(10, 5)) && full.contains(&(29, 14)));
        let around = red(|d| frame(d, AREA, corners, [255, 0, 0], 2.0));
        assert!(around.contains(&(20, 4)) && around.contains(&(20, 5)));
        assert!(!around.contains(&(20, 10)), "open in the middle");
        // half of it lets the picture through
        assert!(red(|d| tint(d, AREA, corners, [255, 0, 0], 0.5)).is_empty());
        // between the pixels it is as sharp: outside and inside of the frame nothing is half red
        let near = corners.map(|(x, y)| (x + 0.4, y - 0.3));
        assert_eq!(red(|d| tint(d, AREA, near, [255, 0, 0], 1.0)), full);
        for (thick, count) in [(1.0, 60), (2.0, 120), (3.0, 180)] {
            let mut data = [0, 0, 0, 255].repeat((AREA.0 * AREA.1) as usize);
            frame(&mut data, AREA, near, [255, 0, 0], thick);
            let red = data.chunks_exact(4).filter(|p| p[2] > 0);
            let red: Vec<u8> = red.map(|p| p[2]).collect();
            assert_eq!((red.len(), red.iter().min()), (count, Some(&255)));
        }
    }

    #[test]
    fn a_slanted_place_keeps_its_form_and_nothing_leaves_the_area() {
        let corners = [(20.0, 5.0), (30.0, 15.0), (20.0, 25.0), (10.0, 15.0)];
        let full = red(|d| tint(d, AREA, corners, [255, 0, 0], 1.0));
        assert!((180..=220).contains(&full.len()), "{}", full.len());
        assert!(full.contains(&(20, 15)) && !full.contains(&(11, 6)));
        let around = red(|d| frame(d, AREA, corners, [255, 0, 0], 2.0));
        assert!(around.contains(&(25, 10)) && !around.contains(&(20, 15)));
        let far = corners.map(|(x, y)| (x * 9.0 - 100.0, y * 9.0 - 100.0));
        red(|d| {
            tint(d, AREA, far, [255, 0, 0], 1.0);
            frame(d, AREA, far, [255, 0, 0], 3.0);
            knob(d, AREA, (-2.0, 29.0), 6.0, [255, 0, 0]);
        });
        let dot = red(|d| knob(d, AREA, (20.0, 15.0), 4.0, [255, 0, 0]));
        assert!((44..=60).contains(&dot.len()), "{}", dot.len());
    }
}
