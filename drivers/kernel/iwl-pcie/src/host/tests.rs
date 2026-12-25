//! Der Zugangspunkt gegen die nachgebildete Karte: was in welcher Reihenfolge an die Firmware geht,
//! über welche Warteschlange ein Rahmen hinausgeht, und was von draußen nicht durchkommt.

use super::*;
use crate::sim::{self, Bad, Card};
use crate::{boot, dev};
use std::sync::MutexGuard;
use std::vec;

const PHONE: Mac = [0x02, 1, 2, 3, 4, 5];
const TABLET: Mac = [0x02, 9, 9, 9, 9, 9];
const ALL: Mac = [0xff; 6];

const LINK: cmd::Id = cmd::LINK_CONFIG;
const MAC: cmd::Id = cmd::MAC_CONFIG;
const STA: cmd::Id = cmd::STA_CONFIG;
const QUEUE: cmd::Id = cmd::SCD_QUEUE_CONFIG;

/// Eine Karte, die läuft, und ihre Adresse.
fn up() -> (MutexGuard<'static, ()>, Card, Mac) {
    let one = sim::alone();
    let card = sim::card(Bad::Nothing);
    let (log, t) = boot::start(&sim::ucode(), None);
    let me = dev::install(t.ok_or(log).unwrap()).unwrap();
    card.commands();
    (one, card, me)
}

fn start() -> Order {
    let (head, tail) = (vec![0x80; 60], vec![48, 2, 1, 0]);
    Order::Start { channel: 6, interval: 100, dtim: 2, head, tail }
}

fn asked(mac: Mac) -> Asked {
    let ht = ultar_iwl::ht::capabilities(false)[2..].try_into().ok();
    let rates = vec![0x82, 0x84, 0x8b, 0x96, 0x0c, 0x18];
    Asked { mac, aid: 1, qos: true, protects: false, rates, ht, vht: None }
}

/// Ein Netz mit einem offenen Gast.
fn with_guest(card: &Card, mac: Mac) {
    if dev::with(|w| w.hosting.on()) != Some(true) {
        order(start()).unwrap();
        order(Order::Key { station: None, idx: 1, key: [1; 16] }).unwrap();
    }
    order(Order::Station(asked(mac))).unwrap();
    order(Order::Key { station: Some(mac), idx: 0, key: [2; 16] }).unwrap();
    order(Order::Open { station: mac }).unwrap();
    dev::poll();
    card.commands();
    card.sent();
}

fn done(card: &Card) -> Vec<cmd::Id> {
    card.commands().into_iter().map(|c| (c.0 .0, c.0 .1)).collect()
}

fn eth(to: Mac, from: Mac, kind: u16) -> Vec<u8> {
    [&to[..], &from, &kind.to_be_bytes(), &[7; 40]].concat()
}

/// Was der Gast `from` an `eth` schickt, wie es über den Funk geht.
fn by_air(eth: &[u8], me: Mac, seq: u16) -> Vec<u8> {
    let (h, b) = frame::to_80211(eth, me, false, seq).unwrap();
    [h, b].concat()
}

fn events() -> Vec<Event> {
    core::iter::from_fn(dev::try_next_event).collect()
}

fn received() -> Vec<Vec<u8>> {
    dev::with(|w| w.rx_eth.drain(..).collect()).unwrap()
}

#[test]
fn the_card_becomes_an_access_point_and_a_station_again() {
    let (_one, card, me) = up();
    order(start()).unwrap();
    let sent = card.commands();
    let ids: Vec<_> = sent.iter().map(|c| (c.0 .0, c.0 .1)).collect();
    // the station's link and MAC go, the access point's come; channel, link, beacon, own stations
    let link_and_mac = [LINK, MAC, MAC, LINK, cmd::PHY_CONTEXT, LINK, LINK];
    let rest = [ap::BEACON_TEMPLATE, LINK, STA, QUEUE, STA, QUEUE];
    assert_eq!(ids, [&link_and_mac[..], &rest].concat());
    assert_eq!(sent[2].1[8], 8, "the MAC is an access point's");
    assert_eq!(sent[2].1[12..18], me);
    assert_eq!(sent[4].1[8], 6, "channel 6");
    assert_eq!(sent[7].1[32..92], [0x80; 60]);
    assert_eq!(card.queues(), 2);
    assert!(dev::text().contains("state access point channel 6 width 20 MHz guests 0"));
    // it does not look around meanwhile
    assert!(dev::scan().is_err());

    order(Order::Stop).unwrap();
    let sent = card.commands();
    let last = sent.iter().rfind(|c| (c.0 .0, c.0 .1) == MAC).unwrap();
    assert_eq!((last.1[4], last.1[8]), (1, 5), "a station's MAC is back");
    assert_eq!((card.queues(), card.wrong()), (0, 0));
    assert!(dev::text().contains("state idle"));
    dev::scan().unwrap();
    crate::lauf::retire();
}

#[test]
fn a_guest_comes_in_step_by_step() {
    let (_one, card, me) = up();
    order(start()).unwrap();
    card.commands();
    // before it has a key nothing opens
    assert!(order(Order::Open { station: PHONE }).is_err());
    order(Order::Station(asked(PHONE))).unwrap();
    // station, rates, the MAC now hears other networks' beacons, its two queues
    let c = card.commands();
    let ids: Vec<_> = c.iter().map(|c| (c.0 .0, c.0 .1)).collect();
    assert_eq!(ids, [STA, cmd::TLC_CONFIG, MAC, QUEUE, QUEUE]);
    assert_eq!((c[0].1[0], &c[0].1[8..14], c[0].1[28], c[0].1[36]), (3, &PHONE[..], 1, 1));
    assert_eq!(card.queues(), 4);
    assert!(order(Order::Open { station: PHONE }).is_err());

    // the handshake goes in the clear, first in line, over its own queue
    dev::send_eapol(PHONE, &[2, 3, 0, 95], false).unwrap();
    let out = card.sent();
    assert_eq!((out.len(), out[0].0), (1, (1 << 3, 0)));
    assert_eq!(u16::from_le_bytes([out[0].1[2], out[0].1[3]]), PLAIN | FIRST);
    // data does not
    dev::with(|w| w.send_eth(&eth(PHONE, me, 0x800), true)).unwrap().unwrap();
    assert_eq!(card.sent(), []);

    order(Order::Key { station: Some(PHONE), idx: 0, key: [2; 16] }).unwrap();
    order(Order::Open { station: PHONE }).unwrap();
    let c = card.commands();
    let ids: Vec<_> = c.iter().map(|c| (c.0 .0, c.0 .1)).collect();
    assert_eq!(ids, [cmd::SEC_KEY, STA, cmd::TLC_CONFIG]);
    assert_eq!((c[0].1[4], c[0].1[12], &c[0].1[16..32]), (1 << 3, 2, &[2; 16][..]));
    assert_eq!(c[1].1[36], 0, "open, and its management frames are not protected");
    dev::with(|w| w.send_eth(&eth(PHONE, me, 0x800), true)).unwrap().unwrap();
    let out = card.sent();
    // under its key: no "plain" flag, the firmware picks the rate; the frame says "protected"
    assert_eq!((out[0].0, &out[0].1[2..4], out[0].1[29] & 0x42), ((1 << 3, 0), &[0, 0][..], 0x42));

    order(Order::Gone { station: PHONE }).unwrap();
    assert_eq!(done(&card), [cmd::TX_FLUSH, cmd::SEC_KEY, QUEUE, QUEUE, cmd::STA_REMOVE, MAC]);
    assert_eq!((card.queues(), card.wrong(), guests().len()), (2, 0, 0));
    crate::lauf::retire();
}

#[test]
fn data_to_all_and_management_frames_take_their_own_queues() {
    let (_one, card, me) = up();
    order(start()).unwrap();
    let hello = eth(ALL, me, 0x806);
    with_guest(&card, PHONE);
    dev::with(|w| w.send_eth(&hello, true)).unwrap().unwrap();
    assert_eq!(card.sent(), [], "nothing goes out in the clear");
    order(Order::Gone { station: PHONE }).unwrap();
    order(Order::Key { station: None, idx: 1, key: [1; 16] }).unwrap();
    dev::with(|w| w.send_eth(&hello, true)).unwrap().unwrap();
    assert_eq!(card.sent(), [], "nobody is there");
    with_guest(&card, PHONE);
    dev::with(|w| w.send_eth(&hello, true)).unwrap().unwrap();
    let out = card.sent();
    // the group's station; 1 Mbit/s, under the key for all, without the QoS field
    assert_eq!((out[0].0, &out[0].1[2..4]), ((1 << 1, 0), &[1, 0][..]));
    assert_eq!((&out[0].1[16..20], out[0].1[28], out[0].1[29]), (&[0, 0x40, 0, 0][..], 0x08, 0x42));
    assert_eq!(&out[0].1[32..38], &ALL);

    // an answer to a station that looks around: the station of the management frames
    let mut f = vec![0x50, 0, 0, 0];
    [TABLET, me, me].iter().for_each(|a| f.extend_from_slice(a));
    f.extend_from_slice(&[0; 40]);
    order(Order::Frame { frame: f.clone() }).unwrap();
    let out = card.sent();
    let flags = u16::from_le_bytes([out[0].1[2], out[0].1[3]]);
    assert_eq!((out[0].0, flags), ((1 << 2, 15), RATE | PLAIN | FIRST));
    // a good-bye: in the clear to a guest whose management frames are not protected; else under its
    // key, over the queue that belongs to it
    f[0] = 0xc0;
    f[4..10].copy_from_slice(&PHONE);
    order(Order::Frame { frame: f.clone() }).unwrap();
    assert_eq!(card.sent()[0].0, (1 << 2, 15));
    order(Order::Station(Asked { protects: true, ..asked(TABLET) })).unwrap();
    f[4..10].copy_from_slice(&TABLET);
    order(Order::Frame { frame: f.clone() }).unwrap();
    assert_eq!(card.sent()[0].0, (1 << 2, 15), "it has no key yet");
    order(Order::Key { station: Some(TABLET), idx: 0, key: [3; 16] }).unwrap();
    order(Order::Frame { frame: f }).unwrap();
    let out = card.sent();
    assert_eq!((out[0].0, out[0].1[2], out[0].1[29]), ((1 << 4, 15), 4, 0x40));
    crate::lauf::retire();
}

#[test]
fn what_comes_in_is_held_to_its_sender_and_its_key() {
    let (_one, card, me) = up();
    order(start()).unwrap();
    order(Order::Station(asked(TABLET))).unwrap();
    // data of somebody who never signed in: reported, not taken; the next right after it is not
    let mine = eth(me, PHONE, 0x800);
    card.hears(&by_air(&mine, me, 1), None);
    card.hears(&by_air(&mine, me, 2), None);
    dev::poll();
    assert_eq!((events(), received()), (vec![Event::Stray { from: PHONE }], vec![]));
    // signed in, not open yet: only the handshake
    card.hears(&by_air(&eth(me, TABLET, 0x800), me, 1), None);
    card.hears(&by_air(&eth(me, TABLET, ETH_P_PAE), me, 2), None);
    dev::poll();
    assert_eq!(events(), [Event::Eapol { from: TABLET, frame: vec![7; 40] }]);

    with_guest(&card, PHONE);
    assert_eq!(received(), Vec::<Vec<u8>>::new());
    card.hears(&by_air(&mine, me, 3), None); // without the key
    card.hears(&by_air(&eth(me, PHONE, ETH_P_PAE), me, 4), None); // a handshake without it as well
    card.hears(&by_air(&mine, me, 5), Some(1));
    card.hears(&by_air(&mine, me, 6), Some(1)); // the same number again
    card.hears(&by_air(&eth(TABLET, PHONE, 0x800), me, 7), Some(2)); // to another guest
    card.hears(&by_air(&eth(ALL, PHONE, 0x806), me, 8), Some(3)); // to everybody: to this device
    let mut again = by_air(&mine, me, 9);
    card.hears(&again, Some(4));
    again[1] |= 8; // sent again, as the acknowledgement was lost
    card.hears(&again, Some(4));
    dev::poll();
    assert_eq!((events(), received()), (vec![], vec![mine.clone(), eth(ALL, PHONE, 0x806), mine]));
    card.says(ap::BEACON_SENT, &[0; 24]);
    dev::poll();
    let t = dev::text();
    assert!(t.contains("guests 2 beacons 1\nguest data in 3 out 0 refused 4 replayed 1"), "{t}");
    assert_eq!(card.sent(), [], "nothing goes on to another guest");
    let seen = guests();
    assert_eq!((seen.len(), seen[1].mac, seen[1].signal_dbm, seen[1].open), (2, PHONE, -48, true));
    crate::lauf::retire();
}

#[test]
fn bundles_of_a_guest_are_confirmed_to_that_guest() {
    let (_one, card, me) = up();
    with_guest(&card, PHONE);
    // "may I send you bundles?" (ADDBA, traffic class 0, 64 frames)
    let mut ask = vec![0xd0, 0, 0, 0];
    [me, PHONE, me].iter().for_each(|a| ask.extend_from_slice(a));
    ask.extend_from_slice(&[0, 0, 3, 0, 5, 0x02, 0x10, 0, 0, 0x10, 0]);
    card.hears(&ask, None);
    dev::poll();
    let c = card.commands();
    assert_eq!((c.len(), (c[0].0 .0, c[0].0 .1), c[0].1[4]), (1, cmd::RX_BAID_CONFIG, 1 << 3));
    let out = card.sent();
    let f = &out[0].1[28..];
    // accepted, by the access point as itself
    assert_eq!((&f[4..10], &f[10..16], &f[16..22]), (&PHONE[..], &me[..], &me[..]));
    assert_eq!(&f[24..29], &[3, 1, 5, 0, 0]);
    // of somebody else: declined
    ask[10..16].copy_from_slice(&TABLET);
    card.hears(&ask, None);
    dev::poll();
    assert_eq!(card.sent(), [], "a stranger is not even answered");
    order(Order::Gone { station: PHONE }).unwrap();
    assert_eq!(done(&card)[0], cmd::RX_BAID_CONFIG, "the bundles end with the guest");
    crate::lauf::retire();
}

#[test]
fn keys_for_all_change_without_a_gap() {
    let (_one, card, _) = up();
    order(start()).unwrap();
    let key = |idx, k| order(Order::Key { station: None, idx, key: [k; 16] }).unwrap();
    key(1, 1);
    key(4, 4);
    card.commands();
    let ops = |card: &Card| -> Vec<(u8, u8)> {
        card.commands().iter().map(|c| (c.1[0], c.1[8])).collect()
    };
    key(2, 2);
    assert_eq!(ops(&card), [(1, 2), (3, 1)], "the new one goes in before the old one goes out");
    key(5, 5);
    assert_eq!(ops(&card), [(1, 5), (3, 4)]);
    key(5, 6);
    assert_eq!(ops(&card), [(3, 5), (1, 5)], "the same number again: the old one first");
    for idx in [0, 3, 6] {
        assert!(order(Order::Key { station: None, idx, key: [0; 16] }).is_err());
    }
    crate::lauf::retire();
}

#[test]
fn many_guests_and_many_networks_cost_no_more_memory() {
    let (_one, card, _) = up();
    let mut first = 0;
    for round in 0..3 {
        order(start()).unwrap();
        for i in 0..ap::MOST_GUESTS as u8 {
            order(Order::Station(asked([2, 0, 0, 0, 0, i]))).unwrap();
        }
        assert!(order(Order::Station(asked([2, 0, 0, 0, 0, 99]))).is_err(), "one too many");
        assert_eq!((guests().len(), card.queues()), (12, 26));
        // one that signs in again keeps its place and takes no second one
        order(Order::Station(asked([2, 0, 0, 0, 0, 5]))).unwrap();
        assert_eq!((guests().len(), card.queues()), (12, 26));
        if round == 0 {
            first = card.pages();
        }
        order(Order::Stop).unwrap();
        assert_eq!((card.queues(), card.pages(), card.wrong()), (0, first, 0), "round {round}");
    }
    crate::lauf::retire();
}

#[test]
fn a_crash_ends_the_network_and_says_so() {
    let (_one, card, me) = up();
    with_guest(&card, PHONE);
    events();
    card.crash();
    dev::poll();
    let f = Order::Frame { frame: vec![0; 40] };
    assert!(order(f).is_err());
    assert!(dev::with(|w| w.send_eth(&eth(PHONE, me, 0x800), true)).unwrap().is_err());
    // the card starts again: its user hears that the network is gone
    let (log, t) = boot::start(&sim::ucode(), None);
    dev::install(t.ok_or(log).unwrap()).unwrap();
    assert_eq!(events(), [Event::Disconnected { reason: 1, by_ap: false }]);
    assert!(!dev::with(|w| w.hosting.on()).unwrap());
    crate::lauf::retire();
}
