//! What the shell alone may have shown of the helper over everything (right
//! [`Rights::SHELL`](super::Rights::SHELL), OFFEN-PLAN 5.4): the glow along the edges of the
//! screens while it listens or works, and which of the shell's popups is its figure.

use super::{Request, SurfaceId};
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::HelperSign`].
pub const REQUEST_OPCODE: u16 = 86;

/// The glow along the edges of the screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Glow {
    /// None.
    #[default]
    Off,
    /// The helper listens to what the person says.
    Listens,
    /// The helper works on a request.
    Works,
}

/// A sign of the helper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HelperSign {
    /// The glow of the edges. It is never drawn while the session is locked or a system dialog
    /// is open: around that one only the system's own frame shows.
    Glow(Glow),
    /// This popup of an own panel is the helper's figure: it stays where it is while the panel
    /// is hidden in place (`SetPanelHidden`); surface 0: none is.
    Figure(SurfaceId),
}

/// Encodes the body of [`Request::HelperSign`].
pub(super) fn encode(sign: HelperSign, w: &mut Writer) {
    match sign {
        HelperSign::Glow(glow) => w.u8(match glow {
            Glow::Off => 0,
            Glow::Listens => 1,
            Glow::Works => 2,
        }),
        HelperSign::Figure(surface) => w.u8(3).u32(surface.0),
    };
}

/// Decodes [`Request::HelperSign`].
pub(super) fn decode(r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(Request::HelperSign(match r.u8()? {
        0 => HelperSign::Glow(Glow::Off),
        1 => HelperSign::Glow(Glow::Listens),
        2 => HelperSign::Glow(Glow::Works),
        3 => HelperSign::Figure(SurfaceId(r.u32()?)),
        _ => return Err(WireError::BadValue),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signs_travel_both_ways() {
        let glows = [Glow::Off, Glow::Listens, Glow::Works].map(HelperSign::Glow);
        let figures = [0, 7].map(|n| HelperSign::Figure(SurfaceId(n)));
        for sign in glows.into_iter().chain(figures) {
            let request = Request::HelperSign(sign);
            assert_eq!(request.opcode(), REQUEST_OPCODE);
            let frame = request.encode().unwrap();
            let body = &frame[crate::wire::HEADER..];
            assert_eq!(Request::decode(REQUEST_OPCODE, body).unwrap(), request);
        }
        assert!(Request::decode(REQUEST_OPCODE, &[9]).is_err());
    }
}
