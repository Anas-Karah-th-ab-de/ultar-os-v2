use super::{a, head};
use crate::addr;
use crate::nd::{self, Message};
use crate::packet::{self, parse};
use crate::*;

const MAC: [u8; 6] = [2, 0, 0, 0, 0, 9];

fn read(p: &[u8]) -> Option<Message> {
    let h = parse(p)?;
    nd::parse(&h, &p[h.body..h.end])
}

#[test]
fn a_question_and_its_answer() {
    let (me, he) = (a("fe80::1"), a("fe80::2"));
    let q = nd::solicit(me, addr::solicited_node(he), he, MAC);
    assert_eq!(read(&q), Some(Message::Solicit { target: he, mac: Some(MAC) }));
    let r = nd::neighbour(he, me, MAC);
    let want = Message::Neighbour { target: he, mac: Some(MAC), solicited: true, replace: true };
    assert_eq!(read(&r), Some(want));
    let all = nd::neighbour(he, addr::ALL_NODES, MAC);
    assert!(matches!(read(&all), Some(Message::Neighbour { solicited: false, .. })));
}

#[test]
fn nobody_behind_a_router_gets_a_message_in() {
    let (me, he) = (a("fe80::1"), a("fe80::2"));
    let good = nd::solicit(me, addr::solicited_node(he), he, MAC);
    let mut far = good.clone();
    far[7] = 254;
    assert_eq!(read(&far), None, "hop limit");
    let mut bad = good.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert_eq!(read(&bad), None, "checksum");
    // an option of length zero, a code, a group as target
    for (at, v) in [(HEADER + 25, 0), (HEADER + 1, 1), (HEADER + 8, 0xff)] {
        let mut p = good.clone();
        p[at] = v;
        let mut m = p.split_off(HEADER);
        packet::seal(me, addr::solicited_node(he), &mut m);
        p.extend(m);
        assert_eq!(read(&p), None, "byte {at}");
    }
    assert_eq!(read(&good[..good.len() - 1]), None, "cut off");
}

#[test]
fn the_search_for_a_duplicate_has_no_address_of_its_own() {
    let t = a("fe80::7");
    let q = nd::solicit(addr::ANY, addr::solicited_node(t), t, MAC);
    assert_eq!(read(&q), Some(Message::Solicit { target: t, mac: None }));
    let direct = nd::solicit(addr::ANY, t, t, MAC);
    assert_eq!(read(&direct), None, "never to one device");
}

#[test]
fn extension_headers() {
    let (s, d) = (a("2001:db8::1"), a("2001:db8::2"));
    let ext = |next: u8, third: u8| [next, 0, 0, third, 0, 0, 0, 0];
    let with = |first: u8, headers: &[[u8; 8]]| {
        let mut b: Vec<u8> = headers.concat();
        b.extend_from_slice(b"12345678");
        packet::build(s, d, first, 64, &b)
    };
    let p = with(0, &[ext(60, 0), ext(43, 0), ext(17, 0)]);
    let h = head(&p);
    assert_eq!((h.proto, &p[h.body..h.end]), (17, &b"12345678"[..]));
    assert_eq!(parse(&with(43, &[ext(17, 1)])), None, "segments left");
    assert_eq!(parse(&with(44, &[ext(17, 0)])), None, "a fragment");
    assert_eq!(parse(&with(60, &[ext(0, 0), ext(17, 0)])), None, "hop-by-hop in the middle");
    assert_eq!(parse(&with(59, &[])), None, "no next header");
    assert_eq!(parse(&with(60, &[ext(60, 0); 12])), None, "without end");
    let mut long = with(60, &[ext(17, 0)]);
    long[HEADER + 1] = 200;
    assert_eq!(parse(&long), None, "longer than the packet");
    let v4 = [0x45u8; 60];
    assert_eq!(parse(&v4), None);
}

#[test]
fn a_report_carries_the_router_alert() {
    let g = [a("ff02::1:ff00:1"), a("ff02::1:ff00:2")];
    let p = nd::listener_report(a("fe80::1"), &g);
    let h = head(&p);
    assert_eq!((h.hops, h.dst, h.proto, h.body), (1, addr::MLD_ROUTERS, ICMP6, HEADER + 8));
    let m = &p[h.body..h.end];
    assert_eq!(packet::sum(h.src, h.dst, ICMP6, m), 0xffff);
    assert_eq!((m[0], m[7], m.len()), (143, 2, 8 + 2 * 20));
    assert_eq!(p[HEADER + 2..HEADER + 6], [5, 2, 0, 0]);
}

#[test]
fn fragmentation_needed_names_the_connection() {
    let mut m = vec![3u8, 4, 0, 0, 0, 0, 5, 0xd4, 0x45, 0, 5, 0xdc, 0, 1, 0x40, 0, 63, 6, 0, 0];
    m.extend_from_slice(&[192, 168, 1, 2, 9, 9, 9, 9, 0x9c, 0x40, 1, 0xbb, 1, 2, 3, 4]);
    let t = packet::fragmentation_needed(&m).unwrap();
    assert_eq!((t.mtu, t.ports, t.seq), (1492, (40000, 443), 0x01020304));
    assert_eq!((t.src, t.dst), (Ip::V4([192, 168, 1, 2]), Ip::V4([9, 9, 9, 9])));
    assert_eq!(packet::fragmentation_needed(&m[..m.len() - 1]), None);
    for (at, v) in [(0, 11), (1, 1), (8, 0x65), (8, 0x44), (8, 0x4f), (15, 1), (17, 17)] {
        let mut bad = m.clone();
        bad[at] = v;
        assert_eq!(packet::fragmentation_needed(&bad), None, "{at}");
    }
}

#[test]
fn too_big_names_the_connection() {
    let mut seg = [0u8; 20];
    seg[..8].copy_from_slice(&[0x9c, 0x40, 1, 0xbb, 1, 2, 3, 4]);
    let inner = packet::build(a("2001:db8::1"), a("2606::1"), 6, 64, &seg);
    let mut m = Vec::from([2u8, 0, 0, 0, 0, 0, 5, 0]);
    m.extend_from_slice(&inner);
    let t = packet::too_big(&m).unwrap();
    assert_eq!((t.mtu, t.ports, t.seq), (1280, (40000, 443), 0x01020304));
    assert_eq!((t.src, t.dst), (Ip::V6(a("2001:db8::1")), Ip::V6(a("2606::1"))));
    m[8 + 6] = 17;
    assert_eq!(packet::too_big(&m), None, "only TCP");
    assert_eq!(packet::too_big(&m[..40]), None);
}
