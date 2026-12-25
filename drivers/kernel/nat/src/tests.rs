extern crate std;

use crate::packet::{message, Error, TIME_EXCEEDED};
use crate::{Nat, MOST, PORTS, V4};
use std::vec;
use std::vec::Vec;
use ultar_tcp::checksum;

const PHONE: V4 = [10, 42, 0, 7];
const TABLET: V4 = [10, 42, 0, 8];
const OUT: V4 = [192, 0, 2, 50];
const FAR: V4 = [203, 0, 113, 9];
const OTHER: V4 = [203, 0, 113, 10];
const MSS: u16 = 1460;
const SYN: u8 = 2;
const ACK: u8 = 16;

fn ip(proto: u8, from: V4, to: V4, body: &[u8]) -> Vec<u8> {
    let mut p = vec![0x45, 0, 0, 0, 0x12, 0x34, 0x40, 0, 64, proto, 0, 0];
    p.extend(from);
    p.extend(to);
    let len = (20 + body.len()) as u16;
    p[2..4].copy_from_slice(&len.to_be_bytes());
    let sum = checksum::of(&p);
    p[10..12].copy_from_slice(&sum.to_be_bytes());
    p.extend(body);
    p
}

/// The sum of a UDP datagram, by the one's complement definition itself.
fn udp_sum(from: V4, to: V4, u: &[u8]) -> u16 {
    let mut all = Vec::from(from);
    all.extend(to);
    all.extend([0, 17]);
    all.extend((u.len() as u16).to_be_bytes());
    all.extend(u);
    checksum::of(&all)
}

fn udp(from: (V4, u16), to: (V4, u16), data: &[u8]) -> Vec<u8> {
    let mut u = Vec::from(from.1.to_be_bytes());
    u.extend(to.1.to_be_bytes());
    u.extend((8 + data.len() as u16).to_be_bytes());
    u.extend([0, 0]);
    u.extend(data);
    // (RFC 768: a sum of zero is written as 0xffff)
    let sum = udp_sum(from.0, to.0, &u);
    u[6..8].copy_from_slice(&if sum == 0 { 0xffff } else { sum }.to_be_bytes());
    ip(17, from.0, to.0, &u)
}

fn tcp(from: (V4, u16), to: (V4, u16), flags: u8, options: &[u8]) -> Vec<u8> {
    let mut t = Vec::from(from.1.to_be_bytes());
    t.extend(to.1.to_be_bytes());
    t.extend([0, 0, 0, 1, 0, 0, 0, 2, ((20 + options.len()) as u8 / 4) << 4, flags, 0xff, 0, 0, 0, 0, 0]);
    t.extend(options);
    let sum = checksum::tcp(from.0, to.0, &t);
    t[16..18].copy_from_slice(&sum.to_be_bytes());
    ip(6, from.0, to.0, &t)
}

fn echo(from: V4, to: V4, kind: u8, number: u16) -> Vec<u8> {
    let mut m = vec![kind, 0, 0, 0];
    m.extend(number.to_be_bytes());
    m.extend([0, 1, 9, 9, 9]);
    let sum = checksum::of(&m);
    m[2..4].copy_from_slice(&sum.to_be_bytes());
    ip(1, from, to, &m)
}

/// Every sum of the packet is right.
fn sound(p: &[u8]) {
    assert_eq!(checksum::of(&p[..20]), 0, "header {p:?}");
    let (from, to) = (V4::try_from(&p[12..16]).unwrap(), V4::try_from(&p[16..20]).unwrap());
    match p[9] {
        6 => assert!(checksum::tcp_ok(from, to, &p[20..]), "tcp {p:?}"),
        17 => assert!(checksum::udp(from, to, &p[20..]).is_some(), "udp {p:?}"),
        _ => assert_eq!(checksum::of(&p[20..]), 0, "icmp {p:?}"),
    }
}

fn ends(p: &[u8]) -> ((V4, u16), (V4, u16)) {
    let port = |at: usize| u16::from_be_bytes([p[at], p[at + 1]]);
    let (a, b) = if p[9] == 1 { (port(24), port(24)) } else { (port(20), port(22)) };
    ((p[12..16].try_into().unwrap(), a), (p[16..20].try_into().unwrap(), b))
}

/// Numbers that are not random, but all different.
fn numbers() -> impl FnMut() -> u16 {
    let mut n = 7u16;
    move || {
        n = n.wrapping_mul(31).wrapping_add(17);
        n
    }
}

fn through(nat: &mut Nat, p: &mut [u8], now: u64) -> Result<(), Error> {
    nat.out(p, (OUT, MSS), now, &mut numbers())
}

#[test]
fn what_a_device_sends_leaves_as_ours_and_the_answer_comes_back() {
    let mut nat = Nat::new();
    for proto in [17u8, 6, 1] {
        let send = |from, to| match proto {
            17 => udp(from, to, b"hallo!!"),
            6 => tcp(from, to, SYN, &[]),
            _ => echo(from.0, to.0, 8, from.1),
        };
        let mut p = send((PHONE, 5353), (FAR, 443));
        assert_eq!(through(&mut nat, &mut p, 0), Ok(()));
        sound(&p);
        let (from, to) = ends(&p);
        assert_eq!(from.0, OUT);
        assert!(PORTS.contains(&from.1), "{from:?}");
        assert_eq!(p[8], 63, "one router more");
        let mut a = match proto {
            17 => udp((FAR, 443), from, b"selber"),
            6 => tcp((FAR, 443), from, SYN | ACK, &[]),
            _ => echo(FAR, OUT, 0, to.1),
        };
        assert_eq!(nat.back(&mut a, MSS, 1), Ok(Some(PHONE)));
        sound(&a);
        let back = ends(&a).1;
        assert_eq!(back, (PHONE, 5353), "protocol {proto}");
    }
    assert_eq!(nat.len(), 3);
}

#[test]
fn nobody_else_gets_in() {
    let mut nat = Nat::new();
    let mut p = udp((PHONE, 5000), (FAR, 443), b"x");
    through(&mut nat, &mut p, 0).unwrap();
    let port = ends(&p).0 .1;
    for (from, to) in [
        ((OTHER, 443), (OUT, port)),
        ((FAR, 444), (OUT, port)),
        ((FAR, 443), (OUT, port ^ 1)),
        ((FAR, 443), ([192, 0, 2, 51], port)),
    ] {
        let mut a = udp(from, to, b"x");
        let same = a.clone();
        assert_eq!(nat.back(&mut a, MSS, 1), Ok(None), "{from:?} {to:?}");
        assert_eq!(a, same, "untouched");
    }
    // another protocol with the same numbers; a question instead of an answer
    let mut a = tcp((FAR, 443), (OUT, port), SYN, &[]);
    assert_eq!(nat.back(&mut a, MSS, 1), Ok(None));
    let mut e = echo(PHONE, FAR, 8, 77);
    through(&mut nat, &mut e, 0).unwrap();
    let number = ends(&e).0 .1;
    assert_eq!(nat.back(&mut echo(FAR, OUT, 8, number), MSS, 1), Ok(None));
    assert_eq!(nat.back(&mut echo(FAR, OUT, 0, number), MSS, 1), Ok(Some(PHONE)));
    // an answer to a question nobody could have asked does not leave either
    assert_eq!(through(&mut nat, &mut echo(PHONE, FAR, 0, 5), 0), Err(Error::Odd));
}

#[test]
fn one_endpoint_keeps_its_port_two_have_two() {
    let mut nat = Nat::new();
    let mut port = |from, to| {
        let mut p = udp(from, to, b"x");
        through(&mut nat, &mut p, 0).unwrap();
        ends(&p).0 .1
    };
    let a = port((PHONE, 5000), (FAR, 443));
    assert_eq!(port((PHONE, 5000), (OTHER, 3478)), a);
    let b = port((PHONE, 5001), (FAR, 443));
    let c = port((TABLET, 5000), (FAR, 443));
    assert!(a != b && b != c && a != c, "{a} {b} {c}");
}

#[test]
fn a_flow_whose_card_has_no_way_any_more_begins_anew_on_another() {
    const SECOND: V4 = [198, 51, 100, 50];
    let mut nat = Nat::new();
    let send = || tcp((PHONE, 5000), (FAR, 443), ACK, &[]);
    assert_eq!(nat.leaves_with(&send()), None);
    let mut first = send();
    through(&mut nat, &mut first, 0).unwrap();
    assert_eq!(nat.leaves_with(&send()), Some(OUT));
    // (another conversation of the same device goes on)
    let mut other = udp((PHONE, 5000), (OTHER, 443), b"x");
    through(&mut nat, &mut other, 0).unwrap();
    nat.forget(&send());
    assert_eq!((nat.len(), nat.leaves_with(&send())), (1, None));
    let mut late = tcp((FAR, 443), ends(&first).0, ACK, &[]);
    assert_eq!(nat.back(&mut late, MSS, 1), Ok(None), "what still comes to the old address is nobody's");
    let mut again = send();
    nat.out(&mut again, (SECOND, MSS), 2, &mut numbers()).unwrap();
    assert_eq!((ends(&again).0 .0, nat.leaves_with(&send())), (SECOND, Some(SECOND)));
    nat.forget(&[0; 7]);
    assert_eq!(nat.len(), 2);
}

#[test]
fn each_flow_lasts_as_long_as_its_kind() {
    let after = |mut p: Vec<u8>, answer: Option<u8>, ms: u64| {
        let mut nat = Nat::new();
        through(&mut nat, &mut p, 0).unwrap();
        let (from, to) = ends(&p);
        if let Some(flags) = answer {
            nat.back(&mut tcp(to, from, flags, &[]), MSS, 0).unwrap();
        }
        nat.tidy(ms, |a| a == OUT);
        nat.len()
    };
    let (dns, call) = ((FAR, 53), (FAR, 3478));
    assert_eq!(after(udp((PHONE, 9), dns, b""), None, 29_999), 1);
    assert_eq!(after(udp((PHONE, 9), dns, b""), None, 30_000), 0);
    assert_eq!(after(udp((PHONE, 9), call, b""), None, 299_999), 1);
    assert_eq!(after(udp((PHONE, 9), call, b""), None, 300_000), 0);
    let syn = || tcp((PHONE, 9), (FAR, 443), SYN, &[]);
    assert_eq!(after(syn(), None, 240_000), 0, "nobody answered");
    assert_eq!(after(syn(), Some(SYN | ACK), 7_439_999), 1);
    assert_eq!(after(syn(), Some(SYN | ACK), 7_440_000), 0);
    assert_eq!(after(syn(), Some(ACK | 1), 240_000), 0, "the other side said goodbye");
    assert_eq!(after(syn(), Some(4), 10_000), 0, "a reset");
    // the card has another address now
    let mut nat = Nat::new();
    through(&mut nat, &mut syn(), 0).unwrap();
    nat.tidy(1, |_| false);
    assert!(nat.is_empty());
}

#[test]
fn a_device_that_opens_too_many_loses_its_own() {
    let mut nat = Nat::new();
    // the tablet has a connection and a call
    let mut c = tcp((TABLET, 80), (FAR, 443), SYN, &[]);
    through(&mut nat, &mut c, 0).unwrap();
    let (from, to) = ends(&c);
    nat.back(&mut tcp(to, from, SYN | ACK, &[]), MSS, 0).unwrap();
    through(&mut nat, &mut udp((TABLET, 81), (FAR, 3478), b""), 0).unwrap();
    for i in 0..MOST as u32 + 500 {
        let [_, _, a, b] = i.to_be_bytes();
        let mut p = udp((PHONE, 1000 + i as u16), ([198, 51, a, b], 9), b"");
        assert_eq!(nat.out(&mut p, (OUT, MSS), u64::from(i), &mut numbers()), Ok(()));
    }
    assert!((MOST - 64..=MOST).contains(&nat.len()), "{}", nat.len());
    let mut again = udp((TABLET, 81), (FAR, 3478), b"");
    assert_eq!(nat.leaves_with(&again), Some(OUT), "the call goes on");
    through(&mut nat, &mut again, 5_000).unwrap();
    assert_eq!(nat.back(&mut tcp(to, from, ACK, &[]), MSS, 5_000), Ok(Some(TABLET)));
    // one device alone with nothing but open connections: the next one is refused
    let mut nat = Nat::new();
    for i in 0..MOST as u32 {
        let [_, _, a, b] = i.to_be_bytes();
        let mut p = tcp((PHONE, 1000 + i as u16), ([198, 51, a, b], 9), SYN, &[]);
        nat.out(&mut p, (OUT, MSS), 0, &mut numbers()).unwrap();
        let (from, to) = ends(&p);
        nat.back(&mut tcp(to, from, SYN | ACK, &[]), MSS, 0).unwrap();
    }
    let mut p = tcp((PHONE, 9), (FAR, 9), SYN, &[]);
    assert_eq!(through(&mut nat, &mut p, 1), Err(Error::Full));
    // another device gets a place
    assert_eq!(through(&mut nat, &mut tcp((TABLET, 9), (FAR, 9), SYN, &[]), 1), Ok(()));
}

#[test]
fn messages_about_a_packet_find_the_one_who_sent_it() {
    let mut nat = Nat::new();
    for first in [udp((PHONE, 5000), (FAR, 443), &[7; 40]), tcp((PHONE, 5000), (FAR, 443), SYN, &[])] {
        let mut p = first.clone();
        through(&mut nat, &mut p, 0).unwrap();
        // a router far away quotes the header and eight bytes, as many do
        let quote = &p[..28];
        let mut m = message(quote, [198, 18, 0, 1], (3, 4), 1280).unwrap();
        m[16..20].copy_from_slice(&OUT);
        let sum = [0, 0];
        m[10..12].copy_from_slice(&sum);
        let sum = checksum::of(&m[..20]);
        m[10..12].copy_from_slice(&sum.to_be_bytes());
        assert_eq!(nat.back(&mut m, MSS, 1), Ok(Some(PHONE)));
        sound(&m);
        assert_eq!(m[26..28], 1280u16.to_be_bytes());
        // quoted as the device sent it, but for the time to live
        let inner = &m[28..];
        assert_eq!((&inner[12..20], &inner[20..24]), (&first[12..20], &first[20..24]));
        assert_eq!(checksum::of(&inner[..20]), 0);
        if first[9] == 17 {
            assert_eq!(inner[26..28], first[26..28], "the sum of the datagram, too");
        }
        // one about somebody else's packet is this device's own affair
        let mut other = message(&udp((OUT, 40_001), (FAR, 443), b"xxxx"), FAR, (3, 3), 0).unwrap();
        assert_eq!(nat.back(&mut other, MSS, 1), Ok(None));
    }
}

#[test]
fn a_device_inside_can_refuse_a_packet() {
    let mut nat = Nat::new();
    let mut p = udp((PHONE, 5000), (FAR, 443), b"frage");
    through(&mut nat, &mut p, 0).unwrap();
    let outside = ends(&p).0;
    let mut a = udp((FAR, 443), outside, b"antwort");
    let as_sent = a.clone();
    nat.back(&mut a, MSS, 1).unwrap();
    let mut m = message(&a, PHONE, (3, 3), 0).unwrap();
    assert_eq!(through(&mut nat, &mut m, 2), Ok(()));
    sound(&m);
    assert_eq!(m[12..20], [&OUT[..], &FAR[..]].concat());
    assert_eq!((&m[40..48], &m[48..52]), (&as_sent[12..20], &as_sent[20..24]));
    // in another's name, or about nothing: no
    let mut forged = message(&a, TABLET, (3, 3), 0).unwrap();
    assert_eq!(through(&mut nat, &mut forged, 2), Err(Error::Odd));
}

#[test]
fn a_syn_offers_no_more_than_fits() {
    // at an even and at an odd byte, below the limit, none
    let at_odd = [1, 2, 4, 0x05, 0xb4, 1, 1, 0];
    let cases: [(&[u8], usize, u16); 3] = [
        (&[2, 4, 0x05, 0xb4], 42, 1380),
        (&at_odd, 43, 1380),
        (&[2, 4, 0x02, 0x18], 42, 536),
    ];
    for (options, at, want) in cases {
        let mut nat = Nat::new();
        let mut p = tcp((PHONE, 5000), (FAR, 443), SYN, options);
        nat.out(&mut p, (OUT, 1380), 0, &mut numbers()).unwrap();
        sound(&p);
        assert_eq!(u16::from_be_bytes([p[at], p[at + 1]]), want, "{options:?}");
        let (from, to) = ends(&p);
        let mut a = tcp(to, from, SYN | ACK, options);
        nat.back(&mut a, 1380, 0).unwrap();
        sound(&a);
        assert_eq!(u16::from_be_bytes([a[at], a[at + 1]]), want);
    }
}

#[test]
fn a_packet_that_went_too_far_is_told_and_leaves_no_trace() {
    let mut nat = Nat::new();
    let mut p = udp((PHONE, 5000), (FAR, 443), b"x");
    p[8] = 1;
    assert_eq!(through(&mut nat, &mut p, 0), Err(Error::Old));
    assert!(nat.is_empty());
    let m = message(&p, [10, 42, 0, 1], TIME_EXCEEDED, 0).unwrap();
    sound(&m);
    assert_eq!((m[20], &m[16..20], &m[28..]), (11, &PHONE[..], &p[..]));
    // never about a message, never to nobody
    assert!(message(&m, [10, 42, 0, 1], TIME_EXCEEDED, 0).is_none());
    assert!(message(&udp(([0; 4], 68), ([255; 4], 67), b""), OUT, (3, 3), 0).is_none());
}

#[test]
fn a_datagram_without_a_sum_stays_without() {
    let mut nat = Nat::new();
    let mut p = udp((PHONE, 5000), (FAR, 443), b"x");
    p[26..28].copy_from_slice(&[0, 0]);
    through(&mut nat, &mut p, 0).unwrap();
    assert_eq!(p[26..28], [0, 0]);
    // one whose new sum would be zero says 0xffff
    let mut zero = 0;
    for n in 0..=u16::MAX {
        let mut p = udp((PHONE, 5000), (FAR, 443), &n.to_be_bytes());
        through(&mut nat, &mut p, 0).unwrap();
        sound(&p);
        assert_ne!(p[26..28], [0, 0]);
        zero += u32::from(p[26..28] == [0xff, 0xff]);
    }
    assert!(zero > 0, "the case came up");
}

#[test]
fn garbage_does_no_harm() {
    let mut nat = Nat::new();
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let good = [
        udp((PHONE, 5000), (FAR, 443), &[1; 30]),
        tcp((PHONE, 5000), (FAR, 443), SYN, &[2, 4, 5, 0xb4, 1, 1, 1, 0]),
        echo(PHONE, FAR, 8, 3),
        message(&udp((OUT, 20_001), (FAR, 443), &[1; 30]), FAR, (3, 4), 900).unwrap(),
    ];
    for i in 0..200_000u64 {
        let mut p = good[(i % 4) as usize].clone();
        for _ in 0..next() % 6 {
            let at = next() as usize % p.len();
            p[at] = next() as u8;
        }
        p.truncate(next() as usize % (p.len() + 1));
        let mut q = p.clone();
        let _ = nat.out(&mut p, (OUT, MSS), i, &mut numbers());
        let _ = nat.back(&mut q, MSS, i);
        let _ = message(&q, OUT, (3, 1), 0);
        assert!(nat.len() <= MOST);
    }
}
