//! Why the engine did not take the certificate of a site (OFFEN-PLAN 2.25): what it found, and of
//! that the one reason the window tells the person.

/// What the engine found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BadCertificate {
    /// Everything that is wrong with it: bits of GLib's `GTlsCertificateFlags`.
    pub faults: u8,
    /// Since when it counts (seconds since 1970; 0: not known).
    pub from: i64,
    /// Until when.
    pub until: i64,
}

/// Bits of [`BadCertificate::faults`].
mod bit {
    /// Nobody this device knows vouches for it.
    pub const ISSUER: u8 = 1;
    /// It was made out for another name.
    pub const NAME: u8 = 1 << 1;
    /// It does not count yet.
    pub const EARLY: u8 = 1 << 2;
    /// It has expired.
    pub const EXPIRED: u8 = 1 << 3;
    /// It was taken back.
    pub const REVOKED: u8 = 1 << 4;
    /// It is made in a way that can be forged.
    pub const WEAK: u8 = 1 << 5;
}

/// The reason, in the order in which one goes before another. Moments are seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flaw {
    /// It was taken back.
    Revoked,
    /// By the clock of this device it does not count yet. No site shows one like that, so the
    /// clock is wrong; one that starts in 1970 says it of every site.
    Clock {
        /// What the clock says.
        now: i64,
        /// Since when the certificate counts.
        from: i64,
    },
    /// It was made out for another name.
    Name,
    /// It has expired, if the clock of this device is right.
    Expired {
        /// What the clock says.
        now: i64,
        /// Until when the certificate counted.
        until: i64,
    },
    /// Nobody this device knows vouches for it.
    Issuer,
    /// It is made in a way that can be forged.
    Weak,
    /// The engine does not say what.
    Other,
}

impl BadCertificate {
    /// The reason to name, when the clock of this device says `now`.
    pub fn flaw(self, now: i64) -> Flaw {
        let has = |bit: u8| self.faults & bit != 0;
        let (from, until) = (self.from, self.until);
        if has(bit::REVOKED) {
            Flaw::Revoked
        } else if has(bit::EARLY) && from > now {
            Flaw::Clock { now, from }
        } else if has(bit::NAME) {
            Flaw::Name
        } else if has(bit::EXPIRED) && until > 0 {
            Flaw::Expired { now, until }
        } else if has(bit::ISSUER) {
            Flaw::Issuer
        } else if has(bit::WEAK) {
            Flaw::Weak
        } else {
            Flaw::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_reason_is_named_the_gravest_or_the_one_that_explains_the_others() {
        let (now, from, until) = (2_000, 3_000, 1_000);
        let flaw = |faults: u8| {
            let certificate = BadCertificate {
                faults,
                from,
                until,
            };
            certificate.flaw(now)
        };
        assert_eq!(flaw(0b111_1111), Flaw::Revoked);
        assert_eq!(flaw(0b010_1111), Flaw::Clock { now, from });
        assert_eq!(flaw(0b010_1011), Flaw::Name);
        assert_eq!(flaw(0b010_1001), Flaw::Expired { now, until });
        assert_eq!(flaw(0b010_0001), Flaw::Issuer);
        assert_eq!(flaw(0b010_0000), Flaw::Weak);
        assert_eq!(flaw(0b100_0000), Flaw::Other);
        assert_eq!(flaw(0), Flaw::Other, "not said");
    }

    #[test]
    fn a_day_the_engine_does_not_know_is_not_named() {
        let nothing_known = |faults: u8| BadCertificate {
            faults,
            ..BadCertificate::default()
        };
        assert_eq!(nothing_known(bit::EARLY).flaw(2_000), Flaw::Other);
        assert_eq!(nothing_known(bit::EXPIRED).flaw(2_000), Flaw::Other);
    }
}
