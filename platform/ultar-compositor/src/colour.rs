//! The colours of a display on the way to it (`Request::ConfigureColour`): every pixel of the composed
//! picture through the display's matrix and curves. Only what is presented goes through it – what
//! programs capture stays in sRGB – and only what changed is worked out again.
//!
//! sRGB value → light (its own curve) → matrix → the display's curve. With tables for each channel
//! and value that is nine additions and three look-ups a pixel, no multiplication.

use crate::geom::Rect;
use crate::pixels::Image;
use ultar_surface::proto::{ColourMap, CURVE_SAMPLES};

/// Steps of light in the last table: fine enough that the darkest sRGB values stay apart.
const LIGHT: usize = 1 << 14;
/// Bits below a step of light kept while adding up.
const FINE: u32 = 6;

/// A [`ColourMap`] made ready for pixels.
pub struct ColourTable {
    /// For each channel in and value: the light it adds to red, green and blue.
    light: Box<[[[i32; 3]; 256]; 3]>,
    /// For each channel out: the value of the display for each step of light.
    value: [Box<[u8]>; 3],
}

impl std::fmt::Debug for ColourTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ColourTable")
    }
}

/// The light (0 to 1) of an sRGB value (0 to 1).
pub fn srgb_light(v: f64) -> f64 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// The value of `curve` for `light` (0 to 1), between its samples at light `(i / 255)²`.
fn sample(curve: &[u16; CURVE_SAMPLES], light: f64) -> f64 {
    let at = light.clamp(0.0, 1.0).sqrt() * (CURVE_SAMPLES - 1) as f64;
    let i = (at as usize).min(CURVE_SAMPLES - 2);
    let (a, b) = (f64::from(curve[i]), f64::from(curve[i + 1]));
    (a + (b - a) * (at - i as f64)) / 65_535.0
}

impl ColourTable {
    /// The tables of `map`.
    pub fn new(map: &ColourMap) -> ColourTable {
        let unit = f64::from((LIGHT as u32 - 1) << FINE);
        let mut light = Box::new([[[0; 3]; 256]; 3]);
        for (from, by_value) in light.iter_mut().enumerate() {
            for (v, adds) in by_value.iter_mut().enumerate() {
                let given = srgb_light(v as f64 / 255.0) * unit;
                for (to, add) in adds.iter_mut().enumerate() {
                    *add = (f64::from(map.matrix[to * 3 + from]) / 65_536.0 * given).round() as i32;
                }
            }
        }
        let value = std::array::from_fn(|channel| {
            (0..LIGHT)
                .map(|i| {
                    let v = sample(&map.curves[channel], i as f64 / (LIGHT - 1) as f64);
                    (v * 255.0).round() as u8
                })
                .collect()
        });
        ColourTable { light, value }
    }

    /// One pixel (its alpha stays: an output is opaque).
    #[inline]
    pub fn pixel(&self, px: u32) -> u32 {
        let [_, r, g, b] = px.to_be_bytes().map(usize::from);
        let (r, g, b) = (&self.light[0][r], &self.light[1][g], &self.light[2][b]);
        let out = |k: usize| {
            let sum = (r[k] + g[k] + b[k]) >> FINE;
            u32::from(self.value[k][sum.clamp(0, LIGHT as i32 - 1) as usize])
        };
        px & 0xff00_0000 | out(0) << 16 | out(1) << 8 | out(2)
    }

    /// The picture to present for `from`: `before` with only `damage` worked out again, or all of
    /// it when there is none of this size. With it the damage to present.
    pub fn present(
        &self,
        from: &Image,
        before: Option<Image>,
        damage: Vec<Rect>,
    ) -> (Option<Image>, Vec<Rect>) {
        let same = |i: &Image| (i.width(), i.height()) == (from.width(), from.height());
        let (mut to, damage) = match before.filter(same) {
            Some(to) => (to, damage),
            None => match Image::new(from.width(), from.height(), 0) {
                Some(to) => (to, vec![from.bounds()]),
                None => return (None, damage),
            },
        };
        for area in &damage {
            self.copy(from, &mut to, area);
        }
        (Some(to), damage)
    }

    /// Works `area` of `to` out from `from` (both of the same size).
    pub fn copy(&self, from: &Image, to: &mut Image, area: &Rect) {
        let width = from.width() as usize;
        if (to.width(), to.height()) != (from.width(), from.height()) {
            return;
        }
        let Some(area) = area.intersect(&from.bounds()) else {
            return;
        };
        let (x, w) = (area.x as usize, area.w as usize);
        for y in area.y as usize..(area.y + area.h) as usize {
            let line = y * width + x..y * width + x + w;
            let (src, dst) = (&from.data()[line.clone()], &mut to.data_mut()[line]);
            for (d, s) in dst.iter_mut().zip(src) {
                *d = self.pixel(*s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The map of a display that is sRGB itself.
    fn srgb() -> ColourMap {
        let back = |light: f64| {
            if light <= 0.003_130_8 {
                light * 12.92
            } else {
                1.055 * light.powf(1.0 / 2.4) - 0.055
            }
        };
        let curve = std::array::from_fn(|i| {
            let light = (i as f64 / 255.0).powi(2);
            (back(light) * 65_535.0).round() as u16
        });
        ColourMap {
            matrix: [65_536, 0, 0, 0, 65_536, 0, 0, 0, 65_536],
            curves: [curve; 3],
        }
    }

    #[test]
    fn an_srgb_display_shows_the_picture_as_it_is() {
        let t = ColourTable::new(&srgb());
        for v in 0..256u32 {
            let grey = 0xff00_0000 | v << 16 | v << 8 | v;
            assert_eq!(t.pixel(grey), grey, "grey {v}");
            let red = 0xff00_0000 | v << 16;
            assert_eq!(t.pixel(red), red, "red {v}");
        }
    }

    #[test]
    fn the_matrix_mixes_light_and_not_values() {
        // a display whose red is made of half red and half green light
        let mut map = srgb();
        map.matrix = [32_768, 32_768, 0, 0, 65_536, 0, 0, 0, 65_536];
        let t = ColourTable::new(&map);
        // half the light of 255 is the value 188 of sRGB, not 128
        assert_eq!(t.pixel(0xffff_0000), 0xffbc_0000);
        assert_eq!(t.pixel(0xffff_ffff), 0xffff_ffff);
        // more light than there is, and less than none, stay at the ends
        map.matrix = [131_072, 0, 0, -65_536, 65_536, 0, 0, 0, 65_536];
        let t = ColourTable::new(&map);
        assert_eq!(t.pixel(0xffff_0000), 0xffff_0000);
        assert_eq!(t.pixel(0xffff_ff00), 0xffff_0000);
    }

    #[test]
    fn only_the_area_asked_for_is_worked_out() {
        let mut map = srgb();
        map.matrix = [0, 0, 65_536, 0, 65_536, 0, 65_536, 0, 0];
        let t = ColourTable::new(&map);
        let from = Image::new(8, 4, 0xffff_0000).unwrap();
        let mut to = Image::new(8, 4, 0xff12_3456).unwrap();
        t.copy(&from, &mut to, &Rect::new(6, 1, 9, 2));
        for y in 0..4 {
            for x in 0..8 {
                let inside = x >= 6 && (1..3).contains(&y);
                let want = if inside { 0xff00_00ff } else { 0xff12_3456 };
                assert_eq!(to.pixel(x, y), Some(want), "{x} {y}");
            }
        }
    }
}
