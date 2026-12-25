//! nl80211 of the kernel (`genl/wish.rs`, `genl/host.rs`) against a card that takes everything:
//! power saving, the switch for the rules of the country, and which channels it then names and
//! lets a network begin on.

use crate::drivers::wlan::{self, Card, CARD};
use crate::netlink;
use crate::{genl, rtnl};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};
use std::vec::Vec;
use ultar_iwl::regulatory::{Channel, Rules};

const NL80211: u16 = 28;
const GET_WIPHY: u8 = 1;
const GET_INTERFACE: u8 = 5;
const SET_INTERFACE: u8 = 6;
const START_AP: u8 = 15;
const SET_POWER_SAVE: u8 = 61;
const GET_POWER_SAVE: u8 = 62;
const VENDOR: u8 = 103;
const EPERM: i32 = -1;
const ENODEV: i32 = -19;
const EINVAL: i32 = -22;
const EOPNOTSUPP: i32 = -95;

static ONE: Mutex<()> = Mutex::new(());

/// A card `wlan0` in a country.
fn world(country: Option<Rules>) -> MutexGuard<'static, ()> {
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mac = [2, 0, 0, 0, 0, 7];
    let card = netlink::Card {
        name: "wlan0".into(),
        mac,
        link: None,
    };
    let wlan = Card {
        present: true,
        failing: false,
        mac,
        results: Vec::new(),
        events: Default::default(),
        link: None,
        wish: Default::default(),
        country,
    };
    netlink::reset(vec![(card, None)], Some(wlan), true);
    one
}

fn attr(typ: u16, data: &[u8]) -> Vec<u8> {
    let mut a = [
        &(4 + data.len() as u16).to_le_bytes()[..],
        &typ.to_le_bytes(),
        data,
    ]
    .concat();
    a.resize(a.len().next_multiple_of(4), 0);
    a
}

fn word(typ: u16, v: u32) -> Vec<u8> {
    attr(typ, &v.to_le_bytes())
}

/// Asks and reads what came: the bodies behind the generic header, and the result (0: done).
fn ask(command: u8, attrs: &[Vec<u8>]) -> (Vec<Vec<u8>>, i32) {
    let fd = rtnl::socket(3 | 0x80000, 16);
    let body = [&[command, 1, 0, 0][..], &attrs.concat()].concat();
    let mut m = (16 + body.len() as u32).to_le_bytes().to_vec();
    m.extend_from_slice(&NL80211.to_le_bytes());
    m.extend_from_slice(&[5, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    m.extend_from_slice(&body);
    let q = rtnl::route_fd(fd as u64).unwrap();
    assert_eq!(rtnl::request(&q, &m), m.len() as i64);
    genl::poll();
    let all: Vec<u8> = netlink::queue(fd as u64)
        .unwrap()
        .packets
        .lock()
        .drain(..)
        .flatten()
        .collect();
    netlink::close(fd as u64);
    let (mut parts, mut result, mut d) = (Vec::new(), i32::MIN, &all[..]);
    while d.len() >= 16 {
        let len = u32::from_le_bytes(d[..4].try_into().unwrap()) as usize;
        match d[4] {
            2 => result = i32::from_le_bytes(d[16..20].try_into().unwrap()),
            3 => result = 0,
            _ => parts.push(d[20..len].to_vec()),
        }
        d = &d[len.next_multiple_of(4).min(d.len())..];
    }
    (parts, result)
}

fn attrs(mut d: &[u8]) -> BTreeMap<u16, Vec<u8>> {
    let mut out = BTreeMap::new();
    while d.len() >= 4 {
        let len = usize::from(u16::from_le_bytes([d[0], d[1]]));
        out.insert(u16::from_le_bytes([d[2], d[3]]), d[4..len].to_vec());
        d = &d[len.next_multiple_of(4).min(d.len())..];
    }
    out
}

/// The channels the card names: frequency and what is said of it (NO_IR 3, RADAR 5, no 40 MHz
/// below 9 or above 10, no 80 MHz 11, indoor 14).
fn channels() -> BTreeMap<u32, Vec<u16>> {
    let (parts, result) = ask(GET_WIPHY, &[]);
    assert_eq!((parts.len(), result), (1, 0));
    let bands = attrs(&attrs(&parts[0])[&22]);
    let mut out = BTreeMap::new();
    for freqs in bands.values().map(|b| attrs(&attrs(b)[&1])) {
        for f in freqs.values().map(|f| attrs(f)) {
            let mhz = u32::from_le_bytes(f[&1][..4].try_into().unwrap());
            out.insert(mhz, f.keys().copied().filter(|k| *k != 1).collect());
        }
    }
    out
}

/// 1–13 and 36–48 free (inside), 52 with radar, 149 heard only.
fn germany() -> Rules {
    let c = |number: u8| Channel {
        number,
        speaks: number < 52,
        radar: number == 52,
        indoor: (36..=52).contains(&number),
        wide: true,
        wider: (36..=48).contains(&number),
    };
    let all = (1..=13).chain([36, 40, 44, 48, 52, 149]);
    Rules {
        country: *b"DE",
        source: 5,
        channels: all.map(c).collect(),
    }
}

const COUNTRY_ON: [&[u8]; 3] = [&0x02_554c_u32.to_le_bytes(), &1u32.to_le_bytes(), &[1]];

fn vendor(parts: [&[u8]; 3]) -> i32 {
    let [id, command, data] = parts;
    ask(VENDOR, &[attr(195, id), attr(196, command), attr(197, data)]).1
}

#[test]
fn power_saving_is_switched_and_told() {
    let _one = world(None);
    let state = || {
        let (parts, result) = ask(GET_POWER_SAVE, &[]);
        assert_eq!((parts.len(), result), (1, 0));
        attrs(&parts[0])[&93].clone()
    };
    assert_eq!(state(), [0, 0, 0, 0]);
    assert_eq!(ask(SET_POWER_SAVE, &[word(93, 1)]).1, 0);
    assert_eq!(state(), [1, 0, 0, 0]);
    // the two wishes do not disturb each other
    assert_eq!(vendor(COUNTRY_ON), 0);
    let w = wlan::wished();
    assert!(w.save_power && w.country);
    assert_eq!(ask(SET_POWER_SAVE, &[word(93, 0)]).1, 0);
    assert!(!wlan::wished().save_power && wlan::wished().country);
    // no state, or one nobody knows
    assert_eq!(ask(SET_POWER_SAVE, &[]).1, EINVAL);
    assert_eq!(ask(SET_POWER_SAVE, &[word(93, 2)]).1, EINVAL);
    CARD.lock().failing = true;
    assert_eq!(ask(SET_POWER_SAVE, &[word(93, 1)]).1, -5);
}

#[test]
fn the_country_counts_only_when_switched_on() {
    let _one = world(Some(germany()));
    let before = channels();
    assert_eq!(before.len(), 38);
    // 1 to 11 free, everything else only heard; radar where it may be anywhere
    assert_eq!((&before[&2462], &before[&2467]), (&vec![], &vec![3]));
    assert_eq!((&before[&5180], &before[&5260]), (&vec![3], &vec![3, 5]));

    assert_eq!(vendor(COUNTRY_ON), 0);
    let now = channels();
    assert_eq!(now.len(), 13 + 6, "what the country forbids is not there");
    // 12 is free; above it there is no second half, and 80 MHz do not exist at 2.4 GHz
    assert_eq!(now[&2467], [10, 11]);
    assert_eq!((&now[&5180], &now[&5200]), (&vec![9, 14], &vec![10, 14]));
    assert_eq!(now[&5260], [3, 5, 9, 10, 11, 14]); // 52 alone: no second half
    assert_eq!(now[&5745], [3, 9, 10, 11]); // 149 is only heard

    let off = [COUNTRY_ON[0], COUNTRY_ON[1], &[0]];
    assert_eq!(vendor(off), 0);
    assert_eq!(channels(), before);
}

#[test]
fn a_vendor_command_of_somebody_else_is_refused() {
    let _one = world(Some(germany()));
    let [id, command, _] = COUNTRY_ON;
    assert_eq!(vendor([&0x001374u32.to_le_bytes(), command, &[1]]), EOPNOTSUPP);
    assert_eq!(vendor([id, &2u32.to_le_bytes(), &[1]]), EOPNOTSUPP);
    for data in [&[][..], &[2], &[1, 0]] {
        assert_eq!(vendor([id, command, data]), EINVAL, "{data:?}");
    }
    assert_eq!(ask(VENDOR, &[]).1, EOPNOTSUPP);
    assert_eq!(wlan::wished(), Default::default());
}

#[test]
fn only_who_manages_the_network_commands_the_card() {
    use crate::isolation::calls::HOLDS;
    use std::sync::atomic::Ordering::Relaxed;
    let _one = world(None);
    CARD.lock().link = Some(([2, 0, 0, 0, 0, 9], 36, -50));
    HOLDS.store(false, Relaxed);
    // which card there is may everybody know, as on Linux
    let (cards, result) = ask(GET_INTERFACE, &[]);
    assert_eq!((cards.len(), result), (1, 0));
    // everything else is refused, the networks around and the access point in use too
    for command in (0..=255).filter(|c| *c != GET_INTERFACE) {
        assert_eq!(ask(command, &[word(93, 1)]), (vec![], EPERM), "command {command}");
    }
    assert_eq!(wlan::wished(), Default::default());
    assert!(CARD.lock().link.is_some(), "still connected");
    HOLDS.store(true, Relaxed);
    assert_eq!(ask(SET_POWER_SAVE, &[word(93, 1)]).1, 0);
}

#[test]
fn only_who_manages_the_network_hears_the_card() {
    use crate::isolation::calls::HOLDS;
    use std::sync::atomic::Ordering::Relaxed;
    let _one = world(None);
    let join = || {
        let fd = rtnl::socket(3 | 0x80000, 16) as u64;
        netlink::set_memory(&genl::GRP_MLME.to_le_bytes());
        (fd, rtnl::setsockopt(fd, 270, 1, 0x1000, 4))
    };
    HOLDS.store(false, Relaxed);
    let (stranger, refused) = join();
    HOLDS.store(true, Relaxed);
    let (service, joined) = join();
    assert_eq!((refused, joined), (Some(EPERM.into()), Some(0)));
    // the end of a link is told to the one who may hear it
    let end = wlan::Event::Disconnected { reason: 3, by_ap: true };
    CARD.lock().events.push_back(end);
    genl::poll();
    let heard = |fd| netlink::queue(fd).unwrap().packets.lock().len();
    assert_eq!((heard(stranger), heard(service)), (0, 1));
}

#[test]
fn a_cell_sees_no_card() {
    let _one = world(None);
    netlink::isolation::net::NS.store(7, std::sync::atomic::Ordering::Relaxed);
    for command in 0..=255 {
        assert_eq!(ask(command, &[]), (vec![], ENODEV), "command {command}");
    }
}

/// A program that makes the card an access point on `mhz` and ends.
fn start(mhz: u32) -> i32 {
    assert_eq!(ask(SET_INTERFACE, &[word(5, 3)]).1, 0);
    let beacon = [attr(14, &[0x80; 60]), attr(15, &[48, 2, 1, 0])].concat();
    ask(START_AP, &[word(38, mhz), word(12, 100), word(13, 2), beacon]).1
}

#[test]
fn a_network_begins_only_where_it_may() {
    let _one = world(Some(germany()));
    // nobody asks for the country: 1 to 11
    assert_eq!([2412, 2462, 2467, 5180, 5260].map(start), [0, 0, EINVAL, EINVAL, EINVAL]);
    assert_eq!(vendor(COUNTRY_ON), 0);
    assert_eq!([2412, 2467, 5180, 5260, 5745, 5500].map(start), [0, 0, 0, EINVAL, EINVAL, EINVAL]);
}

#[test]
fn a_network_ends_with_the_program_that_began_it() {
    let _one = world(None);
    CARD.lock().link = Some(([2, 0, 0, 0, 0, 9], 1, -50));
    assert_eq!(start(2412), 0);
    // it has closed its socket, and no other program has one
    genl::poll();
    assert_eq!(CARD.lock().link, None, "the guest is gone");
    // the card is a station again
    let beacon = [attr(14, &[0x80; 60]), attr(15, &[48, 2, 1, 0])].concat();
    let again = ask(START_AP, &[word(38, 2412), word(12, 100), word(13, 2), beacon]);
    assert_eq!(again.1, -95);
}
