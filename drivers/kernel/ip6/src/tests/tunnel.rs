//! A tunnel: what is set holds at once, nothing is said, every packet for its networks goes in.

use super::*;
use crate::iface::{tunnel, Given, Iface, Tunnel, Way};

fn set(l: &str) -> Tunnel {
    tunnel(l).flatten().unwrap_or_else(|| panic!("{l}"))
}

fn up(line: &str) -> Iface {
    let (mut i, mut random) = (Iface::default(), numbers(7));
    i.give(Some(Given::Tunnel(set(line))), 5, &mut random);
    i.start([2, 0, 0, 0, 0, 1], 10, &mut random);
    i
}

#[test]
fn its_address_holds_at_once_and_nobody_is_asked() {
    let mut i = up("tunnel fd00:9::2 ::/0");
    let (mut random, ip) = (numbers(1), a("fd00:9::2"));
    assert_eq!((i.own(), i.link_local()), (vec![ip], None));
    for t in 0..200 {
        i.tick(10 + t * 60_000, &mut random);
    }
    // what comes in from the other end names no router and claims no address
    let (rogue, me) = (a("fe80::bad"), [2, 0, 0, 0, 0, 9]);
    let advert = [&[134, 0, 0, 0, 64, 0, 7, 8][..], &[0; 8]].concat();
    for (dst, mut m) in [
        (addr::ALL_NODES, advert),
        (addr::ALL_NODES, crate::nd::neighbour(ip, addr::ALL_NODES, me)[HEADER..].to_vec()),
        (addr::solicited_node(ip), crate::nd::solicit(addr::ANY, addr::solicited_node(ip), ip, me)[HEADER..].to_vec()),
    ] {
        packet::seal(rogue, dst, &mut m);
        let h = Head { src: rogue, dst, proto: ICMP6, hops: 255, body: HEADER, end: HEADER + m.len() };
        i.input(&h, &m, me, 20, &mut random);
    }
    assert!(i.take_out().is_empty(), "a tunnel says nothing by itself");
    assert_eq!((i.own(), i.routers(20).len()), (vec![ip], 0));
    assert!(i.text(20).contains("mode=tunnel\n"));
}

#[test]
fn every_packet_for_its_networks_goes_in_and_no_other() {
    let ip = a("fd00:9::2");
    let mut all = up("tunnel fd00:9::2 ::/0");
    let mut some = up("tunnel fd00:9::2 fd00:9::/64,2001:db8:5::/48");
    for (to, full, part) in [
        ("2606:4700::1111", Some(0), None),
        ("2001:db8:5:7::1", Some(0), Some(48)),
        ("fd00:9::1", Some(0), Some(64)),
        // the link's own business and groups: a tunnel has no link
        ("fe80::1", None, None),
        ("ff02::fb", None, None),
        ("ff0e::1", None, None),
    ] {
        let to = a(to);
        for (i, by) in [(&mut all, full), (&mut some, part)] {
            assert_eq!((i.on_link_by(to), i.reaches(to)), (by, by.is_some()), "{to:?}");
            assert_eq!(matches!(i.way(ip, to, 20), Way::To(_)), by.is_some(), "{to:?}");
            assert!(i.take_out().is_empty());
        }
        assert!(full.is_none() || all.source(to, 20) == Some(ip));
    }
    // down with the interface, and it is itself again after the next start
    all.stop();
    assert!(all.own().is_empty() && !all.reaches(a("2606:4700::1111")));
    all.start([2, 0, 0, 0, 0, 1], 30, &mut numbers(3));
    assert_eq!(all.own(), [ip]);
    // `auto`: it carries no IPv6; what it was before is gone
    all.give(None, 40, &mut numbers(4));
    assert!(all.tunnel().is_none());
}

#[test]
fn what_may_be_set() {
    assert_eq!(tunnel("auto"), Some(None));
    let t = set("tunnel 2001:db8::2 2001:db8:1:2:3::/48,::/0");
    assert_eq!(t.nets, [(a("2001:db8:1::"), 48), (a("::"), 0)], "the bits behind the length are cleared");
    assert!(set("tunnel fd00::2").nets.is_empty());
    let many = |n: usize| {
        let nets: Vec<String> = (0..n).map(|i| format!("2001:db8:{i:x}::/48")).collect();
        tunnel(&format!("tunnel fd00::2 {}", nets.join(",")))
    };
    assert!(many(64).is_some() && many(65).is_none());
    for bad in [
        "", "tunnel", "tunnel fe80::2", "tunnel ff02::2", "tunnel ::1", "tunnel ::", "tunnel 10.0.0.2",
        "tunnel ::ffff:10.0.0.2", "tunnel fd00::2 ::", "tunnel fd00::2 ::/129", "tunnel fd00::2 ::/0 mehr",
        "tunnel fd00::2/64 ::/0", "static fd00::2/64", "auto jetzt", "tunnel fd00::2 0.0.0.0/0",
    ] {
        assert_eq!(tunnel(bad), None, "{bad}");
    }
}
