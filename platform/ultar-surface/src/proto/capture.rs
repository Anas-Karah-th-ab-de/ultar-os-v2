//! Reading the screen for the helper (right [`Rights::CAPTURE`](super::Rights::CAPTURE)):
//! like [`Request::Capture`], but every surface that can show what is not the helper's to
//! see comes black – system dialogs (passwords, permission prompts), the on-screen keyboard,
//! the lock and call screens, windows the compositor marks as secure, overlays and the
//! shell's sheets, menus and notifications (the helper's own sheet and figure among them).
//! The person's own screenshot (`Capture`) stays whole.

use super::request::Request;
use super::types::OutputId;
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::CaptureMasked`].
pub const CAPTURE_MASKED: u16 = 68;

/// Encodes the body of [`Request::CaptureMasked`].
pub(super) fn encode(request: &Request, w: &mut Writer) {
    if let Request::CaptureMasked { output } = request {
        w.u32(output.0);
    }
}

/// Decodes the body of [`Request::CaptureMasked`].
pub(super) fn decode(r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(Request::CaptureMasked {
        output: OutputId(r.u32()?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masked_capture_round_trips_and_truncation_fails() {
        let request = Request::CaptureMasked {
            output: OutputId(3),
        };
        assert_eq!(request.opcode(), CAPTURE_MASKED);
        let frame = request.encode().unwrap();
        let body = &frame[crate::wire::HEADER..];
        assert_eq!(Request::decode(CAPTURE_MASKED, body).unwrap(), request);
        assert!(Request::decode(CAPTURE_MASKED, &body[..body.len() - 1]).is_err());
    }
}
