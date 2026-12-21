//! Where the clipboard's entry came from (OFFEN-PLAN 6.10, board *MeshClipboard*): the
//! clipboard bridge names the paired device of the entry it offers
//! ([`Request::BridgeSetOrigin`], right after `BridgeSetSelection`), and the compositor tells
//! the focused window with every offer whether the entry is another device's
//! ([`Event::SelectionOrigin`]), so its paste menu can say "Paste from KM One" with the kind,
//! the size and the age. Only the bridge can name a device; for a copy made on this device
//! the event names none.

use super::{Event, Request};
use crate::wire::{Reader, WireError, Writer};

/// Longest device name (bytes).
pub const MAX_ORIGIN_NAME: usize = 64;

/// Opcode of [`Request::BridgeSetOrigin`].
pub const REQUEST_OPCODE: u16 = 70;
/// Opcode of [`Event::SelectionOrigin`].
pub const EVENT_OPCODE: u16 = 48;

/// Another device's entry as the window learns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipOrigin {
    /// The paired device's name (data from the network).
    pub device: String,
    /// The entry is a picture (else text).
    pub image: bool,
    /// Its size: characters of a text, bytes of a picture.
    pub size: u32,
    /// Seconds since it arrived (the compositor's clock when the event was sent).
    pub age_s: u32,
}

impl ClipOrigin {
    fn encode(&self, w: &mut Writer) {
        w.str(&self.device, MAX_ORIGIN_NAME)
            .bool(self.image)
            .u32(self.size)
            .u32(self.age_s);
    }

    fn decode(r: &mut Reader<'_>) -> Result<ClipOrigin, WireError> {
        let origin = ClipOrigin {
            device: r.str(MAX_ORIGIN_NAME)?,
            image: r.bool()?,
            size: r.u32()?,
            age_s: r.u32()?,
        };
        let named = !origin.device.trim().is_empty() && !origin.device.contains(char::is_control);
        named.then_some(origin).ok_or(WireError::BadValue)
    }
}

/// Encodes the body of [`Request::BridgeSetOrigin`] (the age is ignored there: the
/// compositor counts it from the request).
pub(super) fn encode_request(origin: &ClipOrigin, w: &mut Writer) {
    origin.encode(w);
}

/// Decodes [`Request::BridgeSetOrigin`].
pub(super) fn decode_request(r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(Request::BridgeSetOrigin(ClipOrigin::decode(r)?))
}

/// Encodes the body of [`Event::SelectionOrigin`]: a flag, then the origin when there is one.
pub(super) fn encode_event(origin: &Option<ClipOrigin>, w: &mut Writer) {
    w.bool(origin.is_some());
    if let Some(o) = origin {
        o.encode(w);
    }
}

/// Decodes [`Event::SelectionOrigin`].
pub(super) fn decode_event(r: &mut Reader<'_>) -> Result<Event, WireError> {
    let origin = if r.bool()? {
        Some(ClipOrigin::decode(r)?)
    } else {
        None
    };
    Ok(Event::SelectionOrigin(origin))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> ClipOrigin {
        ClipOrigin {
            device: "KM One".into(),
            image: false,
            size: 214,
            age_s: 20,
        }
    }

    #[test]
    fn the_origin_travels_both_ways_and_a_nameless_one_is_refused() {
        let request = Request::BridgeSetOrigin(origin());
        assert_eq!(request.opcode(), REQUEST_OPCODE);
        let frame = request.encode().unwrap();
        assert_eq!(
            Request::decode(REQUEST_OPCODE, &frame[8..]).unwrap(),
            request
        );
        for event in [
            Event::SelectionOrigin(Some(origin())),
            Event::SelectionOrigin(None),
        ] {
            assert_eq!(event.opcode(), EVENT_OPCODE);
            let frame = event.encode().unwrap();
            assert_eq!(Event::decode(EVENT_OPCODE, &frame[8..]).unwrap(), event);
        }
        for bad in ["", "  ", "a\nb"] {
            let mut o = origin();
            o.device = bad.into();
            let frame = Request::BridgeSetOrigin(o).encode().unwrap();
            assert!(
                Request::decode(REQUEST_OPCODE, &frame[8..]).is_err(),
                "{bad:?}"
            );
        }
    }
}
