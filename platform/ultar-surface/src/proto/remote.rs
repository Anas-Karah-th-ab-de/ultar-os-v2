//! Showing this device to another one of the person (remote view,
//! `docs/archiv/integration/remote-view.md`): the picture of one window, and what the viewer does
//! on the screen or in that window. Only the screen service of the mesh holds the right
//! [`Rights::REMOTE_INPUT`](super::Rights::REMOTE_INPUT).
//!
//! The compositor keeps the viewer where the person let it: nothing arrives while the session
//! is locked, and in one window nothing leaves that window – a press where another window
//! covers it, a key while the person works elsewhere and every shortcut of the desktop go
//! nowhere. Text is text (every script, whatever layout this device types with).

use super::request::Request;
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::CaptureWindow`].
pub const CAPTURE_WINDOW: u16 = 80;
/// Opcode of [`Request::ViewerInput`].
pub const VIEWER_INPUT: u16 = 81;
/// Longest [`ViewerInput::Text`] in bytes.
pub const MAX_VIEWER_TEXT: usize = 256;

/// What the viewer did; positions are pixels of the picture it sees.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ViewerInput {
    /// The pointer moved.
    Move {
        /// Column.
        x: u32,
        /// Row.
        y: u32,
    },
    /// A button (Linux code) went down or up where the pointer is.
    Button {
        /// The code.
        code: u16,
        /// Down (`true`) or up.
        down: bool,
    },
    /// The wheel turned where the pointer is (positive: further down).
    Wheel {
        /// Notches.
        lines: i16,
    },
    /// A key (Linux code) went down or up.
    Key {
        /// The code.
        code: u16,
        /// Down (`true`) or up.
        down: bool,
    },
    /// The viewer typed this (at most [`MAX_VIEWER_TEXT`] bytes).
    Text(String),
}

/// Encodes the body of the two requests.
pub(super) fn encode(request: &Request, w: &mut Writer) {
    match request {
        Request::CaptureWindow { window, raise } => {
            w.u32(*window).bool(*raise);
        }
        Request::ViewerInput { window, input } => {
            w.u32(*window);
            match input {
                ViewerInput::Move { x, y } => w.u8(0).u32(*x).u32(*y),
                ViewerInput::Button { code, down } => w.u8(1).u16(*code).bool(*down),
                ViewerInput::Wheel { lines } => w.u8(2).i32(i32::from(*lines)),
                ViewerInput::Key { code, down } => w.u8(3).u16(*code).bool(*down),
                ViewerInput::Text(text) => w.u8(4).str(text, MAX_VIEWER_TEXT),
            };
        }
        _ => {}
    }
}

/// Decodes the body of [`Request::CaptureWindow`].
pub(super) fn decode_capture(r: &mut Reader<'_>) -> Result<Request, WireError> {
    let window = r.u32()?;
    let raise = r.bool()?;
    Ok(Request::CaptureWindow { window, raise })
}

/// Decodes the body of [`Request::ViewerInput`].
pub(super) fn decode_input(r: &mut Reader<'_>) -> Result<Request, WireError> {
    let window = r.u32()?;
    let input = match r.u8()? {
        0 => ViewerInput::Move {
            x: r.u32()?,
            y: r.u32()?,
        },
        1 => ViewerInput::Button {
            code: r.u16()?,
            down: r.bool()?,
        },
        2 => ViewerInput::Wheel {
            lines: i16::try_from(r.i32()?).map_err(|_| WireError::BadValue)?,
        },
        3 => ViewerInput::Key {
            code: r.u16()?,
            down: r.bool()?,
        },
        4 => ViewerInput::Text(r.str(MAX_VIEWER_TEXT)?),
        _ => return Err(WireError::BadValue),
    };
    Ok(Request::ViewerInput { window, input })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(input: ViewerInput) -> Request {
        Request::ViewerInput { window: 7, input }
    }

    #[test]
    fn the_requests_round_trip_and_truncation_fails() {
        let capture = Request::CaptureWindow {
            window: 7,
            raise: true,
        };
        let button = ViewerInput::Button {
            code: 0x110,
            down: true,
        };
        let key = ViewerInput::Key {
            code: 30,
            down: false,
        };
        for (request, opcode) in [
            (capture, CAPTURE_WINDOW),
            (input(ViewerInput::Move { x: 3, y: 4 }), VIEWER_INPUT),
            (input(button), VIEWER_INPUT),
            (input(ViewerInput::Wheel { lines: -3 }), VIEWER_INPUT),
            (input(key), VIEWER_INPUT),
            (input(ViewerInput::Text("سلام".into())), VIEWER_INPUT),
        ] {
            assert_eq!(request.opcode(), opcode);
            let frame = request.encode().unwrap();
            let body = &frame[crate::wire::HEADER..];
            assert_eq!(Request::decode(opcode, body).unwrap(), request);
            assert!(Request::decode(opcode, &body[..body.len() - 1]).is_err());
        }
    }

    #[test]
    fn an_unknown_kind_and_control_characters_are_refused() {
        assert!(Request::decode(VIEWER_INPUT, &[7, 0, 0, 0, 9]).is_err());
        let mut w = Writer::new(VIEWER_INPUT);
        w.u32(0).u8(4).u16(3).u8(b'a').u8(0x1b).u8(b'b');
        let frame = w.finish().unwrap();
        assert!(Request::decode(VIEWER_INPUT, &frame[crate::wire::HEADER..]).is_err());
    }
}
