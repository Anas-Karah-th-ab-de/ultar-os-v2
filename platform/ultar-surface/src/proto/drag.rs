//! Dragging data between windows (OFFEN-PLAN 3.21): what the two sides of a drag hear before
//! something is dropped.
//!
//! [`Request::StartDrag`](super::Request::StartDrag) names the types of what is dragged. From
//! then on the surface under the pointer hears which types are offered and where the pointer is
//! – never the data, and of whose they are only whether they are its own app's. It says with
//! [`Request::AcceptDrag`](super::Request::AcceptDrag) whether it would take a drop there; the
//! pointer shows the answer, and the source learns the answer but not who gave it. Only the
//! window the person lets go over gets the data
//! ([`Event::DropOffer`], then [`Request::ReadDrop`](super::Request::ReadDrop)).

use super::types::{decode_mimes, encode_mimes};
use super::{Event, SurfaceId, TransferId};
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::AcceptDrag`](super::Request::AcceptDrag).
pub const REQUEST_OPCODE: u16 = 77;
/// Opcode of [`Event::Drag`].
pub const EVENT_OPCODE: u16 = 55;

/// What a client hears of a drag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DragEvent {
    /// Data is dragged over the surface (also over the source's own).
    Enter {
        /// The surface.
        surface: SurfaceId,
        /// Position (fixed point).
        x: i32,
        /// Position (fixed point).
        y: i32,
        /// Offered types.
        mimes: Vec<String>,
        /// It comes from this app itself (this window, or one of another process of the same
        /// user id). Only then a private type means what the app means by it: any app can
        /// offer a type of that name.
        own_app: bool,
    },
    /// The pointer moved over the surface.
    Motion {
        /// The surface.
        surface: SurfaceId,
        /// Position (fixed point).
        x: i32,
        /// Position (fixed point).
        y: i32,
    },
    /// The data left the surface, or the drag ended without a drop on it.
    Leave {
        /// The surface.
        surface: SurfaceId,
    },
    /// To the source: whether the window under the pointer takes a drop now.
    Taken {
        /// It does.
        taken: bool,
    },
    /// To the source: the drag is over.
    Ended {
        /// Dropped on a window that did not refuse it.
        dropped: bool,
    },
    /// To the source: the window it was dropped on reads it. The `SendRequest`s of this
    /// transfer ask for what was dragged, not for what is on the clipboard.
    Read {
        /// The transfer.
        transfer: TransferId,
    },
}

/// Encodes the body of [`Event::Drag`].
pub(super) fn encode_event(drag: &DragEvent, w: &mut Writer) {
    match drag {
        DragEvent::Enter {
            surface,
            x,
            y,
            mimes,
            own_app,
        } => {
            w.u8(0).u32(surface.0).i32(*x).i32(*y).bool(*own_app);
            encode_mimes(w, mimes);
        }
        DragEvent::Motion { surface, x, y } => {
            w.u8(1).u32(surface.0).i32(*x).i32(*y);
        }
        DragEvent::Leave { surface } => {
            w.u8(2).u32(surface.0);
        }
        DragEvent::Taken { taken } => {
            w.u8(3).bool(*taken);
        }
        DragEvent::Ended { dropped } => {
            w.u8(4).bool(*dropped);
        }
        DragEvent::Read { transfer } => {
            w.u8(5).u32(transfer.0);
        }
    }
}

/// Decodes [`Event::Drag`].
pub(super) fn decode_event(r: &mut Reader<'_>) -> Result<Event, WireError> {
    Ok(Event::Drag(match r.u8()? {
        0 => DragEvent::Enter {
            surface: SurfaceId(r.u32()?),
            x: r.i32()?,
            y: r.i32()?,
            own_app: r.bool()?,
            mimes: decode_mimes(r)?,
        },
        1 => DragEvent::Motion {
            surface: SurfaceId(r.u32()?),
            x: r.i32()?,
            y: r.i32()?,
        },
        2 => DragEvent::Leave {
            surface: SurfaceId(r.u32()?),
        },
        3 => DragEvent::Taken { taken: r.bool()? },
        4 => DragEvent::Ended { dropped: r.bool()? },
        5 => DragEvent::Read {
            transfer: TransferId(r.u32()?),
        },
        _ => return Err(WireError::BadValue),
    }))
}

#[cfg(test)]
mod tests {
    use super::super::Request;
    use super::*;

    #[test]
    fn a_drag_travels_both_ways() {
        let surface = SurfaceId(7);
        let answer = Request::AcceptDrag {
            surface,
            accept: true,
        };
        let frame = answer.encode().unwrap();
        let body = &frame[crate::wire::HEADER..];
        assert_eq!(Request::decode(REQUEST_OPCODE, body).unwrap(), answer);
        assert!(Request::decode(REQUEST_OPCODE, &body[..body.len() - 1]).is_err());
        let mimes = vec!["text/uri-list".to_owned(), "text/plain".to_owned()];
        let (x, y) = (256, -1);
        for drag in [
            DragEvent::Enter {
                surface,
                x,
                y,
                mimes,
                own_app: true,
            },
            DragEvent::Motion { surface, x, y },
            DragEvent::Leave { surface },
            DragEvent::Taken { taken: true },
            DragEvent::Ended { dropped: false },
            DragEvent::Read {
                transfer: TransferId(9),
            },
        ] {
            let event = Event::Drag(drag);
            assert_eq!(event.opcode(), EVENT_OPCODE);
            let frame = event.encode().unwrap();
            let body = &frame[crate::wire::HEADER..];
            assert_eq!(Event::decode(EVENT_OPCODE, body).unwrap(), event);
            assert!(Event::decode(EVENT_OPCODE, &body[..body.len() - 1]).is_err());
        }
        assert!(Event::decode(EVENT_OPCODE, &[6]).is_err(), "unknown part");
        assert_eq!(Event::LAST, EVENT_OPCODE, "a client passes higher ones over");
    }
}
