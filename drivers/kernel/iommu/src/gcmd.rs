//! Writing the Global Command register (VT-d 11.4.4) without switching anything off by accident.
//!
//! GCMD is write-only. Some of its bits are **persistent** – they switch a function on for as long
//! as they are written as 1 (translation TE 31, queued invalidation QIE 26, interrupt remapping
//! IRE 25, compatibility-format interrupts CFI 23) – the others are **one-shot** commands (set root
//! table pointer 30, write buffer flush 27, set interrupt remap table pointer 24). Every write must
//! therefore carry the persistent bits as they are now (read from GSTS, same positions); writing a
//! command alone would switch translation off.

/// The persistent bits (GSTS shows them at the same positions).
pub const PERSISTENT: u32 = 1 << 31 | 1 << 26 | 1 << 25 | 1 << 23;

/// The value to write to GCMD: the persistent state from `gsts`, plus `set`, minus `clear`
/// (one-shot bits in `gsts` are status bits and are never copied).
pub fn value(gsts: u32, set: u32, clear: u32) -> u32 {
    ((gsts & PERSISTENT) | set) & !clear
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_keeps_what_is_on() {
        let te_qie = 1 << 31 | 1 << 26;
        // write buffer flush (27) with translation and queued invalidation on
        assert_eq!(value(te_qie | 1 << 30, 1 << 27, 0), te_qie | 1 << 27);
        // switching interrupt remapping on keeps the rest
        assert_eq!(value(te_qie, 1 << 25, 0), te_qie | 1 << 25);
        // switching translation off only clears its own bit
        assert_eq!(value(te_qie | 1 << 25, 0, 1 << 31), 1 << 26 | 1 << 25);
        // one-shot status bits (RTPS 30, WBFS 27, IRTPS 24) are never written back
        assert_eq!(value(1 << 30 | 1 << 27 | 1 << 24, 0, 0), 0);
    }
}
