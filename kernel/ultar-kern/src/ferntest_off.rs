//! The shipped kernel's side of the laboratory's remote test (`ferntest.rs`, cargo feature
//! `ferntest`): nothing. Without the feature the flag file `ultar/ferntest` is never read, no log
//! is written to a start partition or into firmware variables, and no record loop is started.
//! The callers (start, timer, kernel stop, the kernel's loops) stay the same in both builds.

/// Seconds from power-off to the clock alarm that starts the machine again.
const WECKER_S: u32 = 60;

/// End of the restart deadline of the `remote-test` build ([`crate::apic::arm_deadline`]): power
/// off with the clock alarm. Nothing arms that deadline in a shipped kernel.
pub fn ende() -> ! {
    crate::power::aus_mit_wecker(WECKER_S)
}

/// DMA protection is never switched off by a flag file.
pub fn noiommu() -> bool {
    false
}

/// No deadline to arm.
pub fn armieren() {}

/// No flag file to look for.
pub fn starten() {}

/// A kernel stop halts the machine (the caller does).
pub fn nach_absturz() {}

/// Nothing to log, no deadline to check.
pub fn tick() {}
