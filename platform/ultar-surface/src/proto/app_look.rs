//! The person's look for every app window ([`Request::ConfigureAppLook`] from the display
//! service, [`Event::AppLook`] to every client): the theme in effect, the accent colour, the
//! text size and the theme pack. An app window follows it at once without a new start and
//! without a right of its own on the bus (UI plan B3, scenario S07). The words are checked here
//! only for their shape; their meaning is `ultar-look`'s.

use super::{Event, Request};
use crate::wire::{Reader, WireError, Writer};

/// Longest accent word.
pub const MAX_ACCENT: usize = 16;
/// Longest theme pack id.
pub const MAX_PACK_ID: usize = 32;
/// Smallest and largest text size in percent.
pub const FONT_PERCENT: (u16, u16) = (80, 200);

/// The look of the app windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppLook {
    /// The light theme is in effect (else the dark one).
    pub light: bool,
    /// The accent colour's word (`gold`, `blue` …).
    pub accent: String,
    /// The text size in percent.
    pub font_percent: u16,
    /// The theme pack's id (`ultar`: the system's own look).
    pub pack: String,
}

fn word(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl AppLook {
    pub(super) fn encode(&self, w: &mut Writer) {
        w.bool(self.light)
            .str(&self.accent, MAX_ACCENT)
            .u16(self.font_percent)
            .str(&self.pack, MAX_PACK_ID);
    }

    pub(super) fn decode(r: &mut Reader<'_>) -> Result<AppLook, WireError> {
        let look = AppLook {
            light: r.bool()?,
            accent: r.str(MAX_ACCENT)?,
            font_percent: r.u16()?,
            pack: r.str(MAX_PACK_ID)?,
        };
        let (lo, hi) = FONT_PERCENT;
        let ok = (lo..=hi).contains(&look.font_percent) && word(&look.accent) && word(&look.pack);
        ok.then_some(look).ok_or(WireError::BadValue)
    }
}

/// Opcode of [`Request::ConfigureAppLook`].
pub const REQUEST_OPCODE: u16 = 65;
/// Opcode of [`Event::AppLook`].
pub const EVENT_OPCODE: u16 = 43;

/// Decodes [`Request::ConfigureAppLook`].
pub(super) fn decode_request(r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(Request::ConfigureAppLook(AppLook::decode(r)?))
}

/// Decodes [`Event::AppLook`].
pub(super) fn decode_event(r: &mut Reader<'_>) -> Result<Event, WireError> {
    Ok(Event::AppLook(AppLook::decode(r)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> AppLook {
        AppLook {
            light: true,
            accent: "teal".into(),
            font_percent: 130,
            pack: "sand".into(),
        }
    }

    #[test]
    fn the_look_round_trips_as_request_and_event() {
        let request = Request::ConfigureAppLook(look());
        assert_eq!(request.opcode(), REQUEST_OPCODE);
        let frame = request.encode().unwrap();
        assert_eq!(
            Request::decode(REQUEST_OPCODE, &frame[8..]).unwrap(),
            request
        );
        let event = Event::AppLook(look());
        assert_eq!(event.opcode(), EVENT_OPCODE);
        let frame = event.encode().unwrap();
        assert_eq!(Event::decode(EVENT_OPCODE, &frame[8..]).unwrap(), event);
    }

    #[test]
    fn odd_values_are_refused() {
        for bad in [
            AppLook {
                font_percent: 79,
                ..look()
            },
            AppLook {
                font_percent: 201,
                ..look()
            },
            AppLook {
                accent: "Teal".into(),
                ..look()
            },
            AppLook {
                pack: "../x".into(),
                ..look()
            },
        ] {
            let frame = Event::AppLook(bad.clone()).encode().unwrap();
            assert!(Event::decode(EVENT_OPCODE, &frame[8..]).is_err(), "{bad:?}");
        }
    }
}
