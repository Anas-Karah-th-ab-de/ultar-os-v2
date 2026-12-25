//! 802.11ax: rates against the tables of the standard, elements as Linux sent them and others put
//! together byte by byte.

use super::*;
use crate::{ht, vht};
use alloc::vec;

/// The rates in the tables of IEEE 802.11ax-2021 (27.5), one stream, guard interval 0.8 µs, in
/// units of 100 kbit/s.
const TABLE: [(u16, [u32; 12]); 4] = [
    (20, [86, 172, 258, 344, 516, 688, 774, 860, 1032, 1147, 1290, 1434]),
    (40, [172, 344, 516, 688, 1032, 1376, 1549, 1721, 2065, 2294, 2581, 2868]),
    (80, [360, 721, 1081, 1441, 2162, 2882, 3243, 3603, 4324, 4804, 5404, 6005]),
    (160, [721, 1441, 2162, 2882, 4324, 5765, 6485, 7206, 8647, 9608, 10809, 12010]),
];

#[test]
fn rates_are_those_of_the_standard() {
    for (mhz, row) in TABLE {
        for (mcs, want) in (0u8..).zip(row) {
            let kbit = |streams| Rate { mhz, streams, mcs }.kbit();
            assert_eq!((kbit(1) + 50) / 100, want, "{mhz} MHz, MCS {mcs}");
            assert!(kbit(2).abs_diff(2 * kbit(1)) <= 1);
        }
    }
}

/// Both maps of a pair the same.
fn maps(m: u16) -> Vec<u8> {
    [m.to_le_bytes(), m.to_le_bytes()].concat()
}

/// The capabilities: widths, then the pairs of maps.
fn capable(widths: u8, pairs: &[u16]) -> Vec<u8> {
    let mut b = vec![EXT_HE_CAP, 0x0d, 1, 0x88, 0x1a, 0x40, 0, widths];
    b.extend_from_slice(&[0x20, 0xce, 0x12, 0x6c, 0, 0xc6, 0x0b, 0x11, 0x44, 0]);
    pairs.iter().for_each(|&m| b.extend(maps(m)));
    [vec![EID_EXTENSION, b.len() as u8], b].concat()
}

fn operation(colour: u8) -> Vec<u8> {
    vec![EID_EXTENSION, 7, EXT_HE_OP, 0xf4, 0x3f, 0, colour, 0xfc, 0xff]
}

/// The older elements of a network on channel 36 that is this wide.
fn older(mhz: u16) -> Vec<u8> {
    let mut b = ht::capabilities(mhz > 20);
    b.extend([ht::EID_HT_OP, 22, 36, if mhz > 20 { 5 } else { 0 }]);
    b.extend([0; 20]);
    b.extend(vht::capabilities());
    let op = match mhz {
        160 => [1, 42, 50],
        80 => [1, 42, 0],
        _ => [0, 0, 0],
    };
    b.extend([&[vht::EID_VHT_OP, 5][..], &op, &[0xfc, 0xff]].concat());
    b
}

fn network(mhz: u16, widths: u8, pairs: &[u16]) -> Vec<u8> {
    [older(mhz), capable(widths, pairs), operation(0x3f)].concat()
}

/// Two streams with MCS 0–11, and with MCS 0–7 only.
const FULL: u16 = 0xfffa;
const PLAIN: u16 = 0xfff0;

#[test]
fn what_an_access_point_offers() {
    let at = |ies: &[u8], most: u16| HePeer::parse(ies, false).unwrap().best(most).unwrap();
    let rate = |mhz, streams, mcs| Rate { mhz, streams, mcs };
    let all = network(160, 0x0c, &[FULL, FULL]);
    let p = HePeer::parse(&all, false).unwrap();
    assert_eq!((p.widest, p.colour), (160, Some(63)));
    assert_eq!(at(&all, 160), rate(160, 2, 11));
    assert_eq!(rate(160, 2, 11).kbit() / 1000, 2401);
    // the country, or this station, allows less
    assert_eq!((at(&all, 80), at(&all, 20)), (rate(80, 2, 11), rate(20, 2, 11)));
    // it can 160 MHz, its network is 80 or 40 or 20 MHz wide
    for mhz in [80, 40, 20] {
        assert_eq!(at(&network(mhz, 0x0c, &[FULL, FULL]), 160), rate(mhz, 2, 11));
    }
    // its network is 160 MHz wide for 802.11ac, with 802.11ax it receives 80
    assert_eq!(at(&network(160, 0x04, &[FULL]), 160), rate(80, 2, 11));
    // MCS 0–7 at 160 MHz still beats 0–11 at 80; one stream at 160 does not beat two at 80
    assert_eq!(at(&network(160, 0x0c, &[FULL, PLAIN]), 160), rate(160, 2, 7));
    assert_eq!(at(&network(160, 0x0c, &[FULL, 0xfffe]), 160), rate(80, 2, 11));
}

/// Elements of access points with 802.11ax as Linux 7.3 showed them to a searching station
/// (25.12.2026, `mac80211_hwsim`, `wpa_supplicant` 2.11 as the access point): the HT, VHT and HE
/// ones, on channel 36 with 40 and with 20 MHz, on channel 6.
const LINUX_40: &str = concat!(
    "2d1afe031bffff0000000000000000000001000000000000000000003d162405000000000000000000000000",
    "0000000000000000bf0cfa048003aaaa0000aaaa0000c005002600fcffff16230178c81a400004bfce000000",
    "0000000000fafffaffff0724f03f0083fcff",
);
const LINUX_20: &str = concat!(
    "2d1afc031bffff0000000000000000000001000000000000000000003d162400000000000000000000000000",
    "0000000000000000bf0cfa048003aaaa0000aaaa0000c005002400fcffff16230178c81a400004bfce000000",
    "0000000000fafffaffff0724f03f00bdfcff",
);
const LINUX_LOW: &str = concat!(
    "2d1afc031bffff0000000000000000000001000000000000000000003d160600000000000000000000000000",
    "0000000000000000ff16230178c81a400002bfce0000000000000000fafffaffff0724f03f00b9fcff",
);

#[test]
fn an_access_point_of_linux_is_read() {
    use crate::tests::hex;
    let fastest = |mhz| Some(Rate { mhz, streams: 2, mcs: 11 });
    for (ies, low, mhz, kbit) in [(LINUX_40, false, 40, 573_529), (LINUX_20, false, 20, 286_764), (LINUX_LOW, true, 20, 286_764)] {
        let p = HePeer::parse(&hex(ies), low).unwrap();
        assert_eq!((p.widest, p.colour), (mhz, None), "its colour is switched off");
        assert_eq!(p.best(160), fastest(mhz));
        assert_eq!(p.best(160).unwrap().kbit(), kbit);
        // the same bytes without the HE elements: 802.11ac or 802.11n
        let at = ies.find("ff1623").unwrap();
        assert_eq!(HePeer::parse(&hex(&ies[..at]), low), None);
    }
}

#[test]
fn every_rate_is_one_both_know() {
    // one stream up to MCS 9, the second one up to MCS 7
    let p = HePeer::parse(&network(40, 0x04, &[0xfff1]), false).unwrap();
    let r = p.rates(160);
    assert_eq!(r.len(), 2 * (10 + 8));
    assert!(r.iter().all(|r| r.mhz <= 40 && r.mcs <= if r.streams == 1 { 9 } else { 7 }));
    assert_eq!(p.best(160), Some(Rate { mhz: 40, streams: 2, mcs: 7 }));
    assert_eq!(p.rates(10), []);
    assert_eq!(p.best(10), None);
}

#[test]
fn at_2_4_ghz_the_widths_mean_something_else() {
    let wide = |widths: u8| HePeer::parse(&network(40, widths, &[FULL]), true).unwrap().widest;
    assert_eq!((wide(0x02), wide(0x04), wide(0)), (40, 20, 20));
    // and at 5 GHz a card for 2.4 GHz widths only stays at 20 MHz
    assert_eq!(HePeer::parse(&network(80, 0x02, &[FULL]), false).unwrap().widest, 20);
}

#[test]
fn older_networks_say_160_mhz_their_own_way() {
    let with = |op: [u8; 3]| {
        let mut ies = network(80, 0x0c, &[FULL, FULL]);
        let at = ies.windows(2).position(|w| w == [vht::EID_VHT_OP, 5]).unwrap();
        ies[at + 2..at + 5].copy_from_slice(&op);
        HePeer::parse(&ies, false).unwrap().widest
    };
    assert_eq!(with([2, 50, 0]), 160);
    assert_eq!(with([1, 42, 50]), 160);
    // two blocks of 80 MHz: the one with the primary channel counts
    assert_eq!((with([1, 42, 155]), with([3, 42, 155])), (80, 80));
    assert_eq!((with([1, 42, 0]), with([0, 0, 0]), with([9, 1, 1])), (80, 40, 40));
}

#[test]
fn the_colour_may_be_off() {
    let colour = |c: u8| {
        let ies = [older(80), capable(0x04, &[FULL]), operation(c)].concat();
        HePeer::parse(&ies, false).unwrap().colour
    };
    assert_eq!((colour(1), colour(0x40 | 7)), (Some(1), Some(7)));
    assert_eq!((colour(0x80 | 7), colour(0)), (None, None));
}

#[test]
fn what_is_no_802_11ax_is_none() {
    assert_eq!(HePeer::parse(&older(80), false), None);
    assert_eq!(HePeer::parse(&[], false), None);
    // without the operation element, without a stream, without the maps the widths announce
    assert_eq!(HePeer::parse(&[older(80), capable(0x04, &[FULL])].concat(), false), None);
    assert_eq!(HePeer::parse(&network(80, 0x04, &[0xffff]), false), None);
    assert_eq!(HePeer::parse(&network(160, 0x0c, &[FULL]), false), None);
    // cut anywhere: none, or the whole
    let whole = network(160, 0x0c, &[FULL, FULL]);
    let p = HePeer::parse(&whole, false);
    let from = older(160).len();
    assert!((from..whole.len()).all(|n| HePeer::parse(&whole[..n], false).is_none()));
    assert!(p.is_some());
    // every byte of the capabilities changed: no panic, never wider than the network
    for i in 0..whole.len() {
        for v in [0, 1, 0x7f, 0xff] {
            let mut ies = whole.clone();
            ies[i] = v;
            let r = HePeer::parse(&ies, false);
            assert!(r.is_none_or(|p| p.widest <= 160 && p.rates(160).len() <= 8 * 12));
        }
    }
}
