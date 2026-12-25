//! The GT leaves operation for good (the driver leaves the device, OFFEN-PLAN 3.20): no interrupt, and one reset of
//! everything – engines, GuC and what lies between them. The reset of the GuC alone ([`crate::guc::reset`]) leaves an
//! engine running the job it was given; after this one nothing of the GT touches memory any more.
//!
//! The order follows the MIT-licensed Linux `xe` driver (`xe_gt.c`, `do_gt_reset`).

use crate::regs::{GDRST, GMD_ID, GRDOM_FULL};
use crate::{irq, Hw, Result};

/// Time for the reset.
const RESET_US: u32 = 5_000;

/// Whether the GT answers no more.
pub fn gone(hw: &mut impl Hw) -> bool {
    hw.read(GMD_ID) == u32::MAX
}

/// Interrupts off, everything reset. `Ok`: the hardware confirmed it, or it is gone. Needs the `Gt` domain awake.
pub fn halt(hw: &mut impl Hw) -> Result<()> {
    irq::disable(hw);
    hw.write(GDRST, GRDOM_FULL);
    match hw.wait_clear(GDRST, GRDOM_FULL, RESET_US) {
        Err(e) if !gone(hw) => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;
    use crate::Error;
    use alloc::boxed::Box;

    #[test]
    fn everything_is_reset_after_the_interrupts_went_off() {
        let mut s = Sim::new();
        s.on_write(GDRST, Box::new(|r, reg, _| _ = r.insert(reg, 0)));
        halt(&mut s).unwrap();
        assert_eq!(s.writes, [(irq::MSTR_TILE_INTR, 0), (GDRST, GRDOM_FULL)]);
    }

    #[test]
    fn a_reset_that_does_not_end_is_no_confirmation() {
        let mut s = Sim::new();
        assert!(matches!(halt(&mut s), Err(Error::Timeout { reg: GDRST, .. })));
        // gone meanwhile: nothing touches memory any more
        s.set(GMD_ID, u32::MAX);
        s.set(GDRST, u32::MAX);
        assert!(halt(&mut s).is_ok());
    }
}
