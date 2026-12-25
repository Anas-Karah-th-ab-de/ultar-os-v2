//! What every app window takes from the accessibility settings (OFFEN-PLAN 1.9): the palette of
//! high contrast, less motion, and the time of a double click ([`Request::ConfigureAppEase`] from
//! the display service, [`Event::AppEase`] to every client). The larger text comes with the look
//! (`app_look.rs`). A message of its own: an app built before it passes it over (`Event::LAST`).

use super::{Event, Request, DEFAULT_DOUBLE_CLICK_MS, MAX_DOUBLE_CLICK_MS, MIN_DOUBLE_CLICK_MS};
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::ConfigureAppEase`].
pub const REQUEST_OPCODE: u16 = 96;
/// Opcode of [`Event::AppEase`].
pub const EVENT_OPCODE: u16 = 61;

/// The accessibility settings of the app windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppEase {
    /// The palette of high contrast instead of the theme's.
    pub high_contrast: bool,
    /// Less motion: knobs jump, progress rings stand still.
    pub reduce_motion: bool,
    /// Milliseconds between the two clicks of a double click.
    pub double_click_ms: u16,
}

impl Default for AppEase {
    /// The settings schema's defaults.
    fn default() -> Self {
        AppEase {
            high_contrast: false,
            reduce_motion: false,
            double_click_ms: DEFAULT_DOUBLE_CLICK_MS,
        }
    }
}

impl AppEase {
    pub(super) fn encode(self, w: &mut Writer) {
        w.bool(self.high_contrast)
            .bool(self.reduce_motion)
            .u16(self.double_click_ms);
    }

    fn decode(r: &mut Reader<'_>) -> Result<AppEase, WireError> {
        let ease = AppEase {
            high_contrast: r.bool()?,
            reduce_motion: r.bool()?,
            double_click_ms: r.u16()?,
        };
        let times = MIN_DOUBLE_CLICK_MS..=MAX_DOUBLE_CLICK_MS;
        let ok = times.contains(&ease.double_click_ms);
        ok.then_some(ease).ok_or(WireError::BadValue)
    }
}

/// Decodes [`Request::ConfigureAppEase`].
pub(super) fn decode_request(r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(Request::ConfigureAppEase(AppEase::decode(r)?))
}

/// Decodes [`Event::AppEase`].
pub(super) fn decode_event(r: &mut Reader<'_>) -> Result<Event, WireError> {
    Ok(Event::AppEase(AppEase::decode(r)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_survives_the_wire_and_a_time_out_of_range_does_not() {
        let ease = AppEase {
            high_contrast: true,
            reduce_motion: true,
            double_click_ms: 900,
        };
        let event = Event::AppEase(ease).encode().unwrap();
        let body = &event[crate::wire::HEADER..];
        assert_eq!(body, [1, 1, 132, 3]);
        assert_eq!(Event::decode(61, body).unwrap(), Event::AppEase(ease));
        let request = Request::ConfigureAppEase(ease).encode().unwrap();
        let body = &request[crate::wire::HEADER..];
        assert_eq!(
            Request::decode(96, body).unwrap(),
            Request::ConfigureAppEase(ease)
        );
        for ms in [MIN_DOUBLE_CLICK_MS - 1, MAX_DOUBLE_CLICK_MS + 1] {
            let bad = AppEase {
                double_click_ms: ms,
                ..ease
            };
            let frame = Event::AppEase(bad).encode().unwrap();
            assert!(Event::decode(61, &frame[crate::wire::HEADER..]).is_err());
        }
    }
}
