//! Cameras that send their pictures over a bulk endpoint (UVC 1.1 §2.4.3.2.2, OFFEN-PLAN 4.19): a
//! payload is longer than one transfer of a page. It ends with a short transfer, or when it is as
//! long as the camera said at the probe (`dwMaxPayloadTransferSize`). The same rules as in the USB
//! driver's process (`ultar-usbtreiber`, `uvc.rs` `Payload`, where they are tested).

use super::uvc::{Frames, MAX_FRAME};
use super::Hc;
use alloc::vec::Vec;

/// Endpoint type of the endpoint context: bulk IN.
pub(super) const BULK_IN: u32 = 6;

/// The payload that arrives.
#[derive(Default)]
pub(super) struct Payload {
    buf: Vec<u8>,
    /// Octets of it so far, also of one that is given up.
    seen: usize,
    /// It ends after so many octets at the latest.
    max: usize,
    lost: bool,
}

impl Payload {
    /// Payloads of a camera that asked for `max` octets each (0: it said nothing).
    pub(super) fn new(max: usize) -> Self {
        let most = MAX_FRAME + 256;
        Self { max: if max == 0 { most } else { max.min(most) }, ..Self::default() }
    }

    /// One transfer (`short`: it brought less than asked for); a whole payload goes to `frames`.
    pub(super) fn add(&mut self, data: &[u8], short: bool, ok: bool, frames: &mut Frames) {
        self.seen += data.len();
        let room = crate::heap::kernel(|| self.buf.try_reserve(data.len()).is_ok());
        if !ok || self.seen > self.max || !room {
            self.lost = true;
        } else {
            self.buf.extend_from_slice(data);
        }
        if short || self.seen >= self.max {
            frames.put(&self.buf, !self.lost);
            (self.seen, self.lost) = (0, false);
            self.buf.clear();
        }
    }
}

/// Ends a bulk stream: the camera has no other setting to go to, it stops at the endpoint's
/// CLEAR_FEATURE(ENDPOINT_HALT) (UVC 1.1 §4.3.1.1).
pub(super) fn stop(hc: &mut Hc, slot: u32, ep: u8) {
    let _ = hc.control(slot, 0x02, 0x01, 0, u16::from(ep), 0, 0);
}
