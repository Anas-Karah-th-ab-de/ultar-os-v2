//! Reads the colour profile of a display (ICC.1, versions 2 and 4): the light of its three
//! colours, their curves, and the correction calibration programs leave for the graphics card
//! (`vcgt`). Displays described by a matrix and curves only – a profile that has nothing but
//! tables (LUT) is refused.
//!
//! A profile is a file from outside: every offset, length and number is checked, and what does
//! not describe a display with red, green and blue is refused before anything is worked out.

use crate::colour::{Curve, Matrix, D50};
use ultar_bus::messages::display_service::MAX_PROFILE_BYTES;

/// Header; the number of tags follows it.
const HEADER: usize = 128;
/// Most tags looked through.
const MAX_TAGS: usize = 100;

/// Why a file is no profile this service can use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IccError {
    /// No ICC profile, or one of something else than a display with red, green and blue.
    NoDisplayProfile,
    /// A display profile made of tables only.
    TablesOnly,
    /// Lengths or numbers that cannot be.
    Broken,
}

impl std::fmt::Display for IccError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            IccError::NoDisplayProfile => "not a colour profile of a display",
            IccError::TablesOnly => "a profile made of tables only",
            IccError::Broken => "damaged",
        })
    }
}

impl std::error::Error for IccError {}

/// What a profile says about its display.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// Its name (may be empty).
    pub name: String,
    /// The light of red, green and blue (columns) in the connection space.
    pub colours: Matrix,
    /// For each channel: value to light.
    pub curves: [Curve; 3],
    /// For each channel: the value to send for a value (`vcgt`), where the profile has it.
    pub card: Option<[Curve; 3]>,
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    let b = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes(b.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    let b = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(b.try_into().ok()?))
}

/// A signed number with 16 bits behind the point.
fn fixed(b: &[u8], at: usize) -> Option<f64> {
    Some(f64::from(be32(b, at)? as i32) / 65_536.0)
}

/// The data of the first tag named `name`.
fn tag<'a>(data: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    let count = (be32(data, HEADER)? as usize).min(MAX_TAGS);
    let entry = (0..count)
        .map(|i| HEADER + 4 + i * 12)
        .find(|at| data.get(*at..*at + 4) == Some(name))?;
    let (from, len) = (be32(data, entry + 4)? as usize, be32(data, entry + 8)?);
    data.get(from..from.checked_add(len as usize)?)
}

/// An `XYZ ` value.
fn xyz(t: &[u8]) -> Option<[f64; 3]> {
    if t.get(..4)? != b"XYZ " {
        return None;
    }
    Some([fixed(t, 8)?, fixed(t, 12)?, fixed(t, 16)?])
}

/// A curve given by a formula (`para`), types 0 to 4 of ICC.1.
fn formula(t: &[u8]) -> Option<Curve> {
    let kind = be16(t, 8)?;
    let count = *[1usize, 3, 4, 5, 7].get(usize::from(kind))?;
    let mut p = [0.0; 7];
    for (i, v) in p.iter_mut().take(count).enumerate() {
        *v = fixed(t, 12 + i * 4)?;
    }
    let [g, a, b, c, d, e, f] = p;
    if g <= 0.0 || g > 20.0 {
        return None;
    }
    let power = |x: f64| (a * x + b).max(0.0).powf(g);
    let start = if a == 0.0 { 0.0 } else { -b / a };
    Some(Curve::of(|x| match kind {
        0 => x.powf(g),
        1 if x >= start => power(x),
        1 => 0.0,
        2 if x >= start => power(x) + c,
        2 => c,
        3 if x >= d => power(x),
        3 => c * x,
        _ if x >= d => power(x) + e,
        _ => c * x + f,
    }))
}

/// A tone curve (`curv` or `para`).
fn tone(t: &[u8]) -> Option<Curve> {
    if t.get(..4)? == b"para" {
        return formula(t);
    }
    if t.get(..4)? != b"curv" {
        return None;
    }
    match be32(t, 8)? as usize {
        0 => Some(Curve::of(|x| x)),
        1 => {
            let gamma = f64::from(be16(t, 12)?) / 256.0;
            (gamma > 0.0).then(|| Curve::of(|x| x.powf(gamma)))
        }
        n => points(t, 12, n, 2),
    }
}

/// The curve through `count` numbers of `size` bytes (1 or 2) from `at` on.
fn points(t: &[u8], at: usize, count: usize, size: usize) -> Option<Curve> {
    let end = count.checked_mul(size)?.checked_add(at)?;
    let points: Vec<f64> = (t.get(at..end)?.chunks_exact(size))
        .map(|p| match p {
            [a, b] => f64::from(u16::from_be_bytes([*a, *b])) / 65_535.0,
            _ => f64::from(p[0]) / 255.0,
        })
        .collect();
    Some(Curve::through(&points))
}

/// The three curves for the graphics card (`vcgt`, a private tag nearly every calibration
/// program writes): a table for one or three channels, or gamma with lower and upper end.
fn card(t: &[u8]) -> Option<[Curve; 3]> {
    if t.get(..4)? != b"vcgt" {
        return None;
    }
    if be32(t, 8)? == 1 {
        let one = |k: usize| {
            let at = 12 + k * 12;
            let (g, low, high) = (fixed(t, at)?, fixed(t, at + 4)?, fixed(t, at + 8)?);
            let sound = (0.05..=20.0).contains(&g) && (0.0..1.0).contains(&low) && high > low;
            sound.then(|| Curve::of(|x| low + (high - low) * x.powf(g)))
        };
        return Some([one(0)?, one(1)?, one(2)?]);
    }
    let [channels, count, size] = [be16(t, 12)?, be16(t, 14)?, be16(t, 16)?].map(usize::from);
    if !matches!(channels, 1 | 3) || count < 2 || !matches!(size, 1 | 2) {
        return None;
    }
    let one = |k: usize| points(t, 18 + (k % channels) * count * size, count, size);
    Some([one(0)?, one(1)?, one(2)?])
}

/// The name in the `desc` tag: plain text (version 2) or the first of several languages (4).
fn name(t: &[u8]) -> Option<String> {
    let text = match t.get(..4)? {
        b"desc" => {
            let len = be32(t, 8)? as usize;
            let text = t.get(12..len.checked_add(12)?)?;
            String::from_utf8_lossy(text).into_owned()
        }
        b"mluc" => {
            let (len, from) = (be32(t, 20)? as usize, be32(t, 24)? as usize);
            let text = t.get(from..from.checked_add(len)?)?;
            let units: Vec<u16> = (text.chunks_exact(2))
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => return None,
    };
    Some(text.trim_matches(['\0', ' ']).to_owned())
}

/// Reads a profile.
pub fn read(data: &[u8]) -> Result<Profile, IccError> {
    let is = |at: usize, what: &[u8]| data.get(at..at + what.len()) == Some(what);
    let display = is(36, b"acsp") && is(12, b"mntr") && is(16, b"RGB ") && is(20, b"XYZ ");
    if data.len() > MAX_PROFILE_BYTES || !display {
        return Err(IccError::NoDisplayProfile);
    }
    let size = be32(data, 0).ok_or(IccError::Broken)? as usize;
    let data = data.get(..size).ok_or(IccError::Broken)?;
    let colours = [tag(data, b"rXYZ"), tag(data, b"gXYZ"), tag(data, b"bXYZ")];
    let [Some(r), Some(g), Some(b)] = colours else {
        let tables = tag(data, b"A2B0").or_else(|| tag(data, b"B2A0"));
        return Err(tables.map_or(IccError::Broken, |_| IccError::TablesOnly));
    };
    let light = |t: &[u8]| xyz(t).ok_or(IccError::Broken);
    let (r, g, b) = (light(r)?, light(g)?, light(b)?);
    // together they are the display's white, which a profile states as D50
    for (i, white) in D50.iter().enumerate() {
        if (r[i] + g[i] + b[i] - white).abs() > 0.05 {
            return Err(IccError::Broken);
        }
    }
    let colours = Matrix::columns(r, g, b);
    if colours.inverse().is_none() {
        return Err(IccError::Broken);
    }
    let curve = |n: &[u8; 4]| tag(data, n).and_then(tone).ok_or(IccError::Broken);
    Ok(Profile {
        name: tag(data, b"desc").and_then(name).unwrap_or_default(),
        colours,
        curves: [curve(b"rTRC")?, curve(b"gTRC")?, curve(b"bTRC")?],
        card: tag(data, b"vcgt").and_then(card),
    })
}

#[cfg(test)]
#[path = "icc_tests.rs"]
pub(crate) mod tests;
