//! The access point's commands. There is no trace of the card as one: each is held against the
//! traced command of the same card as a station, and what differs is named; the beacon against the
//! layout of the Linux driver's header.

use crate::ap::{self, Guest, Key, Place};
use crate::cmd::{self, KeyKind};
use crate::{frame, get16, get32, ht, vht, Band};

const OWN: [u8; 6] = [0x20, 0xbd, 0x1d, 0xc7, 0xf1, 0x87];
const PHONE: [u8; 6] = [0x02, 0x11, 0x22, 0x33, 0x44, 0x55];

/// Where `a` and `b` differ, as whole words: offset, value in `a`, value in `b`.
fn differ(a: &[u8], b: &[u8]) -> Vec<(usize, u32, u32)> {
    assert_eq!(a.len(), b.len());
    let word = |i: usize| (i, get32(a, i), get32(b, i));
    (0..a.len()).step_by(4).map(word).filter(|w| w.1 != w.2).collect()
}

fn elements(channel: u8, op1: u8, vht_op: Option<[u8; 5]>) -> Vec<u8> {
    let mut e = ht::capabilities(true);
    let mut op = [0u8; 24];
    (op[0], op[1], op[2], op[3]) = (ht::EID_HT_OP, 22, channel, op1);
    e.extend_from_slice(&op);
    if let Some(o) = vht_op {
        e.extend_from_slice(&vht::capabilities());
        e.extend_from_slice(&[vht::EID_VHT_OP, 5]);
        e.extend_from_slice(&o);
    }
    e
}

#[test]
fn the_mac_is_that_of_a_station_but_for_its_kind_and_what_it_hears() {
    let hears = cmd::FILTER_ACCEPT_GRP | cmd::FILTER_ACCEPT_BEACON;
    let station = cmd::mac_config(cmd::ADD, OWN, hears, None);
    let ap = ap::mac_config(cmd::ADD, OWN, false);
    // the kind: 5 a station, 8 an access point; probe requests instead of what a station hears
    assert_eq!(differ(&station, &ap), [(8, 5, 8), (20, 0b1100, 0b10_0000)]);
    // with a guest, the beacons of other networks, too
    let with = ap::mac_config(cmd::MODIFY, OWN, true);
    assert_eq!((get32(&with, 4), get32(&with, 20)), (cmd::MODIFY, 0b10_1000));
}

#[test]
fn the_link_says_what_everybody_must_know() {
    let l = ap::link(OWN, 100, 2, Band::B24);
    let b = cmd::link_config(cmd::MODIFY, &l);
    // everything but whether it sends
    assert_eq!((get32(&b, 24), get32(&b, 28)), (0b101_1110, 0));
    assert_eq!((get32(&b, 36), get32(&b, 40)), (0x0f, 0x15));
    assert_eq!((get32(&b, 136), get32(&b, 140)), (100, 200));
    // best effort: 15, 63, 3 (a guest's is 15, 1023, 3 and so a little later)
    assert_eq!((get16(&b, 68), get16(&b, 70), b[72]), (15, 63, 3));
    assert_eq!(ap::link(OWN, 100, 2, Band::B5).cck_rates, 0);
}

#[test]
fn the_beacon_carries_a_map_the_firmware_fills() {
    let (head, tail) = ([0x80u8; 60], [0xddu8; 33]);
    let b = ap::beacon(&head, &tail, 2, Band::B24);
    assert_eq!(b.len(), 32 + 60 + 6 + 33);
    // length of the beacon, 1 Mbit/s of 802.11b, link 0, where the map stands
    assert_eq!((get16(&b, 0), get16(&b, 2)), (99, 0x20));
    assert_eq!((get32(&b, 12), get32(&b, 16)), (0, 60));
    // no channel switch, no broadcast sleep times
    assert_eq!((get32(&b, 4), get32(&b, 20), get32(&b, 24), get32(&b, 28)), (0, 0, 0, 0));
    assert_eq!(b[32..92], head);
    assert_eq!(b[92..98], [5, 4, 0, 2, 0, 0]);
    assert_eq!(b[98..], tail);
    // at 5 GHz 6 Mbit/s
    assert_eq!(get16(&ap::beacon(&head, &tail, 2, Band::B5), 2), 0);
    assert_eq!((ap::lowest_rate(Band::B24), ap::lowest_rate(Band::B5)), (0x4000, 0x4100));
}

#[test]
fn the_own_stations_and_the_guests() {
    let peer = cmd::sta_config(PHONE, true, None);
    let group = ap::own_station(ap::GROUP_ID);
    assert_eq!((get32(&group, 0), get32(&group, 24), get32(&group, 36)), (1, 2, 0));
    assert_eq!((&group[8..14], &group[16..22]), (&[3, 0, 0, 0, 0, 0][..], &[3, 0, 0, 0, 0, 0][..]));
    let frames = ap::own_station(ap::FRAMES_ID);
    assert_eq!((get32(&frames, 0), get32(&frames, 24), get32(&frames, 36)), (2, 1, 1));
    assert_eq!(frames[8..14], [0xff; 6]);

    let at = Place { channel: 6, secondary: 0, centre: 0 };
    let mut g = Guest::new(PHONE, 1, at, &frame::RATES_24[2..]);
    let as_guest = g.station(3, false);
    // number and association id are all that differs from an access point as the peer
    assert_eq!(differ(&peer, &as_guest), [(0, 0, 3), (28, 0, 1)]);
    // open and without protected frames
    assert_eq!(differ(&as_guest, &g.station(3, true)), [(36, 1, 0)]);
    g.protects = true;
    assert_eq!(differ(&as_guest, &g.station(3, true)), []);
    g.qos = true;
    assert_eq!(differ(&as_guest, &g.station(3, true)), [(64, 0, 128)]);
    assert_eq!(ap::station_remove(3), [3, 0, 0, 0]);
    assert_eq!((get32(&ap::flush(3), 0), get16(&ap::flush(3), 4)), (3, 0xffff));
}

#[test]
fn a_guest_gets_the_rates_it_knows() {
    let at = Place { channel: 36, secondary: 1, centre: 42 };
    assert_eq!(ap::plain_rates(&[0x82, 0x84, 0x8b, 0x96]), 0x0f);
    assert_eq!(ap::plain_rates(&frame::RATES_5[2..]), 0x0ff0);
    // rates of the other band do not count; one that names none is not cut off
    assert_eq!(Guest::new(PHONE, 1, at, &[0x82, 0x0c]).rates, 0x10);
    assert_eq!(Guest::new(PHONE, 1, at, &[0x82]).rates, 0x0ff0);

    let ht_body: [u8; 26] = ht::capabilities(true)[2..].try_into().unwrap();
    let vht_body: [u8; 12] = vht::capabilities()[2..].try_into().unwrap();
    let mut g = Guest::new(PHONE, 1, at, &frame::RATES_5[2..]);
    g.speeds(at, Some(&ht_body), Some(&vht_body));
    assert_eq!((g.ht, g.vht), (None, None), "without WMM the plain rates only");
    assert_eq!(get32(&g.rate_control(4), 0), 1 << 4);
    g.qos = true;
    g.speeds(at, Some(&ht_body), Some(&vht_body));
    let t = g.rate_control(4);
    // station 4, 80 MHz, 802.11ac, both antennas, MCS 0-9 with one and with two streams
    assert_eq!((get32(&t, 0), t[8], t[9], t[10]), (1 << 4, 2, 2, 3));
    assert_eq!((get32(&t, 16), get32(&t, 28)), (0x3ff, 0x3ff));
    // the same guest at 2.4 GHz: 802.11n, 20 MHz
    let low = Place { channel: 6, secondary: 0, centre: 0 };
    let mut g = Guest::new(PHONE, 1, low, &frame::RATES_24[2..]);
    g.qos = true;
    g.speeds(low, Some(&ht_body), Some(&vht_body));
    let t = g.rate_control(4);
    assert_eq!((t[8], t[9], get32(&t, 16), get32(&t, 28)), (0, 1, 0xff, 0xff));
    assert!(g.vht.is_none());
}

#[test]
fn where_the_channel_lies() {
    let how = |p: Place| (p.secondary, p.centre, p.phy());
    let read = |channel, tail: &[u8]| Place::read(channel, tail).map(how);
    assert_eq!(read(6, &[]), Some((0, 0, (0, 0))));
    assert_eq!(read(6, &elements(6, 0, None)), Some((0, 0, (0, 0))));
    assert_eq!(read(36, &elements(36, 5, None)), Some((1, 0, (1, 0))));
    assert_eq!(read(40, &elements(40, 7, None)), Some((-1, 0, (1, 4))));
    // 80 MHz around 42: channel 36 is the second below the centre, 44 the first above
    assert_eq!(read(36, &elements(36, 5, Some([1, 42, 0, 0, 0]))), Some((1, 42, (2, 1))));
    assert_eq!(read(44, &elements(44, 5, Some([1, 42, 0, 0, 0]))), Some((1, 42, (2, 4))));
    // a beacon that names another channel than the one it goes out on
    assert_eq!(read(44, &elements(36, 5, None)), None);
}

#[test]
fn keys_go_to_the_station_they_are_for() {
    let key: [u8; 16] = core::array::from_fn(|i| 0x10 + i as u8);
    let as_station = cmd::sec_key_add(0, KeyKind::Pairwise { mfp: true }, &key, 0);
    let guest = Key::Guest { id: 5, mfp: true };
    assert_eq!(differ(&as_station, &guest.add(&key)), [(4, 1, 1 << 5)]);
    // the key for all: for the group station, and to send with (a station only receives with it)
    let as_station = cmd::sec_key_add(1, KeyKind::Group, &key, 0);
    assert_eq!(differ(&as_station, &Key::Group(1).add(&key)), [(4, 1, 1 << 1), (12, 0x4a, 0x42)]);
    let as_station = cmd::sec_key_add(4, KeyKind::Igtk, &key, 0);
    assert_eq!(differ(&as_station, &Key::Frames(4).add(&key)), [(4, 1, 1 << 2), (12, 0x6a, 0x62)]);
    let gone = guest.remove();
    assert_eq!((get32(&gone, 0), get32(&gone, 4), get32(&gone, 12)), (3, 1 << 5, 0x22));
    assert!(gone[16..].iter().all(|b| *b == 0));
}

#[test]
fn which_management_frames_count_only_under_a_key() {
    let action = |category| [&[0xd0u8, 0][..], &[0; 22], &[category, 0]].concat();
    assert!(ap::robust(&frame::deauth(PHONE, OWN, 1, 3, false)));
    // block acknowledgement, "is it you?"; not: public, high throughput, vendor specific
    assert!(ap::robust(&action(3)) && ap::robust(&action(8)));
    assert!(!ap::robust(&action(4)) && !ap::robust(&action(7)) && !ap::robust(&action(127)));
    assert!(!ap::robust(&frame::auth_open(PHONE, OWN, 1)) && !ap::robust(&[0xd0, 0]));
}

#[test]
fn data_between_a_guest_and_ethernet() {
    let eth = [&PHONE[..], &OWN, &[0x08, 0x00], b"hello"].concat();
    let (h, b) = ap::to_guest(&eth, OWN, true, true, 7).unwrap();
    assert_eq!((get16(&h, 0), h.len(), get16(&h, 22)), (0x4288, 26, 7 << 4));
    assert_eq!((&h[4..10], &h[10..16], &h[16..22]), (&PHONE[..], &OWN[..], &OWN[..]));
    // a station takes exactly this back out
    assert_eq!(frame::from_80211(&h, &b, false).as_deref(), Some(&eth[..]));
    let (h, _) = ap::to_guest(&eth, OWN, false, false, 7).unwrap();
    assert_eq!((get16(&h, 0), h.len()), (0x0208, 24));
    assert!(ap::to_guest(&eth[..12], OWN, true, true, 7).is_none());

    // what a station sends comes out as it went in
    let out = [&OWN[..], &PHONE, &[0x08, 0x06], b"who has"].concat();
    let (h, b) = frame::to_80211(&out, OWN, true, 9).unwrap();
    assert_eq!(ap::from_guest(&h, &b, false).as_deref(), Some(&out[..]));
    let with = |at: usize, bits: u8| {
        let mut h = h.clone();
        h[at] |= bits;
        h
    };
    // from the distribution system, without content, a bundle nobody took apart
    assert!(ap::from_guest(&with(1, 2), &b, false).is_none());
    assert!(ap::from_guest(&with(0, 0x40), &b, false).is_none());
    assert!(ap::from_guest(&with(24, 0x80), &b, false).is_none());
    assert!(ap::from_guest(&with(24, 0x80), &b, true).is_some());
    assert!(ap::from_guest(&h, &b[..7], false).is_none());
    assert!(ap::from_guest(&h[..20], &b, false).is_none());
}
