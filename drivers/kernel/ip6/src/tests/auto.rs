//! Autoconfiguration against a router played here.

use super::{a, head, numbers};
use crate::addr::{self, V6};
use crate::iface::{Iface, Way, DAY, DETECT};
use crate::nd;
use crate::packet;
use crate::*;

const MAC: [u8; 6] = [2, 0, 0, 0, 0, 1];
const ROUTER_MAC: [u8; 6] = [2, 0, 0, 0, 0, 0xfe];

pub(super) struct Link {
    pub iface: Iface,
    pub now: u64,
    pub random: Box<dyn FnMut() -> u64>,
}

/// A prefix option: flags 0xc0 on-link and autoconfiguration.
pub(super) fn prefix(p: &str, len: u8, flags: u8, valid: u32, preferred: u32) -> Vec<u8> {
    let mut o = vec![3, 4, len, flags];
    o.extend_from_slice(&valid.to_be_bytes());
    o.extend_from_slice(&preferred.to_be_bytes());
    o.extend_from_slice(&[0; 4]);
    o.extend_from_slice(&a(p));
    o
}

impl Link {
    pub fn new() -> Link {
        let mut random: Box<dyn FnMut() -> u64> = Box::new(numbers(42));
        let mut iface = Iface::default();
        iface.start(MAC, 1_000_000, &mut random);
        Link { iface, now: 1_000_000, random }
    }

    pub fn up() -> Link {
        let mut l = Link::new();
        l.wait(DETECT);
        l
    }

    pub fn wait(&mut self, ms: u64) {
        self.now += ms;
        self.iface.tick(self.now, &mut self.random);
    }

    pub fn put(&mut self, p: &[u8], from: [u8; 6]) {
        let h = head(p);
        self.iface.input(&h, &p[h.body..h.end], from, self.now, &mut self.random);
    }

    pub fn advert(&mut self, router: &str, flags: u8, lifetime: u16, options: &[Vec<u8>]) {
        let mut m = vec![134, 0, 0, 0, 64, flags];
        m.extend_from_slice(&lifetime.to_be_bytes());
        m.extend_from_slice(&[0; 8]);
        m.extend_from_slice(&options.concat());
        let r = a(router);
        packet::seal(r, addr::ALL_NODES, &mut m);
        let p = packet::build(r, addr::ALL_NODES, ICMP6, 255, &m);
        self.put(&p, ROUTER_MAC);
    }

    pub fn public(&self) -> Vec<V6> {
        self.iface.own().into_iter().filter(|a| !addr::is_link_local(*a)).collect()
    }
}

const NET: &str = "2001:db8:1:2::";

#[test]
fn an_address_is_used_only_after_the_search() {
    let mut l = Link::new();
    assert!(l.iface.own().is_empty() && l.iface.link_local().is_none());
    let out = l.iface.take_out();
    let search = out.iter().find(|(_, p)| head(p).src == addr::ANY && p[HEADER] == 135).unwrap();
    assert_eq!(search.0[..3], [0x33, 0x33, 0xff]);
    l.wait(DETECT - 1);
    assert!(l.iface.own().is_empty());
    l.wait(1);
    let ll = l.iface.link_local().unwrap();
    assert!(addr::is_link_local(ll));
    // the identifier is not made from the Ethernet address
    assert_ne!(ll[8..], [0, 0, 0, 0xff, 0xfe, 0, 0, 1]);
    let ask = l.iface.take_out();
    assert!(ask.iter().any(|(m, p)| p[HEADER] == 133 && *m == [0x33, 0x33, 0, 0, 0, 2]));
}

#[test]
fn a_router_gives_address_way_and_name_server() {
    let mut l = Link::up();
    let mut dns = vec![25, 3, 0, 0, 0, 0, 7, 8];
    dns.extend_from_slice(&a("2001:db8:1:2::53"));
    let mtu = vec![5, 1, 0, 0, 0, 0, 5, 0xd4];
    let me = vec![1, 1, 2, 0, 0, 0, 0, 0xfe];
    l.advert("fe80::fe", 0, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400), dns, mtu, me]);
    assert!(l.public().is_empty(), "still looked for");
    l.wait(DETECT);
    let ip = l.public()[0];
    assert!(addr::same_prefix(ip, a(NET), 64));
    assert_eq!(l.iface.mtu(), 1492);
    assert_eq!(l.iface.dns().collect::<Vec<_>>(), [a("2001:db8:1:2::53")]);
    assert_eq!(l.iface.source(a("2606::1"), l.now), Some(ip));
    assert_eq!(l.iface.source(a("fe80::9"), l.now), l.iface.link_local());
    // the internet through the router, whose address came with the advertisement
    assert_eq!(l.iface.way(ip, a("2606::1"), l.now), Way::To(ROUTER_MAC));
    assert_eq!(l.iface.way(ip, a("2001:db8:1:2::99"), l.now), Way::Wait, "next door: asked for");
    let t = l.iface.text(l.now);
    assert!(t.contains("/64 preferred auto\n") && t.contains("gateway=fe80::fe\n"), "{t}");
    assert!(t.contains("prefix=2001:db8:1:2::/64\n") && t.contains("dns=2001:db8:1:2::53\n"), "{t}");
    // "I am no router any more"
    l.advert("fe80::fe", 0, 0, &[]);
    assert_eq!(l.iface.way(ip, a("2606::1"), l.now), Way::No);
    assert!(!l.iface.reaches(a("2606::1")));
    assert_eq!(l.public(), [ip], "the address stays");
}

#[test]
fn a_duplicate_gets_another_address_and_an_owner_keeps_his() {
    let mut l = Link::up();
    l.advert("fe80::fe", 0, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400)]);
    let first = l.iface.addresses.last().unwrap().ip;
    // somebody has it
    l.put(&nd::neighbour(first, addr::ALL_NODES, [2, 0, 0, 0, 0, 5]), [2, 0, 0, 0, 0, 5]);
    let second = l.iface.addresses.last().unwrap().ip;
    assert_ne!(first, second);
    // somebody else wants the same new one
    let g = addr::solicited_node(second);
    let search = nd::solicit(addr::ANY, g, second, [2, 0, 0, 0, 0, 6]);
    l.put(&search, MAC);
    assert_eq!(l.iface.addresses.last().unwrap().ip, second, "our own frame sent back by the switch");
    l.put(&search, [2, 0, 0, 0, 0, 6]);
    let third = l.iface.addresses.last().unwrap().ip;
    assert_ne!(second, third);
    l.wait(DETECT);
    assert_eq!(l.public(), [third]);
    // in use: a claim does not take it away, and the search of another is answered
    l.put(&nd::neighbour(third, addr::ALL_NODES, [2, 0, 0, 0, 0, 7]), [2, 0, 0, 0, 0, 7]);
    assert_eq!(l.public(), [third]);
    l.iface.take_out();
    let g = addr::solicited_node(third);
    l.put(&nd::solicit(addr::ANY, g, third, [2, 0, 0, 0, 0, 7]), [2, 0, 0, 0, 0, 7]);
    let out = l.iface.take_out();
    assert_eq!((out.len(), out[0].1[HEADER], head(&out[0].1).dst), (1, 136, addr::ALL_NODES));
}

#[test]
fn it_gives_up_when_every_address_is_taken() {
    let mut l = Link::new();
    for _ in 0..10 {
        let Some(x) = l.iface.addresses.last().map(|x| x.ip) else { break };
        l.put(&nd::neighbour(x, addr::ALL_NODES, ROUTER_MAC), ROUTER_MAC);
    }
    assert!(l.iface.addresses.is_empty());
    l.advert("fe80::fe", 0, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400)]);
    assert!(l.iface.addresses.is_empty());
    assert!(l.iface.text(l.now).contains("duplicates=3"));
}

#[test]
fn a_flood_of_advertisements_is_bounded() {
    let mut l = Link::up();
    for i in 0..500u32 {
        let p = format!("2001:db8:{:x}:{:x}::", i >> 8, i & 0xff);
        l.advert(&format!("fe80::{i:x}"), 0, 1800, &[prefix(&p, 64, 0xc0, 86400, 14400)]);
    }
    l.wait(DETECT);
    assert_eq!(l.iface.own().len(), 16);
    assert_eq!((l.iface.routers(l.now).len(), l.iface.prefixes().count()), (8, 16));
}

#[test]
fn what_no_address_is_formed_from() {
    let mut l = Link::up();
    l.advert(
        "fe80::fe",
        0,
        1800,
        &[
            prefix("fe80::", 64, 0xc0, 86400, 14400),
            prefix("ff02::", 64, 0xc0, 86400, 14400),
            prefix("::", 64, 0xc0, 86400, 14400),
            prefix("::ffff:0:0", 64, 0xc0, 86400, 14400),
            prefix(NET, 56, 0xc0, 86400, 14400),
            prefix(NET, 64, 0x80, 86400, 14400),
            prefix(NET, 64, 0x40, 100, 14400),
            prefix(NET, 64, 0x40, 0, 0),
            prefix("2000::", 3, 0x80, 86400, 14400),
        ],
    );
    l.wait(DETECT);
    assert!(l.public().is_empty());
    assert!(!l.iface.on_link(a("2606::1")), "half the internet is not next door");
}

#[test]
fn a_short_lifetime_does_not_end_an_address_at_once() {
    let mut l = Link::up();
    l.advert("fe80::fe", 0, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400)]);
    l.wait(DETECT);
    let ip = l.public()[0];
    l.advert("fe80::66", 0, 0, &[prefix(NET, 64, 0xc0, 1, 0)]);
    l.wait(5_000);
    assert_eq!(l.public(), [ip], "two hours at least");
    assert!(l.iface.addresses.iter().any(|x| x.ip == ip && x.deprecated(l.now)));
    l.wait(7_200_000);
    assert!(l.public().is_empty());
}

#[test]
fn a_public_address_is_replaced_after_a_day() {
    let mut l = Link::up();
    let p = prefix(NET, 64, 0xc0, 7 * 86400, 7 * 86400);
    l.advert("fe80::fe", 0, 9000, std::slice::from_ref(&p));
    l.wait(DETECT);
    let old = l.public()[0];
    l.now += DAY;
    l.advert("fe80::fe", 0, 9000, std::slice::from_ref(&p));
    l.wait(DETECT);
    assert_eq!(l.public().len(), 2);
    let new = l.iface.source(a("2606::1"), l.now).unwrap();
    assert_ne!(new, old);
    // the old one ends, whatever the router says
    l.now += DAY / 2;
    l.advert("fe80::fe", 0, 9000, std::slice::from_ref(&p));
    l.now += DAY / 2;
    l.wait(0);
    assert_eq!(l.public(), [new]);
}

#[test]
fn unplugged_everything_learned_is_gone() {
    let mut l = Link::up();
    l.advert("fe80::fe", 0, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400)]);
    l.wait(DETECT);
    let before = l.iface.own();
    l.iface.stop();
    assert!(l.iface.own().is_empty() && !l.iface.running());
    assert_eq!(l.iface.way(before[0], a("2606::1"), l.now), Way::No);
    let now = l.now;
    l.iface.start(MAC, now, &mut l.random);
    l.wait(DETECT);
    assert!(l.iface.own().iter().all(|a| !before.contains(a)), "a new network, a new address");
}

#[test]
fn private_goes_to_private() {
    let mut l = Link::up();
    let (g, u) = (prefix(NET, 64, 0xc0, 86400, 14400), prefix("fd00:1::", 64, 0xc0, 86400, 14400));
    l.advert("fe80::fe", 0, 1800, &[g, u]);
    l.wait(DETECT);
    assert!(addr::is_ula(l.iface.source(a("fd00:9::1"), l.now).unwrap()));
    assert!(!addr::is_ula(l.iface.source(a("2606::1"), l.now).unwrap()));
}
