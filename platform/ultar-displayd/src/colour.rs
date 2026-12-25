//! The colours of a display: from an sRGB picture to the values that show the same colours on this
//! display, worked out from its profile (`crate::icc`) or from what the display says about itself,
//! together with the night light. The compositor gets the result as one matrix and three curves
//! (`Request::ConfigureColour`).

use ultar_surface::proto::{ColourMap, CURVE_SAMPLES, MAX_MATRIX_ENTRY};

/// Points of a [`Curve`].
const POINTS: usize = 1025;
/// White of the connection space of colour profiles (D50).
pub const D50: [f64; 3] = [0.9642, 1.0, 0.8249];

/// sRGB's red, green and blue (columns) in that space.
pub const SRGB: Matrix = Matrix([
    [0.436_074_7, 0.385_064_9, 0.143_080_4],
    [0.222_504_5, 0.716_878_6, 0.060_616_9],
    [0.013_932_2, 0.097_104_5, 0.714_173_3],
]);

/// Three rows of three.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [[f64; 3]; 3]);

impl Matrix {
    /// From its columns.
    pub fn columns(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Matrix {
        Matrix([0, 1, 2].map(|i| [a[i], b[i], c[i]]))
    }

    /// `self` times a column.
    pub fn apply(&self, v: [f64; 3]) -> [f64; 3] {
        self.0
            .map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
    }

    /// `self` times `other`.
    pub fn times(&self, other: &Matrix) -> Matrix {
        let column = |k: usize| self.apply([0, 1, 2].map(|i| other.0[i][k]));
        Matrix::columns(column(0), column(1), column(2))
    }

    /// The matrix that takes it back; `None` when there is none.
    pub fn inverse(&self) -> Option<Matrix> {
        let m = &self.0;
        let minor = |r: usize, c: usize| {
            let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
            m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
        };
        let det: f64 = (0..3).map(|c| m[0][c] * minor(0, c)).sum();
        // (the three colours of a display span about 0.1; next to nothing is a line, no display)
        if !det.is_finite() || det.abs() < 1e-4 {
            return None;
        }
        let rows = [0, 1, 2].map(|r| [0, 1, 2].map(|c| minor(c, r) / det));
        Some(Matrix(rows))
    }
}

/// A rising curve from 0..1 to 0..1.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve(Vec<f64>);

impl Curve {
    /// The curve of `f`; where it falls or leaves 0..1 it is held.
    pub fn of(f: impl Fn(f64) -> f64) -> Curve {
        let mut top = 0.0f64;
        let points = (0..POINTS).map(|i| {
            let y = f(i as f64 / (POINTS - 1) as f64);
            top = top.max(if y.is_finite() {
                y.clamp(0.0, 1.0)
            } else {
                0.0
            });
            top
        });
        Curve(points.collect())
    }

    /// The curve through points at equal distances (fewer than two: a straight line).
    pub fn through(points: &[f64]) -> Curve {
        Curve::of(|x| between(points, x).unwrap_or(x))
    }

    /// Its value at `x`.
    pub fn at(&self, x: f64) -> f64 {
        between(&self.0, x).unwrap_or(x)
    }

    /// Where it reaches `y` (the first place; an end for what it does not reach).
    pub fn place_of(&self, y: f64) -> f64 {
        let above = self.0.partition_point(|p| *p < y);
        let last = self.0.len().saturating_sub(1);
        if above == 0 {
            return 0.0;
        }
        if above > last {
            return 1.0;
        }
        let (a, b) = (self.0[above - 1], self.0[above]);
        (above as f64 - 1.0 + (y - a) / (b - a)) / last as f64
    }
}

fn between(points: &[f64], x: f64) -> Option<f64> {
    let last = points.len().checked_sub(1).filter(|l| *l > 0)?;
    let at = x.clamp(0.0, 1.0) * last as f64;
    let i = (at as usize).min(last - 1);
    Some(points[i] + (points[i + 1] - points[i]) * (at - i as f64))
}

/// sRGB's own curve: value to light.
pub fn srgb_light(x: f64) -> f64 {
    if x <= 0.040_45 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

/// How a display shows values: the light of its colours, its curves, and what has to be done to a
/// value before the display gets it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shows {
    colours: Matrix,
    curves: [Curve; 3],
    card: Option<[Curve; 3]>,
}

impl Shows {
    /// A display that shows sRGB (what one is taken for until a profile says otherwise).
    pub fn srgb() -> Shows {
        let c = Curve::of(srgb_light);
        Shows {
            colours: SRGB,
            curves: [c.clone(), c.clone(), c],
            card: None,
        }
    }

    /// As its profile says.
    pub fn profile(p: crate::icc::Profile) -> Shows {
        Shows {
            colours: p.colours,
            curves: p.curves,
            card: p.card,
        }
    }

    /// As its own data say: red, green, blue and white as (x, y) in 1/1024, gamma × 100 (0: 2.2).
    /// `None` when that is no display (colours on a line, a white outside of them).
    pub fn own(primaries: &[(u16, u16); 4], gamma_centi: u16) -> Option<Shows> {
        let light = |(x, y): (u16, u16)| {
            let (x, y) = (f64::from(x) / 1024.0, f64::from(y) / 1024.0);
            (y > 0.0).then(|| [x / y, 1.0, (1.0 - x - y) / y])
        };
        let [r, g, b, white] = primaries.map(light);
        let (r, g, b, white) = (r?, g?, b?, white?);
        // how much of each colour makes the white
        let parts = Matrix::columns(r, g, b).inverse()?.apply(white);
        if parts.iter().any(|p| *p <= 0.0) {
            return None;
        }
        let part = |c: [f64; 3], i: usize| c.map(|v| v * parts[i]);
        let colours = Matrix::columns(part(r, 0), part(g, 1), part(b, 2));
        let gamma = match gamma_centi {
            0 => 2.2,
            g => f64::from(g) / 100.0,
        };
        let c = Curve::of(|x| x.powf(gamma));
        Some(Shows {
            colours: to_d50(white).times(&colours),
            curves: [c.clone(), c.clone(), c],
            card: None,
        })
    }

    /// The map for the compositor; `tint` is the part of red, green and blue light the night light
    /// leaves. `None` when no display can be meant (its white would lack a colour).
    pub fn map(&self, tint: [f64; 3]) -> Option<Box<ColourMap>> {
        let mut m = self.colours.inverse()?.times(&SRGB);
        for row in &mut m.0 {
            // white is this display's white: every channel in full
            let whole: f64 = row.iter().sum();
            if whole < 0.1 {
                return None;
            }
            for (v, t) in row.iter_mut().zip(tint) {
                *v = *v / whole * t;
            }
        }
        let mut map = Box::new(ColourMap {
            matrix: [0; 9],
            curves: [[0; CURVE_SAMPLES]; 3],
        });
        for (to, v) in map.matrix.iter_mut().zip(m.0.iter().flatten()) {
            *to = ((v * 65_536.0).round() as i32).clamp(-MAX_MATRIX_ENTRY, MAX_MATRIX_ENTRY);
        }
        for (k, samples) in map.curves.iter_mut().enumerate() {
            for (i, s) in samples.iter_mut().enumerate() {
                let light = (i as f64 / (CURVE_SAMPLES - 1) as f64).powi(2);
                let value = self.curves[k].place_of(light);
                let value = self.card.as_ref().map_or(value, |c| c[k].at(value));
                *s = (value * 65_535.0).round() as u16;
            }
        }
        map.is_sound().then_some(map)
    }
}

/// Bradford's way from one white to D50.
fn to_d50(white: [f64; 3]) -> Matrix {
    const CONE: Matrix = Matrix([
        [0.8951, 0.2664, -0.1614],
        [-0.7502, 1.7135, 0.0367],
        [0.0389, -0.0685, 1.0296],
    ]);
    let (from, to) = (CONE.apply(white), CONE.apply(D50));
    let mut scale = Matrix([[0.0; 3]; 3]);
    for i in 0..3 {
        scale.0[i][i] = to[i] / from[i];
    }
    // (the matrix is a constant that has an inverse)
    CONE.inverse()
        .map_or(scale, |back| back.times(&scale).times(&CONE))
}

/// The part of red, green and blue light that makes white look like `kelvin`: 1 for the strongest,
/// so nothing gets brighter; 6500 and above leave everything.
pub fn warmth(kelvin: u16) -> [f64; 3] {
    if kelvin >= 6500 {
        return [1.0; 3];
    }
    // from XYZ to sRGB's light
    const TO_SRGB: Matrix = Matrix([
        [3.240_625_5, -1.537_208, -0.498_628_6],
        [-0.968_930_7, 1.875_756_1, 0.041_517_5],
        [0.055_710_1, -0.204_021_1, 1.056_995_9],
    ]);
    let light = |t: f64| {
        let (x, y) = black_body(t);
        let xyz = [x / y, 1.0, (1.0 - x - y) / y];
        TO_SRGB.apply(xyz).map(|v| v.max(0.0))
    };
    // against 6500 K on the same line, so that the way there has no step
    let (now, day) = (light(f64::from(kelvin.max(1667))), light(6500.0));
    let parts = [0, 1, 2].map(|i| now[i] / day[i]);
    let most = parts.iter().copied().fold(f64::MIN_POSITIVE, f64::max);
    parts.map(|p| p / most)
}

/// Where a glowing body of `t` kelvin lies as (x, y): the approximation of Kim et al. from 1667 K on.
fn black_body(t: f64) -> (f64, f64) {
    let u = 1000.0 / t;
    let cubic = |[a, b, c, d]: [f64; 4], v: f64| ((a * v + b) * v + c) * v + d;
    let x = if t <= 4000.0 {
        cubic([-0.266_123_9, -0.234_358_9, 0.877_695_6, 0.179_910], u)
    } else {
        cubic([-3.025_846_9, 2.107_037_9, 0.222_634_7, 0.240_390], u)
    };
    let y = if t <= 2222.0 {
        cubic([-1.106_381_4, -1.348_110_2, 2.185_558_32, -0.202_196_83], x)
    } else if t <= 4000.0 {
        cubic(
            [-0.954_947_6, -1.374_185_93, 2.091_370_15, -0.167_488_67],
            x,
        )
    } else {
        cubic([3.081_758, -5.873_386_7, 3.751_129_97, -0.370_014_83], x)
    };
    (x, y)
}

#[cfg(test)]
#[path = "colour_tests.rs"]
mod tests;
