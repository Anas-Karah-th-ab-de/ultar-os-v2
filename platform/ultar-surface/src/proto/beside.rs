//! The free half beside a docked window (`windows.snap_suggest`, OFFEN-PLAN 11.12): the person
//! docked a window to one half of a display and nothing fills the other one. The shell is told
//! ([`Event::FreeHalf`]); a window chosen there comes back as [`Request::WindowBeside`].

use super::{Event, Request};
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Event::FreeHalf`].
pub const EVENT_OPCODE: u16 = 60;
/// Opcode of [`Request::WindowBeside`].
pub const WINDOW_BESIDE: u16 = 95;

/// Where the free half lies, in logical points of the desktop: its corner and its size.
pub type Half = (i32, i32, u32, u32);

pub(crate) fn encode_event((window, half): (u32, Half), w: &mut Writer) {
    let (x, y, width, height) = half;
    w.u32(window).i32(x).i32(y).u32(width).u32(height);
}

pub(crate) fn decode_event(r: &mut Reader<'_>) -> Result<Event, WireError> {
    Ok(Event::FreeHalf {
        window: r.u32()?,
        half: (r.i32()?, r.i32()?, r.u32()?, r.u32()?),
    })
}

pub(crate) fn decode_request(r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(Request::WindowBeside {
        window: r.u32()?,
        beside: r.u32()?,
    })
}
