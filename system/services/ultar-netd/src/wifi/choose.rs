//! Which access point of a network to join when several carry its name (a router with a
//! 2.4 GHz and a 5 GHz radio, several access points in a house).
//!
//! The strongest signal alone picks the wrong one: 2.4 GHz reaches further, so the 2.4 GHz
//! radio of a router is almost always the louder one, while its 5 GHz radio is several times
//! faster (wider channels, 802.11ac) and less crowded. The rule, as other systems have it: an
//! access point in the 5 GHz band (or above) whose signal is good enough to hold its rates
//! goes before every 2.4 GHz one; among equals the stronger signal decides. A 5 GHz access
//! point too weak for that competes by its signal like any other.

use super::core::Seen;

/// From this signal on (1/100 dBm) an access point above 2.4 GHz is preferred: -70 dBm, about
/// where 5 GHz still carries its middle rates.
pub const USABLE_FAST_MBM: i32 = -7000;

/// The first frequency (MHz) above the 2.4 GHz band.
const ABOVE_2G4_MHZ: u32 = 4900;

/// The order of preference: a usable access point above 2.4 GHz first, then the signal.
pub fn rank(freq_mhz: u32, signal_mbm: i32) -> (bool, i32) {
    (
        freq_mhz >= ABOVE_2G4_MHZ && signal_mbm >= USABLE_FAST_MBM,
        signal_mbm,
    )
}

/// The access point to join among those of one network.
pub fn best(candidates: impl Iterator<Item = Seen>) -> Option<Seen> {
    // the first of equals wins (the list comes strongest first)
    candidates.reduce(|a, b| {
        if rank(b.bss.freq_mhz, b.bss.signal_mbm) > rank(a.bss.freq_mhz, a.bss.signal_mbm) {
            b
        } else {
            a
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_hal_netlink::nl80211::Bss;
    use ultar_netproto::ie::Security;

    fn seen(n: u8, freq_mhz: u32, dbm: i32) -> Seen {
        Seen {
            ssid: b"Code-Craft-tech".to_vec(),
            bss: Bss {
                bssid: [0x34, 0x0a, 0x33, 0xf5, 0x3a, n],
                freq_mhz,
                signal_mbm: dbm * 100,
                capability: 0x11,
                ies: Vec::new(),
            },
            security: Security::Wpa2Personal,
            known: true,
            connected: false,
        }
    }

    fn pick(list: Vec<Seen>) -> u8 {
        best(list.into_iter()).unwrap().bss.bssid[5]
    }

    #[test]
    fn a_usable_5_ghz_access_point_goes_before_a_louder_2_4_ghz_one() {
        // the owner's router: channel 1 at -37 dBm, channel 36 at -53 dBm
        assert_eq!(
            pick(vec![seen(0xd7, 2412, -37), seen(0xd8, 5180, -53)]),
            0xd8
        );
        assert_eq!(
            pick(vec![seen(0xd8, 5180, -53), seen(0xd7, 2412, -37)]),
            0xd8
        );
        // right at the limit it still counts
        assert_eq!(pick(vec![seen(1, 2437, -30), seen(2, 5500, -70)]), 2);
    }

    #[test]
    fn a_5_ghz_access_point_too_weak_loses_to_2_4_ghz() {
        assert_eq!(
            pick(vec![seen(0xd7, 2412, -50), seen(0xd8, 5180, -80)]),
            0xd7
        );
        assert_eq!(
            pick(vec![seen(0xd8, 5180, -71), seen(0xd7, 2412, -65)]),
            0xd7
        );
        // both weak: the signal decides, whatever the band
        assert_eq!(pick(vec![seen(1, 2412, -85), seen(2, 5180, -78)]), 2);
    }

    #[test]
    fn among_equals_the_stronger_signal_decides() {
        assert_eq!(
            pick(vec![
                seen(1, 5180, -60),
                seen(2, 5745, -48),
                seen(3, 2412, -20)
            ]),
            2
        );
        assert_eq!(pick(vec![seen(1, 2412, -60), seen(2, 2462, -48)]), 2);
        // 6 GHz counts as fast too
        assert_eq!(pick(vec![seen(1, 2412, -40), seen(2, 5955, -66)]), 2);
        assert_eq!(pick(vec![seen(7, 2412, -40)]), 7);
        assert!(best(Vec::new().into_iter()).is_none());
    }
}
