//! Hop ids in use, per adapter and direction.
//!
//! Hop ids below [`FIRST`] are reserved (0 control, 1-7 fixed uses); protocol adapters use the
//! fixed ids of [`fixed`].

use crate::route::Route;
use alloc::collections::BTreeSet;

/// First hop id the manager hands out on lane adapters.
pub const FIRST: u16 = 8;

/// Fixed hop ids on protocol adapters.
pub mod fixed {
    /// PCIe adapters.
    pub const PCIE: u16 = 8;
    /// USB3 adapters.
    pub const USB3: u16 = 8;
    /// DP AUX (both directions).
    pub const DP_AUX: u16 = 8;
    /// DP main link (video).
    pub const DP_VIDEO: u16 = 9;
}

/// Hop ids in use.
#[derive(Default)]
pub struct Hops {
    used: BTreeSet<(Route, u8, bool, u16)>,
}

impl Hops {
    /// A free id that is free as output of `(ra, pa)` and as input of `(rb, pb)` (one link),
    /// within both limits; it is taken.
    pub fn take_link(&mut self, a: (Route, u8, u16), b: (Route, u8, u16)) -> Option<u16> {
        let max = a.2.min(b.2);
        let id = (FIRST..=max).find(|&h| {
            !self.used.contains(&(a.0, a.1, true, h)) && !self.used.contains(&(b.0, b.1, false, h))
        })?;
        self.used.insert((a.0, a.1, true, id));
        self.used.insert((b.0, b.1, false, id));
        Some(id)
    }

    /// Frees the id of a link again.
    pub fn free_link(&mut self, a: (Route, u8), b: (Route, u8), id: u16) {
        self.used.remove(&(a.0, a.1, true, id));
        self.used.remove(&(b.0, b.1, false, id));
    }

    /// Frees everything on a router (it was unplugged).
    pub fn forget_router(&mut self, r: Route) {
        self.used.retain(|k| k.0 != r);
    }

    /// Ids in use (for reports and tests).
    pub fn count(&self) -> usize {
        self.used.len()
    }
}
