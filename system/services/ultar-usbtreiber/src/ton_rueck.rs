//! The feedback endpoint of an asynchronous sound output (USB Audio 2.0): its transfers stay queued,
//! `ton.rs` reads the rate the card asks for from them.

use crate::arena::Ring;
use crate::ton::{IOC, ISP, SIA, TRB_ISOCH};
use crate::xhci::Controller;
use std::collections::VecDeque;

/// Feedback transfers queued, and the bytes each has in the feedback page.
pub(crate) const FB_TDS: usize = 8;
pub(crate) const FB_SLOT: usize = 64;

/// The feedback endpoint of an asynchronous output.
pub(crate) struct Fb {
    pub(crate) dci: u32,
    pub(crate) ring: Ring,
    pub(crate) page: usize,
    pub(crate) packet: usize,
    pub(crate) high_speed: bool,
    /// Queued transfers `(address of the block, slot)`.
    pub(crate) inflight: VecDeque<(u64, usize)>,
}

impl Fb {
    pub(crate) fn arm(&mut self, c: &Controller, i: usize) {
        let at = self.page + i * FB_SLOT;
        let control = TRB_ISOCH << 10 | IOC | ISP | SIA;
        let t = self
            .ring
            .push(&c.a, (c.a.addr(at), self.packet as u32, control));
        self.inflight.push_back((t, i));
    }
}
