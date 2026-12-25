//! The picture of an output: what a display can do with it – brightness, its own colours, HDR
//! ([`OutputPicture`], part of `OutputDetails`) – and what the display service sets for it:
//! [`Request::ConfigureBrightness`] and [`Request::ConfigureColour`] (right `ui.output-config`).

use super::{OutputId, Request};
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::ConfigureBrightness`].
pub(super) const BRIGHTNESS: u16 = 88;
/// Opcode of [`Request::ConfigureColour`].
pub(super) const COLOUR: u16 = 89;
/// Samples of each curve of a [`ColourMap`].
pub const CURVE_SAMPLES: usize = 256;
/// Largest entry of a [`ColourMap`]'s matrix (16.0 in 1/65536): no display is further from sRGB.
pub const MAX_MATRIX_ENTRY: i32 = 16 << 16;

/// What an output can do with its picture, as its driver and its own data say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutputPicture {
    /// Its brightness now, in permille; `None`: it cannot be set (or the display has not said so yet).
    pub brightness: Option<u16>,
    /// Red, green, blue and white of the display as (x, y) in 1/1024; `None`: it does not say.
    pub primaries: Option<[(u16, u16); 4]>,
    /// Its gamma × 100; 0: it does not say.
    pub gamma_centi: u16,
    /// The display takes HDR pictures (PQ curve).
    pub hdr_display: bool,
    /// What our picture is shown with has the bits for it (more than 8 for each colour).
    pub hdr_plane: bool,
}

impl OutputPicture {
    pub(super) fn encode(&self, w: &mut Writer) {
        w.bool(self.brightness.is_some())
            .u16(self.brightness.unwrap_or(0));
        w.bool(self.primaries.is_some());
        for (x, y) in self.primaries.unwrap_or_default() {
            w.u16(x).u16(y);
        }
        w.u16(self.gamma_centi)
            .bool(self.hdr_display)
            .bool(self.hdr_plane);
    }

    pub(super) fn decode(r: &mut Reader<'_>) -> Result<OutputPicture, WireError> {
        let (known, permille) = (r.bool()?, r.u16()?);
        if permille > 1000 {
            return Err(WireError::BadValue);
        }
        let said = r.bool()?;
        let mut primaries = [(0, 0); 4];
        for p in &mut primaries {
            *p = (r.u16()?, r.u16()?);
        }
        if primaries.iter().any(|p| p.0 > 1024 || p.1 > 1024) {
            return Err(WireError::BadValue);
        }
        Ok(OutputPicture {
            brightness: known.then_some(permille),
            primaries: said.then_some(primaries),
            gamma_centi: r.u16()?,
            hdr_display: r.bool()?,
            hdr_plane: r.bool()?,
        })
    }
}

/// The colours of a display: what an sRGB picture goes through before it is shown. The light of an
/// sRGB value (its own curve is fixed) times [`ColourMap::matrix`] is the light each channel of the
/// display has to give; its curve says which value gives that light.
#[derive(Clone, PartialEq, Eq)]
pub struct ColourMap {
    /// From sRGB light to the display's, rows red, green, blue, in 1/65536.
    pub matrix: [i32; 9],
    /// For each channel the value (0 to 65535) that gives the light `(i / 255)²`, for each sample
    /// `i` (the square spends the samples where the eye sees steps, in the dark).
    pub curves: [[u16; CURVE_SAMPLES]; 3],
}

impl core::fmt::Debug for ColourMap {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "ColourMap({:?}, …)", self.matrix)
    }
}

impl ColourMap {
    fn encode(&self, w: &mut Writer) {
        for m in self.matrix {
            w.i32(m);
        }
        for v in self.curves.iter().flatten() {
            w.u16(*v);
        }
    }

    fn decode(r: &mut Reader<'_>) -> Result<ColourMap, WireError> {
        let mut map = ColourMap {
            matrix: [0; 9],
            curves: [[0; CURVE_SAMPLES]; 3],
        };
        for m in &mut map.matrix {
            *m = r.i32()?;
        }
        for v in map.curves.iter_mut().flatten() {
            *v = r.u16()?;
        }
        if map.is_sound() {
            Ok(map)
        } else {
            Err(WireError::BadValue)
        }
    }

    /// Whether the entries are in range and no curve falls (a picture would come out broken).
    pub fn is_sound(&self) -> bool {
        self.matrix
            .iter()
            .all(|m| (-MAX_MATRIX_ENTRY..=MAX_MATRIX_ENTRY).contains(m))
            && self
                .curves
                .iter()
                .all(|c| c.windows(2).all(|p| p[0] <= p[1]))
    }
}

/// Encodes the body of the two requests; others write nothing.
pub(super) fn encode(request: &Request, w: &mut Writer) {
    match request {
        Request::ConfigureBrightness { output, permille } => {
            w.u32(output.0).u16(*permille);
        }
        Request::ConfigureColour { output, map } => {
            w.u32(output.0).bool(map.is_some());
            if let Some(map) = map {
                map.encode(w);
            }
        }
        _ => {}
    }
}

/// Decodes the body of the two requests.
pub(super) fn decode(opcode: u16, r: &mut Reader<'_>) -> Result<Request, WireError> {
    let output = OutputId(r.u32()?);
    if opcode == BRIGHTNESS {
        let permille = r.u16()?;
        if permille > 1000 {
            return Err(WireError::BadValue);
        }
        return Ok(Request::ConfigureBrightness { output, permille });
    }
    let map = if r.bool()? {
        Some(Box::new(ColourMap::decode(r)?))
    } else {
        None
    };
    Ok(Request::ConfigureColour { output, map })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(request: &Request, opcode: u16) -> Result<Request, WireError> {
        Request::decode(opcode, &request.encode().unwrap()[8..])
    }

    fn map() -> ColourMap {
        let curve = core::array::from_fn(|i| (i * 257) as u16);
        ColourMap {
            matrix: [65_536, 0, 0, -12, 65_536, 0, 0, 7, 65_536],
            curves: [curve; 3],
        }
    }

    #[test]
    fn both_requests_round_trip_and_wrong_values_are_refused() {
        let output = OutputId(3);
        let dim = Request::ConfigureBrightness {
            output,
            permille: 250,
        };
        assert_eq!(round(&dim, BRIGHTNESS).unwrap(), dim);
        let too_much = Request::ConfigureBrightness {
            output,
            permille: 1001,
        };
        assert_eq!(round(&too_much, BRIGHTNESS), Err(WireError::BadValue));
        for map in [None, Some(Box::new(map()))] {
            let colour = Request::ConfigureColour { output, map };
            assert_eq!(round(&colour, COLOUR).unwrap(), colour);
        }
        // a curve that falls, an entry no display needs
        let mut falls = map();
        falls.curves[1][9] = 0;
        let mut wild = map();
        wild.matrix[4] = MAX_MATRIX_ENTRY + 1;
        for bad in [falls, wild] {
            let map = Some(Box::new(bad));
            let colour = Request::ConfigureColour { output, map };
            assert_eq!(round(&colour, COLOUR), Err(WireError::BadValue));
        }
    }
}
