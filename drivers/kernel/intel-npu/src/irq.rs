//! The NPU's interrupt (one MSI): the firmware queued a message (a job is done) or the MMU has
//! an event. The handler does not read the queues - it masks the sources that fired, so that an
//! unread queue cannot raise the interrupt again and again, and the kernel wakes whoever waits;
//! the next look at the queues ([`rearm`]) lets the sources through again.
//! Registers and order as the Linux `ivpu` driver describes them (`ivpu_hw.c` `ivpu_hw_irq_handler`,
//! `ivpu_hw_ip.c`, `ivpu_hw_btrs.c`). The buttress' own sources (ATS and UFI errors) stay masked.

use crate::hw::Hw;
use crate::regs::*;

/// The sources the driver listens to.
pub const SOURCES: u32 = ICB_HOST_IPC_FIFO | ICB_MMU_IRQS;

/// Lets the interrupt through (the firmware runs).
pub fn enable(hw: &mut impl Hw) {
    hw.write(ICB_CLEAR_0, SOURCES);
    hw.write(ICB_ENABLE_0, SOURCES);
    hw.write(BTRS_LOCAL_INT_MASK, u32::MAX);
    hw.write(BTRS_GLOBAL_INT_MASK, 0);
}

/// Masks the interrupt (before the NPU is powered down). The IP block must still be powered.
pub fn disable(hw: &mut impl Hw) {
    hw.write(BTRS_GLOBAL_INT_MASK, 1);
    hw.write(BTRS_LOCAL_INT_MASK, u32::MAX);
    hw.write(ICB_ENABLE_0, 0);
}

/// The handler's part: which of [`SOURCES`] fired (0: not this device's interrupt). Those are
/// acknowledged and masked until [`rearm`].
pub fn handle(hw: &mut impl Hw) -> u32 {
    hw.write(BTRS_GLOBAL_INT_MASK, 1);
    let status = hw.read(ICB_STATUS_0);
    let fired = if status == u32::MAX {
        0
    } else {
        status & SOURCES
    };
    if fired != 0 {
        hw.write(ICB_ENABLE_0, 0);
        hw.write(ICB_CLEAR_0, fired);
    }
    // unmasking lets a source that is still pending raise the interrupt again
    hw.write(BTRS_GLOBAL_INT_MASK, 0);
    fired
}

/// The queues were read: the sources may interrupt again.
pub fn rearm(hw: &mut impl Hw) {
    hw.write(ICB_ENABLE_0, SOURCES);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;

    #[test]
    fn a_message_is_acknowledged_and_masked_until_rearm() {
        let mut s = Sim::new();
        enable(&mut s);
        assert_eq!(
            (
                s.get(ICB_ENABLE_0),
                s.get(BTRS_GLOBAL_INT_MASK),
                s.get(BTRS_LOCAL_INT_MASK)
            ),
            (SOURCES, 0, u32::MAX)
        );
        s.set(ICB_STATUS_0, ICB_HOST_IPC_FIFO | 1 << 20);
        assert_eq!(handle(&mut s), ICB_HOST_IPC_FIFO);
        assert_eq!(s.writes_to(ICB_CLEAR_0), [SOURCES, ICB_HOST_IPC_FIFO]);
        assert_eq!(s.writes_to(BTRS_GLOBAL_INT_MASK), [0, 1, 0]);
        assert_eq!(s.get(ICB_ENABLE_0), 0);
        rearm(&mut s);
        assert_eq!(s.get(ICB_ENABLE_0), SOURCES);
    }

    #[test]
    fn foreign_and_dead_interrupts_change_nothing() {
        let mut s = Sim::new();
        enable(&mut s);
        s.set(ICB_STATUS_0, 1 << 20);
        assert_eq!(handle(&mut s), 0);
        s.set(ICB_STATUS_0, u32::MAX); // the device is gone
        assert_eq!(handle(&mut s), 0);
        assert_eq!(s.get(ICB_ENABLE_0), SOURCES);
        disable(&mut s);
        assert_eq!((s.get(ICB_ENABLE_0), s.get(BTRS_GLOBAL_INT_MASK)), (0, 1));
    }
}
