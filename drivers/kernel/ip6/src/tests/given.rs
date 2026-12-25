//! Given addresses: a DHCPv6 server played here, and what a person sets.

use super::auto::{prefix, Link};
use super::{a, head, numbers};
use crate::addr::{self, V6};
use crate::dhcp6::{self, Client, Want};
use crate::iface::{setting, Fixed, Given, Way, DETECT};
use crate::nd;
use crate::packet;
use crate::*;

const NET: &str = "2001:db8:1:2::";
const GIVEN: &str = "2001:db8:1:2::d00d";
const SERVER: &[u8] = &[0, 3, 0, 1, 2, 0, 0, 0, 0, 0xfe];
const SERVER_IP: &str = "fe80::547";
const MANAGED: u8 = 0x80;
const OTHER: u8 = 0x40;

fn opt(kind: u16, data: &[u8]) -> Vec<u8> {
    [&kind.to_be_bytes()[..], &(data.len() as u16).to_be_bytes(), data].concat()
}

fn times(list: &[u32]) -> Vec<u8> {
    list.iter().flat_map(|t| t.to_be_bytes()).collect()
}

/// An association with one address: T1, T2, preferred, valid.
fn ia(ip: &str, t: [u32; 4]) -> Vec<u8> {
    let one = opt(5, &[&a(ip)[..], &times(&t[2..])].concat());
    opt(3, &[&[0, 0, 0, 1][..], &times(&t[..2]), &one].concat())
}

/// A question as the server reads it: message, number, options.
#[derive(Clone, Debug)]
struct Asked {
    kind: u8,
    xid: [u8; 3],
    options: Vec<(u16, Vec<u8>)>,
}

impl Asked {
    fn get(&self, kind: u16) -> Option<&[u8]> {
        self.options.iter().find(|o| o.0 == kind).map(|o| &o.1[..])
    }

    /// The address asked for in the association.
    fn address(&self) -> Option<V6> {
        self.get(3)?.get(16..32)?.try_into().ok()
    }
}

/// The DHCPv6 questions among what the interface sent, each checked as a packet.
fn asked(l: &mut Link) -> Vec<Asked> {
    let out = l.iface.take_out();
    let questions = out.iter().filter(|(_, p)| p[6] == 17);
    questions
        .map(|(mac, p)| {
            let h = head(p);
            assert_eq!((*mac, h.dst), ([0x33, 0x33, 0, 1, 0, 2], dhcp6::AGENTS));
            assert_eq!(Some(h.src), l.iface.link_local());
            assert_eq!(packet::sum(h.src, h.dst, 17, &p[h.body..h.end]), 0xffff);
            assert_eq!(p[h.body..h.body + 4], [2, 0x22, 2, 0x23]);
            let m = &p[h.body + 8..h.end];
            let (mut at, mut options) = (4, Vec::new());
            while at < m.len() {
                let len = usize::from(u16::from_be_bytes([m[at + 2], m[at + 3]]));
                options.push((u16::from_be_bytes([m[at], m[at + 1]]), m[at + 4..at + 4 + len].to_vec()));
                at += 4 + len;
            }
            Asked { kind: m[0], xid: [m[1], m[2], m[3]], options }
        })
        .collect()
}

impl Link {
    /// Waits until a question goes out, at most `ms`.
    fn question(&mut self, ms: u64) -> Option<Asked> {
        for _ in 0..=ms / 100 {
            if let Some(q) = asked(self).pop() {
                return Some(q);
            }
            self.wait(100);
        }
        None
    }

    fn served(&mut self, from: &str, to: V6, m: &[u8]) {
        let p = packet::udp(a(from), to, 64, (547, 546), m);
        let h = head(&p);
        self.iface.served(&h, &p[h.body + 8..h.end], self.now, &mut self.random);
    }

    fn answer(&mut self, q: &Asked, kind: u8, options: &[Vec<u8>]) {
        let id = opt(1, q.get(1).unwrap());
        let m = [&[kind, q.xid[0], q.xid[1], q.xid[2]][..], &id, &opt(2, SERVER), &options.concat()].concat();
        let to = self.iface.link_local().unwrap();
        self.served(SERVER_IP, to, &m);
    }

    /// Up to a given address in use: T1 100 s, T2 160 s, preferred 200 s, valid 400 s.
    fn given() -> Link {
        let mut l = Link::up();
        l.advert("fe80::fe", MANAGED, 1800, &[prefix(NET, 64, 0x80, 86400, 14400)]);
        let q = l.question(1_100).expect("who gives addresses?");
        l.answer(&q, 2, &[ia(GIVEN, [100, 160, 200, 400])]);
        let q = l.question(1_300).expect("the request");
        assert_eq!((q.kind, q.get(2), q.address()), (3, Some(SERVER), Some(a(GIVEN))));
        l.answer(&q, 7, &[ia(GIVEN, [100, 160, 200, 400]), opt(23, &a("2001:db8:1:2::53"))]);
        assert!(l.public().is_empty(), "still looked for");
        l.wait(DETECT);
        l
    }
}

#[test]
fn a_server_gives_an_address_and_it_is_kept() {
    let mut l = Link::given();
    assert_eq!(l.public(), [a(GIVEN)]);
    assert_eq!(l.iface.dns().collect::<Vec<_>>(), [a("2001:db8:1:2::53")]);
    assert_eq!(l.iface.source(a("2606::1"), l.now), Some(a(GIVEN)));
    let t = l.iface.text(l.now);
    assert!(t.contains("address=2001:db8:1:2::d00d/128 preferred dhcp\n") && t.contains("dhcp=bound\n"), "{t}");
    asked(&mut l);
    assert!(l.question(97_000).is_none(), "nothing before T1");
    let q = l.question(2_500).expect("renewed");
    assert_eq!((q.kind, q.get(2), q.address()), (5, Some(SERVER), Some(a(GIVEN))));
    l.answer(&q, 7, &[ia(GIVEN, [100, 160, 200, 400])]);
    // the next time its server is silent: any may answer, then the time is over
    let q = l.question(101_000).unwrap();
    assert_eq!(q.kind, 5);
    let q = std::iter::repeat_with(|| l.question(61_000).unwrap()).find(|q| q.kind != 5).unwrap();
    assert_eq!((q.kind, q.get(2), q.address()), (6, None, Some(a(GIVEN))));
    assert!(l.iface.addresses.iter().any(|x| x.ip == a(GIVEN) && x.usable()));
    l.wait(400_000);
    assert!(l.public().is_empty());
    assert_eq!(l.question(61_000).unwrap().kind, 1, "from the beginning");
}

#[test]
fn the_question_says_nothing_about_the_device() {
    let mut l = Link::up();
    l.advert("fe80::fe", MANAGED, 1800, &[]);
    let q = l.question(1_100).unwrap();
    let id = q.get(1).unwrap().to_vec();
    assert_eq!((q.kind, id.len(), &id[..2]), (1, 18, &[0, 4][..]));
    assert!(!id.windows(6).any(|w| w == [2, 0, 0, 0, 0, 1]), "not the Ethernet address");
    let kinds: Vec<u16> = q.options.iter().map(|o| o.0).collect();
    assert_eq!(kinds, [1, 8, 3, 6], "identifier, time, association, wishes");
    assert_eq!((q.get(8), q.address()), (Some(&[0, 0][..]), None));
    // unplugged and in again: the same client; another Ethernet address: another one
    let again = |l: &mut Link, mac: [u8; 6]| {
        l.iface.stop();
        l.iface.start(mac, l.now, &mut l.random);
        l.wait(DETECT);
        l.advert("fe80::fe", MANAGED, 1800, &[]);
        l.question(1_100).unwrap().get(1).unwrap().to_vec()
    };
    assert_eq!(again(&mut l, [2, 0, 0, 0, 0, 1]), id);
    assert_ne!(again(&mut l, [2, 0, 0, 0, 0, 2]), id);
}

#[test]
fn without_a_hint_of_the_router_nobody_is_asked() {
    let mut l = Link::up();
    l.advert("fe80::fe", 0, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400)]);
    assert!(l.question(120_000).is_none());
    assert!(l.iface.text(l.now).contains("dhcp=off\n"));
}

#[test]
fn only_the_name_servers_where_the_router_says_so() {
    let mut l = Link::up();
    l.advert("fe80::fe", OTHER, 1800, &[prefix(NET, 64, 0xc0, 86400, 86400)]);
    let q = l.question(1_100).unwrap();
    assert_eq!((q.kind, q.get(3)), (11, None));
    l.answer(&q, 7, &[opt(23, &[a("2001:db8:1:2::53"), a("fe80::53")].concat()), opt(32, &times(&[60]))]);
    assert_eq!(l.iface.dns().collect::<Vec<_>>(), [a("2001:db8:1:2::53"), a("fe80::53")]);
    asked(&mut l);
    // a minute is not believed: at least ten
    assert!(l.question(598_000).is_none());
    assert_eq!(l.question(3_000).unwrap().kind, 11);
    assert_eq!(l.public().len(), 1, "the address formed here");
    // another router gives addresses out as well
    l.advert("fe80::fd", MANAGED, 1800, &[]);
    assert_eq!(l.question(1_100).unwrap().kind, 1);
}

#[test]
fn the_best_offer_of_the_first_second_wins() {
    let mut l = Link::up();
    l.advert("fe80::fe", MANAGED, 1800, &[]);
    let q = l.question(1_100).unwrap();
    let offer = |ip: &str, preference: u8| vec![ia(ip, [0, 0, 200, 400]), opt(7, &[preference])];
    l.answer(&q, 2, &offer("2001:db8::1", 5));
    l.answer(&q, 2, &offer("2001:db8::2", 9));
    l.answer(&q, 2, &offer("2001:db8::3", 9));
    assert!(l.question(500).is_none(), "others may be better");
    assert_eq!(l.question(700).unwrap().address(), Some(a("2001:db8::2")));
    // the highest preference: at once
    let mut l = Link::up();
    l.advert("fe80::fe", MANAGED, 1800, &[]);
    let q = l.question(1_100).unwrap();
    l.answer(&q, 2, &offer("2001:db8::4", 255));
    assert_eq!(l.question(100).unwrap().address(), Some(a("2001:db8::4")));
}

#[test]
fn answers_that_do_not_count() {
    let mut l = Link::up();
    l.advert("fe80::fe", MANAGED, 1800, &[]);
    let q = l.question(1_100).unwrap();
    let to = l.iface.link_local().unwrap();
    let good = |q: &Asked| [&[2, q.xid[0], q.xid[1], q.xid[2]][..], &opt(1, q.get(1).unwrap()), &opt(2, SERVER), &ia(GIVEN, [0, 0, 200, 400]), &opt(7, &[255])].concat();
    let whole = good(&q);
    l.served("2001:db8::547", to, &whole);
    l.served(SERVER_IP, addr::ALL_NODES, &whole);
    let mut other = whole.clone();
    other[2] ^= 1;
    l.served(SERVER_IP, to, &other);
    let mut other = whole.clone();
    other[10] ^= 1; // somebody else's identifier
    l.served(SERVER_IP, to, &other);
    for bad in [
        [&whole[..4], &opt(2, SERVER), &ia(GIVEN, [0, 0, 200, 400])].concat(),
        [&whole[..4 + 22], &ia(GIVEN, [0, 0, 200, 400])].concat(),
        [&whole[..4 + 22], &opt(2, SERVER), &ia(GIVEN, [300, 200, 200, 400])].concat(),
        [&whole[..4 + 22], &opt(2, SERVER), &ia(GIVEN, [0, 0, 500, 400])].concat(),
        [&whole[..4 + 22], &opt(2, &[7; 200]), &ia(GIVEN, [0, 0, 200, 400])].concat(),
        [&whole[..4 + 22], &opt(2, SERVER), &opt(13, &[0, 2])].concat(),
        whole[..60].to_vec(),
    ] {
        l.served(SERVER_IP, to, &bad);
    }
    for ip in ["fe80::1", "ff02::1", "::1", "::ffff:10.0.0.1", "::"] {
        l.answer(&q, 2, &[ia(ip, [0, 0, 200, 400]), opt(7, &[255])]);
    }
    let q = l.question(1_300).unwrap();
    assert_eq!(q.kind, 1, "still looking for a server");
    l.served(SERVER_IP, to, &good(&q));
    assert_eq!(l.question(100).unwrap().kind, 3);
}

#[test]
fn an_address_somebody_else_has_is_declined() {
    let mut l = Link::up();
    l.advert("fe80::fe", MANAGED, 1800, &[]);
    let q = l.question(1_100).unwrap();
    l.answer(&q, 2, &[ia(GIVEN, [0, 0, 200, 400]), opt(7, &[255])]);
    let q = l.question(200).unwrap();
    l.answer(&q, 7, &[ia(GIVEN, [0, 0, 200, 400])]);
    let other = [2, 0, 0, 0, 0, 5];
    l.put(&nd::neighbour(a(GIVEN), addr::ALL_NODES, other), other);
    let q = l.question(200).unwrap();
    assert_eq!((q.kind, q.get(2), q.address()), (9, Some(SERVER), Some(a(GIVEN))));
    l.answer(&q, 7, &[]);
    assert!(l.question(9_800).is_none() && l.public().is_empty());
    assert_eq!(l.question(500).unwrap().kind, 1);
}

#[test]
fn a_server_takes_an_address_back() {
    // "it is over" and "I know nothing about it"
    let unknown = opt(3, &[&[0, 0, 0, 1][..], &times(&[0, 0]), &opt(13, &[0, 3])].concat());
    for says in [ia(GIVEN, [0, 0, 0, 0]), unknown] {
        let mut l = Link::given();
        let q = l.question(101_000).unwrap();
        l.answer(&q, 7, &[says]);
        assert!(l.public().is_empty());
        assert_eq!(l.question(100).unwrap().kind, 1);
    }
    // another one in its place
    let mut l = Link::given();
    let q = l.question(101_000).unwrap();
    l.answer(&q, 7, &[ia("2001:db8:1:2::beef", [0, 0, 200, 400])]);
    l.wait(DETECT);
    assert_eq!(l.public(), [a("2001:db8:1:2::beef")]);
    // an answer without a word about it: the address stays, the question comes again
    let q = l.question(101_000).unwrap();
    l.answer(&q, 7, &[]);
    assert_eq!((l.public().len(), l.question(12_000).unwrap().kind), (1, 5));
}

#[test]
fn a_silent_link_is_asked_ever_more_rarely() {
    let (mut c, mut random) = (Client::default(), numbers(3));
    c.want(Want::Address, 0, &mut random);
    let mut at = Vec::new();
    for now in (0..40_000_000u64).step_by(100) {
        if c.tick(now, &mut random).is_some() {
            at.push(now);
        }
    }
    let gaps: Vec<u64> = at.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(at[0] < 1_000 && (1_000..=1_200).contains(&gaps[0]), "{gaps:?}");
    assert!(gaps[1..10].windows(2).all(|w| w[1] * 10 > w[0] * 15), "{gaps:?}");
    assert!(gaps.iter().all(|g| *g <= 3_960_100) && gaps[12..].iter().all(|g| *g >= 3_240_000), "{gaps:?}");
}

/// Whatever a server sends: no panic, and bounded.
#[test]
fn random_answers_do_no_harm() {
    let mut next = numbers(9);
    let (mut c, mut random) = (Client::default(), numbers(4));
    c.rename(&mut random);
    c.want(Want::Address, 0, &mut random);
    let mut now = 0;
    for _ in 0..100_000u32 {
        now += 100 + next() % 5_000;
        let Some(q) = c.tick(now, &mut random) else { continue };
        let kind = if q[0] == 1 { 2 } else { 7 };
        // the start of a right answer, then options of random kinds and lengths
        let mut m = [&[kind, q[1], q[2], q[3]][..], &q[4..26], &opt(2, SERVER)].concat();
        for _ in 0..next() % 5 {
            let kind = [3, 5, 7, 13, 23, 32, 82, 83][(next() % 8) as usize];
            let data: Vec<u8> = (0..next() % 60).map(|_| next() as u8).collect();
            m.extend(opt(kind, &data));
        }
        if next().is_multiple_of(2) {
            m.extend(ia(GIVEN, [next() as u32 >> 8, next() as u32 >> 8, next() as u32, next() as u32]));
        }
        m.truncate(m.len() - (next() % 3) as usize);
        let _ = c.input(&m, now, &mut random);
        assert!(c.dns().len() <= 4);
    }
}

fn fixed(l: &str) -> Fixed {
    setting(l).flatten().unwrap_or_else(|| panic!("{l}"))
}

#[test]
fn a_fixed_address_goes_its_own_way_out() {
    let mut l = Link::up();
    l.advert("fe80::fe", MANAGED, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400)]);
    l.wait(DETECT);
    let f = fixed("static 2001:db8:9::5/64 2001:db8:9::1 2001:db8:9::53,2606:4700::1111");
    let now = l.now;
    l.iface.give(Some(Given::Fixed(f)), now, &mut l.random);
    l.iface.take_out();
    l.advert("fe80::fe", MANAGED, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400), vec![5, 1, 0, 0, 0, 0, 5, 0xd4]]);
    l.wait(DETECT);
    let ip = a("2001:db8:9::5");
    assert_eq!((l.public(), l.iface.mtu()), (vec![ip], 1492));
    assert_eq!(l.iface.routers(l.now), [a("2001:db8:9::1")]);
    assert_eq!(l.iface.dns().collect::<Vec<_>>(), [a("2001:db8:9::53"), a("2606:4700::1111")]);
    assert_eq!(l.iface.way(ip, a("2606::1"), l.now), Way::Wait, "the router is asked for");
    let out = l.iface.take_out();
    assert!(out.iter().any(|(_, p)| p[HEADER] == 135 && p[48..64] == a("2001:db8:9::1")));
    let t = l.iface.text(l.now);
    assert!(t.contains("mode=static\n") && t.contains("address=2001:db8:9::5/64 preferred static\n"), "{t}");
    // nobody is asked for anything else, for as long as it stands
    for _ in 0..200 {
        l.wait(60_000);
    }
    assert!(l.iface.take_out().iter().all(|(_, p)| p[6] != 17 && p[HEADER] != 133));
    assert_eq!(l.public(), [ip]);
    // the cable out and in again
    let now = l.now;
    l.iface.stop();
    assert!(l.public().is_empty() && l.iface.routers(now).is_empty());
    l.iface.start([2, 0, 0, 0, 0, 1], now, &mut l.random);
    l.wait(DETECT);
    assert_eq!(l.public(), [ip]);
    // and back to what the network says
    let now = l.now;
    l.iface.give(None, now, &mut l.random);
    l.wait(DETECT);
    assert!(l.public().is_empty());
    l.advert("fe80::fe", 0, 1800, &[prefix(NET, 64, 0xc0, 86400, 14400)]);
    l.wait(DETECT);
    assert!(addr::same_prefix(l.public()[0], a(NET), 64));
}

#[test]
fn a_fixed_address_waits_until_its_other_owner_is_gone() {
    let mut l = Link::up();
    let (now, other) = (l.now, [2, 0, 0, 0, 0, 5]);
    let f = Given::Fixed(fixed("static 2001:db8:9::5/64"));
    l.iface.give(Some(f), now, &mut l.random);
    let claim = nd::neighbour(a("2001:db8:9::5"), addr::ALL_NODES, other);
    l.put(&claim, other);
    l.wait(DETECT);
    assert!(l.public().is_empty());
    assert!(l.iface.text(l.now).contains("address=2001:db8:9::5/64 duplicate static\n"));
    l.iface.take_out();
    l.wait(60_000);
    let asks = |l: &mut Link| l.iface.take_out().iter().any(|(_, p)| p[HEADER] == 135 && head(p).src == addr::ANY);
    assert!(asks(&mut l), "looked for again");
    l.put(&claim, other);
    l.wait(DETECT);
    assert!(l.public().is_empty());
    l.wait(60_000);
    l.wait(DETECT);
    assert_eq!(l.public(), [a("2001:db8:9::5")], "nobody answered any more");
}

#[test]
fn what_a_person_may_set() {
    assert_eq!(setting("auto"), Some(None));
    let f = fixed("static 2001:db8::5/64 fe80::1 ::1:2");
    assert_eq!((f.ip, f.len, f.gateway, f.dns), (a("2001:db8::5"), 64, Some(a("fe80::1")), vec![a("::1:2")]));
    let f = fixed("static fd00::5/48 -");
    assert_eq!((f.gateway, f.dns.len()), (None, 0));
    for bad in [
        "", "dhcp", "auto jetzt", "static", "static 2001:db8::5", "static 2001:db8::5/0", "static 2001:db8::5/129",
        "static ::1/128", "static ::/64", "static ff02::5/64", "static fe80::5/64", "static ::ffff:10.0.0.1/96", "static 10.0.0.1/24",
        "static 2001:db8::5/64 ::", "static 2001:db8::5/64 2001:db8::5", "static 2001:db8::5/64 ff02::2",
        "static 2001:db8::5/64 - 9.9.9.9", "static 2001:db8::5/64 - ::1", "static 2001:db8::5/64 - ::2,::3,::4,::5,::6",
        "static 2001:db8::5/64 - ::2 mehr", "Static 2001:db8::5/64",
    ] {
        assert_eq!(setting(bad), None, "{bad}");
    }
}
