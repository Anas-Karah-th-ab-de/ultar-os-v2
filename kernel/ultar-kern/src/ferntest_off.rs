//! The shipped kernel's side of the laboratory's remote test (`ferntest.rs`, cargo feature
//! `ferntest`): nothing. Without the feature the flag file `ultar/ferntest` is never read, no log
//! is written to a start partition or into firmware variables, and no record loop is started.
//! The callers (start, timer, kernel stop, the kernel's loops) stay the same in both builds.

/// The mark of a kernel without the remote test, read from the kernel file by
/// `tools/release/check-kern-ferntest.sh` (build-kern.sh, the system tree, the release and the CI's kernel
/// gate refuse a kernel without it or with the mark of `ferntest.rs`, OFFEN-PLAN 7.1b).
pub static KENNUNG: [u8; 26] = *b"ULTAR-KENNUNG:FERNTEST=AUS";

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

/// No flag file to look for. Keeps [`KENNUNG`] in the kernel file (the linker drops what no code uses).
pub fn starten() {
    core::hint::black_box(&KENNUNG);
}

/// A kernel stop halts the machine (the caller does).
pub fn nach_absturz() {}

/// Nothing to log, no deadline to check.
pub fn tick() {}

/// Power-off switches the machine off.
#[inline(always)]
pub fn statt_aus() {}

/// A halt stays a halt.
#[inline(always)]
pub fn vor_halt() {}

/// No key sequence is looked for.
#[inline(always)]
pub fn taste(_code: u16, _unten: bool) {}

/// As [`taste`].
#[inline(always)]
pub fn usb_bericht(_alt: &[u8; 8], _neu: &[u8; 8]) {}

/// No test whose end the timer interrupt would watch.
#[inline(always)]
pub fn uhr() {}
