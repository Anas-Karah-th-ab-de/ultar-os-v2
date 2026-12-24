//! Tests on the host. `net` plays a small link: a router, neighbours, the time.

use crate::addr::{self, V6};
use crate::guard::{place, Place};
use crate::packet::{self, Head};
use crate::*;

mod auto;
mod given;
mod messages;
mod neighbours;
mod tunnel;

pub(crate) fn a(s: &str) -> V6 {
    parse_v6(s).unwrap_or_else(|| panic!("{s}"))
}

/// Repeatable "random" numbers.
pub(crate) fn numbers(mut x: u64) -> impl FnMut() -> u64 {
    move || {
        x = x.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        x ^ x >> 29
    }
}

#[test]
fn text_is_written_the_short_way_and_read_back() {
    for (long, short) in [
        ("0:0:0:0:0:0:0:0", "::"),
        ("0:0:0:0:0:0:0:1", "::1"),
        ("2001:DB8:0:0:1:0:0:1", "2001:db8::1:0:0:1"),
        ("2001:db8:0:1:1:1:1:1", "2001:db8:0:1:1:1:1:1"),
        ("fe80:0:0:0:0:0:0:0", "fe80::"),
        ("1:0:0:2:0:0:0:3", "1:0:0:2::3"),
        ("64:ff9b::192.0.2.33", "64:ff9b::c000:221"),
    ] {
        assert_eq!(Ip::V6(a(long)).to_string(), short);
        assert_eq!(a(short), a(long));
    }
    for bad in [
        "", ":", ":::", "1::2::3", "1:2:3:4:5:6:7", "1:2:3:4:5:6:7:8:9", "12345::", "g::", "::1.2.3",
        "1.2.3.4::", "1:2:3:4:5:6:7::8", "::1%2", " ::1", "::256.1.1.1", "+1::", "::1:",
    ] {
        assert_eq!(parse_v6(bad), None, "{bad}");
    }
    assert_eq!(Ip::parse("192.0.2.1"), Some(Ip::V4([192, 0, 2, 1])));
    assert_eq!(Ip::parse("+1.0.2.1"), None);
}

#[test]
fn a_mapped_address_is_the_ipv4_address() {
    assert_eq!(Ip::from_mapped(a("::ffff:10.0.0.1")), Ip::V4([10, 0, 0, 1]));
    assert_eq!(Ip::V4([10, 0, 0, 1]).to_mapped(), a("::ffff:10.0.0.1"));
    assert_eq!(Ip::from_mapped(a("::1")), Ip::V6(addr::LOOPBACK));
    assert!(Ip::from_mapped(a("::ffff:127.0.0.1")).is_loopback());
}

#[test]
fn zones_keep_two_links_apart_and_never_leave() {
    let l = a("fe80::1");
    assert_ne!(addr::zoned(l, 0), addr::zoned(l, 1));
    assert_eq!(addr::zone(addr::zoned(l, 1)), Some(1));
    assert_eq!(addr::unzoned(addr::zoned(l, 7)), l);
    assert_eq!(addr::zone(l), None);
    let g = a("2001:db8::1");
    assert_eq!((addr::zoned(g, 3), addr::zone(g)), (g, None));
    assert_eq!(Ip::V6(addr::zoned(l, 7)).to_string(), "fe80::1");
    assert_eq!(addr::zone(addr::zoned(addr::ALL_NODES, 2)), Some(2));
}

#[test]
fn prefixes() {
    let (x, y) = (a("2001:db8:1:2::1"), a("2001:db8:1:3::1"));
    assert!(addr::same_prefix(x, y, 63) && !addr::same_prefix(x, y, 64));
    assert!(addr::same_prefix(x, a("::"), 0) && !addr::same_prefix(x, y, 128));
    assert!(addr::same_prefix(x, x, 255));
    assert_eq!(addr::masked(x, 48), a("2001:db8:1::"));
    assert_eq!((addr::masked(x, 0), addr::masked(x, 128)), (addr::ANY, x));
    assert_eq!(addr::solicited_node(a("2001:db8::12:3456")), a("ff02::1:ff12:3456"));
    assert_eq!(addr::multicast_mac(a("ff02::1:ff12:3456")), [0x33, 0x33, 0xff, 0x12, 0x34, 0x56]);
}

#[test]
fn the_barrier_knows_the_home_network_by_its_own_address() {
    let own = [a("fe80::5"), a("2001:db8:1:2::5"), a("fd00:1::5")];
    for (dst, want) in [
        ("2606:4700::1111", Place::Internet),
        ("64:ff9b::808:808", Place::Internet),
        // the neighbour with a public address, the guest network of the same router
        ("2001:db8:1:2::77", Place::Lan),
        ("2001:db8:1:9::77", Place::Lan),
        ("fe80::77", Place::Lan),
        ("fd12::1", Place::Lan),
        // this device under each of its addresses
        ("2001:db8:1:2::5", Place::Closed),
        ("fd00:1::5", Place::Closed),
        ("fe80::5", Place::Closed),
        ("::1", Place::Closed),
        ("::", Place::Closed),
        ("ff02::fb", Place::Closed),
        ("ff0e::1", Place::Closed),
        // tunnels and forms that hide an IPv4 address, reserved ranges
        ("2002:c0a8:0101::1", Place::Closed),
        ("2001:0:1::1", Place::Closed),
        ("::192.168.1.1", Place::Closed),
        ("::ffff:192.168.1.1", Place::Closed),
        ("64:ff9b:1::1", Place::Closed),
        ("fec0::1", Place::Closed),
        ("4000::1", Place::Closed),
        ("100::1", Place::Closed),
    ] {
        assert_eq!(place(a(dst), &own), want, "{dst}");
    }
    // a private own address says nothing about the internet
    assert_eq!(place(a("2001:db8:1:2::77"), &own[2..]), Place::Internet);
}

#[test]
fn an_ipv4_address_inside_is_found() {
    for s in ["64:ff9b::10.1.2.3", "2002:0a01:0203::1", "::10.1.2.3"] {
        assert_eq!(addr::embedded_v4(a(s)), Some([10, 1, 2, 3]), "{s}");
    }
    for s in ["::", "::1", "2001:db8::a01:203", "64:ff9b:1::10.1.2.3"] {
        assert_eq!(addr::embedded_v4(a(s)), None, "{s}");
    }
}

/// Whatever comes from the network: no panic, and nothing read behind the packet.
#[test]
fn random_packets_do_no_harm() {
    let mut next = numbers(7);
    let mut iface = iface::Iface::default();
    iface.start([2, 0, 0, 0, 0, 1], 0, &mut numbers(1));
    iface.tick(2_000, &mut next);
    let own = iface.own();
    for round in 0..200_000u64 {
        let len = (next() % 200) as usize;
        let mut p: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        if len >= HEADER {
            // mostly right on the outside, so the inside is reached
            p[0] = 0x60;
            p[4..6].copy_from_slice(&((len - HEADER) as u16).to_be_bytes());
            p[6] = [58, 58, 58, 0, 43, 44, 60, 6][(next() % 8) as usize];
            p[7] = 255;
            p[8..24].copy_from_slice(&a("fe80::99"));
            p[24..40].copy_from_slice(&own[0]);
            if p[6] == ICMP6 && len >= 48 {
                p[40] = 128 + (next() % 16) as u8;
                p[41] = 0;
                let mut m = p.split_off(HEADER);
                packet::seal(a("fe80::99"), own[0], &mut m);
                p.extend(m);
            }
        }
        if let Some(h) = packet::parse(&p) {
            assert!(h.body <= h.end && h.end <= p.len());
            let _ = packet::too_big(&p[h.body..h.end]);
            iface.input(&h, &p[h.body..h.end], [2, 0, 0, 0, 0, 9], 2_000 + round, &mut next);
        }
        if round % 64 == 0 {
            iface.tick(2_000 + round, &mut next);
            iface.take_out();
        }
    }
    assert!(iface.addresses.len() <= 16 && iface.routers(0).len() <= 8);
    assert!(iface.neighbours.len() <= neigh::MAX && iface.prefixes().count() <= 16);
    let _ = iface.text(0);
}

pub(crate) fn head(p: &[u8]) -> Head {
    packet::parse(p).expect("a valid packet")
}
