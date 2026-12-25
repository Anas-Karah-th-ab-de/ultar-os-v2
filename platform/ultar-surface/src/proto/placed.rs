//! A background or bar of the shell on another display than the main one
//! ([`Request::SurfaceOnOutput`], the setting `bar.displays`, OFFEN-PLAN 11.12).

use super::{OutputId, Request, SurfaceId};
use crate::wire::{Reader, WireError, Writer};

/// Opcode of [`Request::SurfaceOnOutput`].
pub const SURFACE_ON_OUTPUT: u16 = 94;

pub(crate) fn encode(surface: SurfaceId, output: OutputId, w: &mut Writer) {
    w.u32(surface.0).u32(output.0);
}

pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Request, WireError> {
    Ok(Request::SurfaceOnOutput {
        surface: SurfaceId(r.u32()?),
        output: OutputId(r.u32()?),
    })
}
