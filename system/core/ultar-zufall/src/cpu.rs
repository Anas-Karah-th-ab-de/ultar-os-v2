//! The check of the values the processor's RDSEED/RDRAND give.
//!
//! Known failures report success (CF = 1) with values that are no random numbers at all: AMD
//! family 15h/16h after a resume from suspend give `0xFFFF_FFFF_FFFF_FFFF` on every RDRAND
//! (Linux: "RDRAND gives funky smelling output"), and AMD Zen 5 gives 0 from RDSEED (AMD-SB-7055).
//! A hypervisor can also hand a fixed value through. The kernel takes a batch of several values
//! and hands it here before anything goes into the pool; a batch that fails is discarded whole
//! and the instruction is not used again until the next start.
//!
//! The chance that a working source fails this check is the chance that two of at most a few
//! dozen 64-bit values agree or one is all zeros or all ones: below 2^-50.

/// Why a batch of processor values was discarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdacht {
    /// A value of all zeros or all ones (the known AMD failures).
    Festwert,
    /// Two values of the batch, or a value and the last value of the previous batch, agree.
    Wiederholung,
}

/// Checks a batch of RDSEED/RDRAND values; `vorher` = the last value of the previous batch of the
/// same instruction, if there was one.
pub fn pruefen(werte: &[u64], vorher: Option<u64>) -> Result<(), Verdacht> {
    for (i, &v) in werte.iter().enumerate() {
        if v == 0 || v == u64::MAX {
            return Err(Verdacht::Festwert);
        }
        if vorher == Some(v) || werte[..i].contains(&v) {
            return Err(Verdacht::Wiederholung);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_values_pass() {
        assert_eq!(
            pruefen(&[0x1234_5678_9abc_def0, 0x0fed_cba9_8765_4321, 7], Some(9)),
            Ok(())
        );
        assert_eq!(pruefen(&[], None), Ok(()));
    }

    #[test]
    fn the_amd_failures_are_caught() {
        assert_eq!(pruefen(&[u64::MAX; 8], None), Err(Verdacht::Festwert));
        assert_eq!(pruefen(&[3, 0, 5], None), Err(Verdacht::Festwert));
    }

    #[test]
    fn repeated_values_are_caught() {
        assert_eq!(pruefen(&[0x42; 4], None), Err(Verdacht::Wiederholung));
        assert_eq!(pruefen(&[1, 2, 3, 2], None), Err(Verdacht::Wiederholung));
        // the same value as the last batch ended with (a single-value batch too)
        assert_eq!(pruefen(&[0x42], Some(0x42)), Err(Verdacht::Wiederholung));
    }
}
