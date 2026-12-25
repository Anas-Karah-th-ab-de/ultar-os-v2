//! Die Karte stilllegen (Familie BZ): keine Unterbrechung mehr, kein Zugriff auf den Speicher, die Firmware zurückgesetzt.
//! Für das Abmelden zur Laufzeit (OFFEN-PLAN 3.20) und nach einem gescheiterten Start; vorher lief die Firmware weiter, bis
//! der Rechner ausging. Unterlage: der offene Linux-Treiber `iwlwifi` (BSD-3-Clause) als Beschreibung.

use crate::boot::{CSR_GP_CNTRL, CSR_HW_REV, CSR_INT_MASK, GP_BZ_MAC_ACCESS_REQ, GP_MAC_INIT, GP_MAC_STATUS, GP_ROM_START, GP_SW_RESET};
use crate::trans::{Hw, CSR_INT, CSR_MSIX_HW_CAUSE};

/// Keine neuen Zugriffe auf den Speicher: die Bitte und die Bestätigung der Karte.
pub(crate) const GP_MASTER_OFF: u32 = 1 << 29;
pub(crate) const GP_MASTER_IS_OFF: u32 = 1 << 28;
/// Masken der MSI-X-Ursachen (1 = gesperrt): Empfang und Senden, Hardware.
const CSR_MSIX_FH_MASK: u64 = 0x2804;
const CSR_MSIX_HW_MASK: u64 = 0x280c;

/// Ob an der Stelle der Karte niemand mehr antwortet.
pub fn gone(h: &Hw) -> bool {
    h.r(CSR_HW_REV) == u32::MAX
}

/// Legt die Karte still. `true`: sie hat bestätigt, dass sie keinen Speicher mehr anfasst – oder sie ist weg; erst dann
/// darf ihr Speicher zurückgehen. Zurückgesetzt wird sie in jedem Fall.
pub fn halt(h: &Hw) -> bool {
    if gone(h) {
        return true;
    }
    h.w(CSR_INT_MASK, 0);
    h.w(CSR_MSIX_FH_MASK, u32::MAX);
    h.w(CSR_MSIX_HW_MASK, u32::MAX);
    h.set(CSR_GP_CNTRL, GP_MASTER_OFF);
    let still = h.poll(CSR_GP_CNTRL, GP_MASTER_IS_OFF, 100);
    let v = h.r(CSR_GP_CNTRL) & !(GP_BZ_MAC_ACCESS_REQ | GP_MAC_INIT | GP_ROM_START);
    h.w(CSR_GP_CNTRL, v | GP_SW_RESET);
    crate::platform().sleep_us(15_000);
    if gone(h) {
        return true;
    }
    // nach dem Rücksetzen läuft auch der Takt der MAC nicht mehr; was an Ursachen anstand, ist alt
    let reset = h.r(CSR_GP_CNTRL) & GP_MAC_STATUS == 0;
    h.w(CSR_INT, u32::MAX);
    h.w(CSR_MSIX_HW_CAUSE, u32::MAX);
    still && reset
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{self, Bad};
    use crate::{boot, dev};

    /// Startet die Karte und stellt sie ein, wie es der Kern tut.
    fn up() -> Result<(), String> {
        let (log, t) = boot::start(&sim::ucode(), None);
        dev::install(t.ok_or(log)?).map(|_| ())
    }

    #[test]
    fn started_used_and_let_go_of_nothing_stays() {
        let _one = sim::alone();
        let s = sim::card(Bad::Nothing);
        for _ in 0..3 {
            up().unwrap();
            assert!(dev::present() && s.runs());
            assert!(s.pages() > 1000, "{} pages", s.pages());
            crate::lauf::retire();
            assert!(halt(&Hw::new()));
            crate::platform().dma_reset();
            assert_eq!((s.runs(), s.pages(), dev::present()), (false, 0, false));
        }
        assert_eq!(s.wrong(), 0, "touched memory that was given back");
    }

    #[test]
    fn a_crash_of_the_firmware_costs_no_memory() {
        let _one = sim::alone();
        let s = sim::card(Bad::Nothing);
        up().unwrap();
        let first = s.pages();
        for _ in 0..4 {
            s.crash();
            dev::poll(); // sees the crash
            assert!(dev::scan().is_err());
            s.later(4_000);
            dev::poll(); // starts it again
            assert!(s.restarts() > 0);
            assert!(up().is_ok() && s.runs());
            assert_eq!(s.pages(), first);
        }
        assert_eq!(s.wrong(), 0);
        crate::lauf::retire();
    }

    #[test]
    fn a_start_that_fails_leaves_nothing_behind() {
        let _one = sim::alone();
        for bad in [Bad::NotReady, Bad::NoClock, Bad::NoAlive, Bad::NoAnswer(2), Bad::NoAnswer(1), Bad::NoAnswer(0)] {
            let s = sim::card(bad);
            let (log, t) = boot::start(&sim::ucode(), None);
            assert!(t.is_none() && log.contains("error "), "{bad:?}: {log}");
            assert_eq!((s.pages(), s.runs(), s.wrong()), (0, false, 0), "{bad:?}: {log}");
            assert!(s.clock() < 30_000, "{bad:?} took {} ms", s.clock());
        }
    }

    #[test]
    fn a_card_that_does_not_confirm_keeps_its_memory() {
        let _one = sim::alone();
        let s = sim::card(Bad::MasterStuck);
        up().unwrap();
        crate::lauf::retire();
        assert!(!halt(&Hw::new()));
        assert!(s.pages() > 0 && !s.runs(), "reset all the same");
    }

    #[test]
    fn pulled_at_any_moment_everything_ends_soon() {
        let _one = sim::alone();
        let s = sim::card(Bad::Nothing);
        up().unwrap();
        crate::lauf::retire();
        let whole = s.accesses();
        for n in (0..whole).step_by(1 + whole as usize / 400) {
            let s = sim::card(Bad::Nothing);
            s.pull_after(n);
            if up().is_ok() {
                dev::poll();
                assert!(dev::scan().is_err() || n + 50 > whole, "after {n} of {whole}");
            }
            crate::lauf::retire();
            assert!(halt(&Hw::new()));
            assert!(s.clock() < 60_000, "after {n}: {} ms", s.clock());
            crate::platform().dma_reset();
            assert_eq!(s.pages(), 0);
        }
    }
}
