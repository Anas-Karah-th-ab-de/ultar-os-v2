use super::a;
use super::auto::{prefix, Link};
use crate::addr;
use crate::iface::{Way, DETECT};
use crate::nd;
use crate::neigh::{Look, Pace, Table, MAX};
use crate::HEADER;

const HE: [u8; 6] = [2, 0, 0, 0, 0, 2];
const EVE: [u8; 6] = [2, 0, 0, 0, 0, 0xee];

#[test]
fn asked_three_times_then_gone_then_asked_again() {
    let (mut t, ip) = (Table::default(), a("fe80::2"));
    assert_eq!(t.look(ip, 0), Look::Wait { ask: true });
    assert_eq!(t.look(ip, 500), Look::Wait { ask: false });
    assert_eq!(t.look(ip, 1_000), Look::Wait { ask: true });
    assert_eq!(t.look(ip, 2_000), Look::Wait { ask: true });
    assert_eq!(t.look(ip, 3_000), Look::Gone);
    assert_eq!(t.look(ip, 6_000), Look::Wait { ask: true });
}

#[test]
fn an_answer_counts_for_a_while() {
    let (mut t, ip) = (Table::default(), a("fe80::2"));
    t.look(ip, 100_000);
    t.answer(ip, Some(HE), true, true, 100_010);
    assert_eq!(t.look(ip, 129_000), Look::Send { mac: HE, ask: false });
    // old: used, and asked for
    assert_eq!(t.look(ip, 131_000), Look::Send { mac: HE, ask: true });
    assert_eq!(t.look(ip, 131_100), Look::Send { mac: HE, ask: false });
    t.answer(ip, Some(HE), true, false, 131_200);
    assert_eq!(t.look(ip, 140_000), Look::Send { mac: HE, ask: false });
    // three questions without an answer: from the beginning, to everybody
    for i in 0..3 {
        assert_eq!(t.look(ip, 170_000 + i * 1_000), Look::Send { mac: HE, ask: true });
    }
    assert_eq!(t.look(ip, 173_000), Look::Wait { ask: true });
}

#[test]
fn nobody_takes_over_a_neighbour_unasked() {
    let (mut t, ip) = (Table::default(), a("fe80::2"));
    t.answer(ip, Some(EVE), true, true, 100_000);
    assert_eq!(t.len(), 0, "never asked");
    t.look(ip, 100_000);
    t.answer(ip, Some(EVE), false, true, 100_005);
    assert_eq!(t.mac(ip), None, "not an answer");
    t.answer(ip, Some(HE), true, true, 100_010);
    t.answer(ip, Some(EVE), true, true, 100_020);
    t.answer(ip, Some(EVE), false, true, 100_030);
    assert_eq!(t.mac(ip), Some(HE), "no question is open");
    assert_eq!(t.look(ip, 101_500), Look::Send { mac: HE, ask: true }, "but it is asked for again");
}

#[test]
fn the_table_is_bounded() {
    let mut t = Table::default();
    for i in 0..2_000u64 {
        let mut ip = a("fe80::");
        ip[8..].copy_from_slice(&i.to_be_bytes());
        t.asked_us(ip, HE);
    }
    assert_eq!(t.len(), MAX);
}

#[test]
fn a_search_through_the_network_does_not_push_out_who_answered() {
    let (mut t, router) = (Table::default(), a("fe80::2"));
    t.look(router, 0);
    assert!(t.answer(router, Some(HE), true, true, 10));
    for i in 0..2_000u64 {
        let mut ip = a("fe80::1:0:0:0");
        ip[8..].copy_from_slice(&i.to_be_bytes());
        t.look(ip, 1_000 + i);
    }
    assert_eq!((t.len(), t.mac(router)), (MAX, Some(HE)));
}

/// As the kernel uses it for IPv4: known by card and address, asked for faster, never given up.
#[test]
fn a_replaced_router_is_noticed_and_two_networks_may_have_the_same_addresses() {
    let mut t = Table::new(Pace { ask: 300, tries: 10, gone: 300 });
    let (cable, air) = ((0, [192, 168, 178, 1]), (1, [192, 168, 178, 1]));
    for (at, mac) in [(cable, HE), (air, EVE)] {
        assert_eq!(t.look(at, 100_000), Look::Wait { ask: true });
        assert!(t.answer(at, Some(mac), true, true, 100_010));
    }
    assert_eq!(t.look(cable, 101_000), Look::Send { mac: HE, ask: false });
    assert_eq!(t.look(air, 101_000), Look::Send { mac: EVE, ask: false });
    // another one took over the address: it is asked after a while, and answers
    assert_eq!(t.look(cable, 131_000), Look::Send { mac: HE, ask: true });
    assert!(t.answer(cable, Some(EVE), true, true, 131_005));
    assert_eq!(t.look(cable, 131_010), Look::Send { mac: EVE, ask: false });
    // the cable goes into another network
    t.retain(|a| a.0 != 0);
    for i in 0..40 {
        assert_eq!(t.look(cable, 132_000 + i * 300), Look::Wait { ask: true });
    }
    assert_eq!(t.look(air, 131_000), Look::Send { mac: EVE, ask: true });
}

#[test]
fn a_question_is_answered_to_a_neighbour_only() {
    let mut l = Link::up();
    let me = l.iface.link_local().unwrap();
    l.iface.take_out();
    let g = addr::solicited_node(me);
    l.put(&nd::solicit(a("fe80::2"), g, me, HE), HE);
    let out = l.iface.take_out();
    assert_eq!((out.len(), out[0].0, out[0].1[HEADER]), (1, HE, 136));
    // a sender from elsewhere would fill the table
    l.put(&nd::solicit(a("2606::1"), g, me, EVE), EVE);
    // an address that is not ours
    l.put(&nd::solicit(a("fe80::2"), addr::solicited_node(a("fe80::77")), a("fe80::77"), HE), HE);
    assert!(l.iface.take_out().is_empty());
}

#[test]
fn the_next_router_takes_over() {
    let mut l = Link::up();
    l.advert("fe80::a", 0x08, 1800, &[prefix("2001:db8:1:2::", 64, 0xc0, 86400, 14400)]);
    l.advert("fe80::b", 0, 1800, &[]);
    l.wait(DETECT);
    let (src, dst) = (l.iface.own()[1], a("2606::1"));
    assert_eq!(l.iface.routers(l.now)[0], a("fe80::a"), "high preference");
    // the first one does not answer
    for _ in 0..3 {
        assert_eq!(l.iface.way(src, dst, l.now), Way::Wait);
        l.wait(1_000);
    }
    l.iface.take_out();
    assert_eq!(l.iface.way(src, dst, l.now), Way::Wait);
    let out = l.iface.take_out();
    assert_eq!(out[0].1[HEADER + 8..HEADER + 24], a("fe80::b"), "the other one is asked for");
    let answer = nd::neighbour(a("fe80::b"), src, HE);
    l.put(&answer, HE);
    assert_eq!(l.iface.way(src, dst, l.now), Way::To(HE));
}
