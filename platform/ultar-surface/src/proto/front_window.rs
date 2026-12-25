//! Which window the person works in, for the helper's look at the screen (right
//! [`Rights::CAPTURE`](super::Rights::CAPTURE); OFFEN-PLAN 5.2a, `sight.focus` of the plan):
//! [`Request::FrontWindow`] is answered by [`Event::FrontWindow`] with the app and the title.
//! What [`Request::CaptureMasked`] leaves black has no name here either: while the session is
//! locked, a system dialog is open or a password is typed in the window, the answer is empty.

use super::types::{MAX_APP_ID, MAX_TITLE};
use super::Event;
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::FrontWindow`](super::Request::FrontWindow).
pub const REQUEST_OPCODE: u16 = 71;
/// Opcode of [`Event::FrontWindow`].
pub const EVENT_OPCODE: u16 = 49;

/// The window with the keyboard focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontWindow {
    /// Application id of its client (a hint, not an identity).
    pub app_id: String,
    /// Its title (data of the app).
    pub title: String,
}

/// Encodes the body of [`Event::FrontWindow`]: a flag, then the window when there is one.
pub(super) fn encode_event(front: &Option<FrontWindow>, w: &mut Writer) {
    w.bool(front.is_some());
    if let Some(front) = front {
        w.str(&front.app_id, MAX_APP_ID)
            .str(&front.title, MAX_TITLE);
    }
}

/// Decodes [`Event::FrontWindow`].
pub(super) fn decode_event(r: &mut Reader<'_>) -> Result<Event, WireError> {
    let front = if r.bool()? {
        Some(FrontWindow {
            app_id: r.str(MAX_APP_ID)?,
            title: r.str(MAX_TITLE)?,
        })
    } else {
        None
    };
    Ok(Event::FrontWindow(front))
}

#[cfg(test)]
mod tests {
    use super::super::Request;
    use super::*;

    #[test]
    fn the_window_in_front_travels_both_ways() {
        let frame = Request::FrontWindow.encode().unwrap();
        let body = &frame[crate::wire::HEADER..];
        assert_eq!(
            Request::decode(REQUEST_OPCODE, body).unwrap(),
            Request::FrontWindow
        );
        let front = FrontWindow {
            app_id: "org.ultar.editor".into(),
            title: "ملاحظات.txt".into(),
        };
        for event in [Event::FrontWindow(Some(front)), Event::FrontWindow(None)] {
            assert_eq!(event.opcode(), EVENT_OPCODE);
            let frame = event.encode().unwrap();
            let body = &frame[crate::wire::HEADER..];
            assert_eq!(Event::decode(EVENT_OPCODE, body).unwrap(), event);
            assert!(Event::decode(EVENT_OPCODE, &body[..body.len() - 1]).is_err());
        }
    }
}
