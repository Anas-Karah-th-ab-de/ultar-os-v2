//! The signs of the system the shell asks the compositor to draw (right
//! [`Rights::SHELL`](super::Rights::SHELL) only, UI plan §3.3 and rule R8): the badge
//! "Helper" on a window the helper operates, and the recording marks over everything
//! (camera green, microphone orange, screen / remote view / location blue) – also over a
//! fullscreen window. The shell takes what it passes on from the services that hand out
//! the camera, the microphone and the screen (bus topics `sensor.*`, `audio.mic_state`).

use super::request::Request;
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::MarkWindow`].
pub const MARK_WINDOW: u16 = 66;
/// Opcode of [`Request::SensorMarks`].
pub const SENSOR_MARKS: u16 = 67;

/// Which recording marks show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sensors {
    /// A program uses the camera (green).
    pub camera: bool,
    /// A program records the microphone (orange).
    pub microphone: bool,
    /// The screen is shared or seen from another device, or the location is read (blue).
    pub screen: bool,
}

/// Encodes the body of [`Request::MarkWindow`] and [`Request::SensorMarks`].
pub(super) fn encode(request: &Request, w: &mut Writer) {
    match request {
        Request::MarkWindow { window, helper } => {
            w.u32(*window).bool(*helper);
        }
        Request::SensorMarks { sensors } => {
            w.bool(sensors.camera)
                .bool(sensors.microphone)
                .bool(sensors.screen);
        }
        _ => {}
    }
}

/// Decodes the body of [`Request::MarkWindow`] (66) or [`Request::SensorMarks`] (67).
pub(super) fn decode(opcode: u16, r: &mut Reader<'_>) -> Result<Request, WireError> {
    if opcode == MARK_WINDOW {
        return Ok(Request::MarkWindow {
            window: r.u32()?,
            helper: r.bool()?,
        });
    }
    Ok(Request::SensorMarks {
        sensors: Sensors {
            camera: r.bool()?,
            microphone: r.bool()?,
            screen: r.bool()?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_round_trip_and_truncation_fails() {
        for request in [
            Request::MarkWindow {
                window: 7,
                helper: true,
            },
            Request::SensorMarks {
                sensors: Sensors {
                    camera: true,
                    microphone: false,
                    screen: true,
                },
            },
        ] {
            let frame = request.encode().unwrap();
            let body = &frame[crate::wire::HEADER..];
            assert_eq!(Request::decode(request.opcode(), body).unwrap(), request);
            assert!(Request::decode(request.opcode(), &body[..body.len() - 1]).is_err());
        }
        assert_eq!(
            Request::MarkWindow {
                window: 1,
                helper: false
            }
            .opcode(),
            MARK_WINDOW
        );
    }
}
