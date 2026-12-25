//! The rules of the country. No answer of a card has been recorded yet: the answers here are put
//! together from the published layout (`fw/api/nvm-reg.h`, version 8), byte by byte.

use super::*;
use crate::tests::{hex, trace};
use alloc::string::String;

const VALID: u32 = 1;
const ACTIVE: u32 = 1 << 3;
const RADAR: u32 = 1 << 4;
const INDOOR: u32 = 1 << 5;
/// 20, 40, 80 and 160 MHz.
const WIDTHS: u32 = 0xf << 8;

/// An answer: status, code, two bytes of padding, capabilities, time, area, source, three bytes
/// of padding, how many words, the words (`word` of a channel; the 6 GHz band is all allowed).
fn answer(country: &[u8; 2], source: u8, words: usize, word: impl Fn(u8) -> u32) -> Vec<u8> {
    let mut b = [&[0u8; 4][..], &[country[1], country[0], 0, 0], &[0xff, 0, 0, 0], &[0; 4], &[source, 0, 0, 0]].concat();
    b.extend((words as u32).to_le_bytes());
    let known = ORDER.iter().map(|&n| word(n));
    b.extend(known.chain(core::iter::repeat(VALID | ACTIVE | WIDTHS)).take(words).flat_map(u32::to_le_bytes));
    b
}

/// Europe as such an answer could look: 1–13, 36–48 inside, radar on 52–144, nothing above.
fn europe(n: u8) -> u32 {
    match n {
        1..=13 => VALID | ACTIVE | 0x3 << 8,
        36..=48 => VALID | ACTIVE | INDOOR | WIDTHS,
        52..=64 => VALID | RADAR | INDOOR | WIDTHS,
        100..=144 => VALID | RADAR | if n == 144 { 1 << 8 } else { WIDTHS },
        _ => 0,
    }
}

#[test]
fn the_question_and_what_the_firmware_reports() {
    assert_eq!(ask(WHATEVER, ASK), hex(trace::MCC)); // as Linux sent it to the card
    let b = ask(*b"DE", FROM_AIR);
    assert_eq!((b.len(), &b[..4]), (28, &[b'E', b'D', 5, 0][..]));
    assert!(b[4..].iter().all(|&x| x == 0));
    assert_eq!(changed(&[b'E', b'D', 5, 0]), Some((*b"DE", 5)));
    assert_eq!(changed(b"00\x01\0"), Some((*b"00", 1)));
    for bad in [&[][..], b"E", b"ED", b"eD\x05\0", &[0, 0, 5, 0]] {
        assert_eq!(changed(bad), None, "{bad:?}");
    }
}

#[test]
fn an_answer_says_what_every_channel_allows() {
    let r = Rules::parse(&answer(b"DE", FROM_AIR, 110, europe)).unwrap();
    assert_eq!((r.country, r.source, r.channels.len()), (*b"DE", 5, 13 + 8 + 12));
    let c36 = Channel { number: 36, speaks: true, radar: false, indoor: true, wide: true, wider: true };
    assert_eq!(r.on(36), Some(&c36));
    let c6 = Channel { number: 6, speaks: true, radar: false, indoor: false, wide: true, wider: false };
    assert_eq!(r.on(6), Some(&c6));
    assert!(r.on(52).is_some_and(|c| c.radar && !c.speaks));
    // forbidden: 14, and everything above 144 – although the 6 GHz band has channels 149 … too
    assert!([14, 68, 149, 165, 177].iter().all(|&n| r.on(n).is_none() && !r.may_start(n)));
    let may: Vec<u8> = (0..=255).filter(|&n| r.may_start(n)).collect();
    assert_eq!(may, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 36, 40, 44, 48]);
    // without the 6 GHz band the same
    assert_eq!(Rules::parse(&answer(b"DE", FROM_AIR, 51, europe)), Some(r));
}

#[test]
fn the_order_of_the_words_is_that_of_the_channels() {
    // each channel alone: it is found under its own number, and no other is
    for &only in &ORDER {
        let r = Rules::parse(&answer(b"US", 1, 110, |n| if n == only { VALID | ACTIVE } else { 0 })).unwrap();
        assert_eq!(r.channels.iter().map(|c| c.number).collect::<Vec<_>>(), [only]);
    }
}

#[test]
fn a_search_probes_where_it_may_and_leaves_out_what_is_forbidden() {
    let r = Rules::parse(&answer(b"DE", FROM_AIR, 110, europe)).unwrap();
    let s = r.search();
    assert_eq!(s.len(), 13 + 8 + 12);
    assert!(s.iter().all(|&(n, probes)| probes == (n <= 48)));
    // everywhere in the world: 5 GHz only listening, whatever the radar
    let world = |n: u8| match n {
        1..=11 => VALID | ACTIVE | 0x3 << 8,
        12..=14 => 0,
        36..=165 if SCAN_CHANNELS.contains(&n) => VALID | WIDTHS,
        _ => 0,
    };
    let s = Rules::parse(&answer(b"ZZ", 0, 110, world)).unwrap().search();
    assert_eq!(s.len(), 11 + 25);
    assert!(s.iter().all(|&(n, probes)| probes == (n <= 11)));
}

#[test]
fn a_link_is_as_wide_as_all_its_parts_allow() {
    let r = Rules::parse(&answer(b"DE", FROM_AIR, 110, europe)).unwrap();
    assert!(r.wide(36, 1) && r.wide(40, -1) && r.wide(1, 1) && r.wide(13, -1));
    assert!(!r.wide(36, 0)); // no second half
    assert!(!r.wide(13, 1)); // 17 does not exist
    assert!(!r.wide(1, -1)); // below the first
    assert!(!r.wide(140, 1)); // 144 is 20 MHz here
    assert!(!r.wide(40, 1) && !r.wide(44, -1)); // no pair
    assert!(r.wider(42) && r.wider(58) && r.wider(106) && r.wider(122));
    assert!(!r.wider(138)); // 144 again
    assert!(!r.wider(155)); // forbidden
    assert!(!r.wider(0) && !r.wider(255));
    let widest = |all: &[u8]| all.iter().map(|&n| r.widest(n)).collect::<Vec<_>>();
    assert_eq!(widest(&[1, 6, 13, 36, 48, 64, 128, 132, 136, 140, 144]), [40, 40, 40, 80, 80, 80, 80, 40, 40, 20, 20]);
    let us = Rules::parse(&answer(b"US", 1, 110, |n| if n < 149 { 0 } else { VALID | WIDTHS })).unwrap();
    assert!(us.wide(149, 1) && us.wide(153, -1) && !us.wide(153, 1) && us.wide(165, 1));
    assert_eq!([149, 161, 165, 177, 181].map(|n| us.widest(n)), [80, 80, 80, 80, 20]);
}

#[test]
fn what_is_no_answer_changes_nothing() {
    let good = answer(b"DE", 5, 110, europe);
    assert!(Rules::parse(&good).is_some());
    for n in 0..good.len() {
        assert_eq!(Rules::parse(&good[..n]), None, "{n} bytes");
    }
    let mut longer = good.clone();
    longer.push(0);
    assert_eq!(Rules::parse(&longer), None);
    // no channel at all, no code, more words than there are channels, the older layouts
    assert_eq!(Rules::parse(&answer(b"DE", 5, 110, |_| ACTIVE | WIDTHS)), None);
    assert_eq!(Rules::parse(&answer(&[0, 0], 5, 110, europe)), None);
    assert_eq!(Rules::parse(&answer(b"DE", 5, 111, europe)), None);
    assert_eq!(Rules::parse(&answer(b"DE", 5, 50, europe)), None);
    let mut v4 = good.clone();
    v4.drain(8..12);
    assert_eq!(Rules::parse(&v4), None);
}

fn heard(ies: &[u8]) -> Bss {
    Bss { bssid: [2; 6], channel: 36, capability: 1, beacon_interval: 100, ies: ies.to_vec(), signal_dbm: -50 }
}

/// A country element: code, "everywhere", the parts.
fn says(code: &[u8; 2], parts: &[[u8; 3]]) -> Bss {
    let mut e = [&[EID_COUNTRY, 0][..], code, b" ", &parts.concat()].concat();
    e.resize(e.len().next_multiple_of(2), 0);
    e[1] = e.len() as u8 - 2;
    heard(&e)
}

#[test]
fn a_beacon_names_its_country_and_channels() {
    let b = says(b"DE", &[[1, 13, 20], [36, 4, 23], [201, 128, 0], [100, 11, 30]]);
    let c = Country::parse(&b.ies).unwrap();
    assert_eq!(String::from_utf8_lossy(&c.code), "DE");
    assert_eq!(c.parts, [(1, 13, 20), (36, 4, 23), (100, 11, 30)]);
    let listed: Vec<u8> = (0..=255).filter(|&n| c.lists(n)).collect();
    let above = [36, 40, 44, 48, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140];
    assert_eq!(listed, (1..=13).chain(above).collect::<Vec<u8>>());
    // nothing to read: no element, too short, no letters, no part
    for bad in [&[][..], &[7, 3, b'D', b'E', b' '], &[7, 6, 0, 0, 0, 1, 13, 20], &[7, 6, b'D', b'E', b' ', 1, 0, 20], &[7, 9, b'D']] {
        assert_eq!(Country::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn beacons_narrow_the_rules_and_never_widen_them() {
    let r = Rules::parse(&answer(b"DE", FROM_AIR, 110, europe)).unwrap();
    let may = |r: &Rules| (0..=255).filter(|&n| r.may_start(n)).collect::<Vec<u8>>();
    let all = may(&r);
    // nobody says anything: nothing changes
    assert_eq!(r.clone().narrowed(&[]), r);
    assert_eq!(r.clone().narrowed(&[heard(&[0, 1, b'a'])]), r);
    // most of them name a country with 1–11 and nothing said of 5 GHz
    let us = says(b"US", &[[1, 11, 30]]);
    let de = says(b"DE", &[[1, 13, 20], [36, 4, 23]]);
    let n = r.clone().narrowed(&[us.clone(), us.clone(), de.clone()]);
    assert_eq!(may(&n), all.iter().copied().filter(|&c| c <= 11 || c > 14).collect::<Vec<_>>());
    // only what may start is less: joining a network on 12 stays possible
    assert!(n.on(12).is_some() && n.channels.len() == r.channels.len());
    // two each: nobody is right
    assert_eq!(r.clone().narrowed(&[us.clone(), de.clone()]), r);
    // whatever a beacon lists, no channel is added
    let wild = says(b"XX", &[[1, 14, 40], [36, 50, 40]]);
    assert_eq!(may(&r.clone().narrowed(&[wild.clone(), wild])), all);
    // 5 GHz listed elsewhere: 36 … 48 are out
    let high = says(b"CN", &[[1, 13, 20], [149, 5, 33]]);
    assert_eq!(may(&r.narrowed(&[high])), (1..=13).collect::<Vec<u8>>());
}
