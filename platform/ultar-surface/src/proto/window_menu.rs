//! The window menu (board *WindowMenu*, DESKTOP-SPEC §5.2): Alt+Space or the secondary button on a
//! title bar asks the shell for it ([`Event::WindowMenu`]); what is chosen comes back as
//! [`WindowAction`](super::WindowAction), `MoveToWorkspace` or [`Request::WindowToOutput`].

use super::{Event, OutputId, Request};
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Event::WindowMenu`].
pub const EVENT_OPCODE: u16 = 59;
/// Opcode of [`Request::WindowToOutput`].
pub const WINDOW_TO_OUTPUT: u16 = 93;

pub(crate) fn encode_event((window, x, y): (u32, i32, i32), w: &mut Writer) {
    w.u32(window).i32(x).i32(y);
}

pub(crate) fn decode_event(r: &mut Reader<'_>) -> Result<Event, WireError> {
    Ok(Event::WindowMenu {
        window: r.u32()?,
        x: r.i32()?,
        y: r.i32()?,
    })
}

pub(crate) fn decode_request(r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(Request::WindowToOutput {
        window: r.u32()?,
        output: OutputId(r.u32()?),
    })
}
