//! How a layer of a coloured glyph lies over the one below it (W3C "Compositing and Blending", the
//! modes of the font table `COLR`). Colours are premultiplied.

use super::colour::Px;
use rustybuzz::ttf_parser::colr::CompositeMode as Mode;

/// `above` laid over `below` with `mode`. The four modes that mix hue, saturation and brightness
/// lay it over plainly: no emoji font uses them.
pub(super) fn compose(mode: Mode, above: Px, below: Px) -> Px {
    let (a, b) = (above[3], below[3]);
    // Porter and Duff: how much of each stays
    let (of_above, of_below) = match mode {
        Mode::Clear => (0.0, 0.0),
        Mode::Source => (1.0, 0.0),
        Mode::Destination => (0.0, 1.0),
        Mode::DestinationOver => (1.0 - b, 1.0),
        Mode::SourceIn => (b, 0.0),
        Mode::DestinationIn => (0.0, a),
        Mode::SourceOut => (1.0 - b, 0.0),
        Mode::DestinationOut => (0.0, 1.0 - a),
        Mode::SourceAtop => (b, 1.0 - a),
        Mode::DestinationAtop => (1.0 - b, a),
        Mode::Xor => (1.0 - b, 1.0 - a),
        Mode::Plus => (1.0, 1.0),
        _ => (1.0, 1.0 - a),
    };
    let Some(blend) = blend_of(mode).filter(|_| a > 0.0 && b > 0.0) else {
        return std::array::from_fn(|i| (above[i] * of_above + below[i] * of_below).min(1.0));
    };
    let mixed = |i: usize| {
        let both = a * b * blend(below[i] / b, above[i] / a);
        (1.0 - b) * above[i] + (1.0 - a) * below[i] + both
    };
    [mixed(0), mixed(1), mixed(2), a + b - a * b]
}

/// How one channel of the colour below (first) and above (second) mix where both are; `None`: they
/// do not.
fn blend_of(mode: Mode) -> Option<fn(f32, f32) -> f32> {
    Some(match mode {
        Mode::Multiply => |b, s| b * s,
        Mode::Screen => |b, s| b + s - b * s,
        Mode::Overlay => |b, s| hard_light(s, b),
        Mode::HardLight => hard_light,
        Mode::SoftLight => soft_light,
        Mode::Darken => f32::min,
        Mode::Lighten => f32::max,
        Mode::Difference => |b, s| (b - s).abs(),
        Mode::Exclusion => |b, s| b + s - 2.0 * b * s,
        Mode::ColorDodge => |b, s| match (b, s) {
            (b, _) if b <= 0.0 => 0.0,
            (_, s) if s >= 1.0 => 1.0,
            (b, s) => (b / (1.0 - s)).min(1.0),
        },
        Mode::ColorBurn => |b, s| match (b, s) {
            (b, _) if b >= 1.0 => 1.0,
            (_, s) if s <= 0.0 => 0.0,
            (b, s) => 1.0 - ((1.0 - b) / s).min(1.0),
        },
        _ => return None,
    })
}

fn hard_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 {
        2.0 * b * s
    } else {
        let s = 2.0 * s - 1.0;
        b + s - b * s
    }
}

fn soft_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 {
        return b - (1.0 - 2.0 * s) * b * (1.0 - b);
    }
    let d = if b <= 0.25 {
        ((16.0 * b - 12.0) * b + 4.0) * b
    } else {
        b.sqrt()
    };
    b + (2.0 * s - 1.0) * (d - b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Px = [1.0, 0.0, 0.0, 1.0];
    const HALF_BLUE: Px = [0.0, 0.0, 0.5, 0.5];
    const NOTHING: Px = [0.0; 4];

    #[test]
    fn a_layer_lies_over_within_or_beside_the_one_below() {
        const HALF_RED: Px = [0.5, 0.0, 0.0, 0.5];
        let over = compose(Mode::SourceOver, HALF_BLUE, RED);
        assert_eq!(over, [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(compose(Mode::SourceIn, RED, HALF_BLUE), HALF_RED);
        assert_eq!(compose(Mode::SourceIn, RED, NOTHING), NOTHING);
        assert_eq!(compose(Mode::DestinationOut, HALF_BLUE, RED), HALF_RED);
        assert_eq!(compose(Mode::Clear, RED, RED), NOTHING);
        assert_eq!(compose(Mode::Plus, RED, RED), RED);
    }

    #[test]
    fn mixing_colours_keeps_the_ends() {
        for mode in [Mode::Multiply, Mode::Screen, Mode::Overlay, Mode::SoftLight] {
            // where only one is, it stays as it is
            assert_eq!(compose(mode, HALF_BLUE, NOTHING), HALF_BLUE, "{mode:?}");
            assert_eq!(compose(mode, NOTHING, RED), RED, "{mode:?}");
        }
        let grey = |v: f32| [v, v, v, 1.0];
        assert_eq!(compose(Mode::Multiply, grey(0.5), grey(0.5)), grey(0.25));
        assert_eq!(compose(Mode::Screen, grey(0.5), grey(0.5)), grey(0.75));
        // a middle grey leaves the colour below alone, a light one brightens it
        assert_eq!(compose(Mode::SoftLight, grey(0.5), grey(0.4)), grey(0.4));
        assert!(compose(Mode::SoftLight, grey(1.0), grey(0.4))[0] > 0.6);
        assert_eq!(compose(Mode::ColorDodge, grey(1.0), grey(0.0)), grey(0.0));
        assert_eq!(compose(Mode::ColorBurn, grey(0.0), grey(1.0)), grey(1.0));
        assert_eq!(compose(Mode::Difference, grey(1.0), grey(0.25)), grey(0.75));
    }
}
