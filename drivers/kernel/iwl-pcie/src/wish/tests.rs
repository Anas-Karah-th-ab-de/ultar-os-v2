//! Saving power and the rules of the country against the model of the card: what goes to the
//! firmware, in which order, and that nothing does while nobody asks. The answer about the country
//! is put together from the published layout (`ultar_iwl::regulatory`), not recorded.

use super::*;
use crate::dev::{self, Wlan};
use crate::host::{self, Order};
use crate::sim::{self, Bad, Card};
use crate::boot;
use std::sync::MutexGuard;
use std::vec;
use ultar_iwl::frame::Bss;
use ultar_iwl::Mac;

const AP: Mac = [0x02, 0xaa, 0, 0, 0, 1];
const VALID: u32 = 1;
const ACTIVE: u32 = 1 << 3;
const RADAR: u32 = 1 << 4;
const W40: u32 = 3 << 8;
const W80: u32 = 7 << 8;

const BOTH: Wish = Wish { save_power: true, country: true };
const SAVE: Wish = Wish { save_power: true, country: false };
const COUNTRY: Wish = Wish { save_power: false, country: true };
const NONE: Wish = Wish { save_power: false, country: false };

/// A card that runs in `country`, before it says anything else.
fn up(country: Vec<u8>) -> (MutexGuard<'static, ()>, Card) {
    let one = sim::alone();
    let card = sim::card(Bad::Nothing);
    card.is_in(country);
    start();
    card.commands();
    (one, card)
}

fn start() {
    let (log, t) = boot::start(&sim::ucode(), None);
    dev::install(t.ok_or(log).unwrap()).unwrap();
}

fn on<R>(f: impl FnOnce(&mut Wlan) -> R) -> R {
    dev::with(f).unwrap()
}

/// The firmware's answer: 51 channels, each with its word.
fn rules(country: &[u8; 2], word: impl Fn(u8) -> u32) -> Vec<u8> {
    let channels = (1..=14).chain((36..=64).step_by(4)).chain((68..=96).step_by(4)).chain((100..=144).step_by(4));
    let all: Vec<u8> = channels.chain((149..=181).step_by(4)).collect();
    let head = [&[0u8; 4][..], &[country[1], country[0], 0, 0], &[0; 8], &[1, 0, 0, 0], &[all.len() as u8, 0, 0, 0]].concat();
    [head, all.into_iter().flat_map(|c| word(c).to_le_bytes()).collect()].concat()
}

/// 1–13 and 36–48 free, 52–144 with radar, nothing above.
fn europe(c: u8) -> u32 {
    match c {
        1..=13 => VALID | ACTIVE | W40,
        36..=48 => VALID | ACTIVE | W80,
        52..=64 | 100..=144 => VALID | RADAR | W80,
        _ => 0,
    }
}

/// An access point on channel 36, 80 MHz wide.
fn wide() -> Bss {
    let mut ies = vec![0, 4, b'n', b'e', b't', b'z', 1, 4, 0x8c, 0x98, 0xb0, 0x6c];
    ies.extend_from_slice(&[0xdd, 24, 0, 0x50, 0xf2, 2, 1, 1, 0, 0]);
    ies.extend_from_slice(&[3, 0xa4, 0, 0, 0x27, 0xa4, 0, 0, 0x42, 0x43, 0x5e, 0, 0x62, 0x32, 0x2f, 0]);
    ies.extend(ultar_iwl::ht::capabilities(true));
    ies.extend_from_slice(&[61, 22, 36, 5]);
    ies.extend_from_slice(&[0; 20]);
    ies.extend(ultar_iwl::vht::capabilities());
    ies.extend_from_slice(&[192, 5, 1, 42, 0, 0xfa, 0xff]);
    ies.extend_from_slice(&[5, 4, 0, 1, 0, 0]);
    Bss { bssid: AP, channel: 36, capability: 1, beacon_interval: 100, ies, signal_dbm: -50 }
}

/// The access point is near and was found.
fn near(card: &Card) {
    let bss = wide();
    card.near(AP, &bss.ies);
    on(|w| w.seen.list = vec![bss]);
}

/// The payloads of one command among those sent since the last look.
fn of(card: &Card, id: cmd::Id) -> Vec<Vec<u8>> {
    card.commands().into_iter().filter(|c| (c.0 .0, c.0 .1) == id).map(|c| c.1).collect()
}

/// `true`: the command lets the station doze. (The model's firmware names no version.)
fn dozes(c: &[u8]) -> bool {
    assert_eq!((c.len(), &c[6..8]), (40, &[25, 0][..]));
    match (&c[4..6], &c[8..16]) {
        ([0, 0], [0, 0, 0, 0, 0, 0, 0, 0]) => false,
        ([3, 0], [0xa0, 0x86, 1, 0, 0xa0, 0x86, 1, 0]) => true,
        other => panic!("{other:?}"),
    }
}

fn power(card: &Card) -> Vec<bool> {
    of(card, power::MAC_POWER).iter().map(|c| dozes(c)).collect()
}

#[test]
fn a_station_dozes_only_when_wished_and_only_behind_an_open_port() {
    let (_one, card) = up(Vec::new());
    near(&card);
    // nobody asks: awake, as always
    dev::connect(AP, b"netz", None).unwrap();
    assert_eq!(power(&card), [false]);
    // on a running connection the wish counts at once, and only when it changes
    on(|w| w.wish(SAVE)).unwrap();
    on(|w| w.wish(SAVE)).unwrap();
    assert_eq!(power(&card), [true]);
    on(|w| w.wish(NONE)).unwrap();
    assert_eq!(power(&card), [false]);
    on(|w| w.wish(SAVE)).unwrap();
    card.commands();

    // the next connection: awake through the sign-in, dozing from the open port on
    dev::connect(AP, b"netz", Some(&[48, 2, 1, 0])).unwrap();
    assert_eq!(power(&card), [false]);
    on(|w| w.wish(NONE)).unwrap();
    on(|w| w.wish(SAVE)).unwrap();
    assert_eq!(power(&card), [], "the port is closed");
    dev::authorize().unwrap();
    let ids: Vec<_> = card.commands().into_iter().map(|c| (c.0 .0, c.0 .1)).collect();
    assert_eq!(ids, [cmd::STA_CONFIG, cmd::SESSION_PROTECTION, power::MAC_POWER]);
    assert!(dev::text().contains("power: saving, keep-alive 25 s\n"));
    assert_eq!(card.wrong(), 0);
    crate::lauf::retire();
}

/// The channels of a search and whether it probes there.
fn searched(card: &Card) -> Vec<(u8, bool)> {
    dev::scan().unwrap();
    let c = of(card, cmd::SCAN_REQ);
    card.says(cmd::notif::SCAN_COMPLETE, &[0; 16]);
    dev::poll();
    let at = |i: usize| &c[0][48 + 8 * i..56 + 8 * i];
    (0..usize::from(c[0][45])).map(|i| (at(i)[4], at(i)[0] & 1 == 1)).collect()
}

#[test]
fn a_search_follows_the_country_only_when_wished() {
    let (_one, card) = up(rules(b"DE", europe));
    let everywhere: Vec<_> = ultar_iwl::SCAN_CHANNELS.iter().map(|&c| (c, !ultar_iwl::dfs(c))).collect();
    assert_eq!(searched(&card), everywhere);
    assert!(!dev::text().contains("country answer"));

    on(|w| w.wish(COUNTRY)).unwrap();
    assert_eq!(of(&card, cmd::MCC_UPDATE), [regulatory::ask(*b"ZZ", 0x10)]);
    let here = searched(&card);
    assert_eq!(here.len(), 13 + 8 + 12);
    assert!(here.iter().all(|&(c, probes)| probes == (c <= 48)));
    let t = dev::text();
    assert!(t.contains("country DE (source 1) channels 1-13 36-64 100-144 own network 1-13 36-48\n"), "{t}");
    assert!(t.contains("country answer 0000000045440000"), "{t}");

    // the firmware tells nothing this driver understands: as if nobody had asked
    card.is_in(vec![0; 32]);
    on(|w| w.wish(NONE)).unwrap();
    on(|w| w.wish(COUNTRY)).unwrap();
    assert_eq!(searched(&card), everywhere);
    assert!(dev::text().contains("country unknown"));
    crate::lauf::retire();
}

#[test]
fn what_802_11ax_would_bring_is_named_and_not_used() {
    let (_one, card) = up(Vec::new());
    let mut bss = wide();
    // HE capabilities: 80 and 160 MHz at 5 GHz, two streams with MCS 0–11 up to 80 MHz, one at
    // 160; operation: colour 5
    bss.ies.extend_from_slice(&[255, 26, 35, 0, 0, 0, 0, 0, 0, 0x0c, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    bss.ies.extend_from_slice(&[0xfa, 0xff, 0xfa, 0xff, 0xfe, 0xff, 0xfe, 0xff]);
    bss.ies.extend_from_slice(&[255, 7, 36, 0, 0, 0, 5, 0xfc, 0xff]);
    card.near(AP, &bss.ies);
    on(|w| w.seen.list = vec![bss]);
    let found = |t: &str| t.lines().any(|l| l.starts_with("bss ") && l.ends_with("\"netz\" 802.11ax 80 MHz, up to 1200 Mbit/s"));
    assert!(found(&dev::text()), "{}", dev::text());
    assert_eq!(width(&card), (2, 2), "802.11ac, 80 MHz");
    let t = dev::text();
    assert!(t.contains("mode 802.11ac 80 MHz, up to 866 Mbit/s\noffered 802.11ax 80 MHz, up to 1200 Mbit/s, not used yet\n"), "{t}");
    crate::lauf::retire();
}

/// The width of the channel after a connection, and that of the rate control (0: 20 MHz …).
fn width(card: &Card) -> (u8, u8) {
    dev::connect(AP, b"netz", None).unwrap();
    let c = card.commands();
    let last = |id: cmd::Id| c.iter().rfind(|c| (c.0 .0, c.0 .1) == id).unwrap().1.clone();
    (last(cmd::PHY_CONTEXT)[13], last(cmd::TLC_CONFIG)[8])
}

#[test]
fn a_link_is_no_wider_than_the_country_allows() {
    let narrow = |most: u32| rules(b"XX", move |c| europe(c) & (most | 0xff));
    for (wish, most, want) in [(NONE, 0x100, 2), (COUNTRY, W80, 2), (COUNTRY, W40, 1), (COUNTRY, 0x100, 0)] {
        let (_one, card) = up(narrow(most));
        on(|w| w.wish(wish)).unwrap();
        near(&card);
        assert_eq!(width(&card), (want, want), "{wish:?} {most:#x}");
        crate::lauf::retire();
    }
}

#[test]
fn another_country_is_asked_for_when_it_counts() {
    let (_one, card) = up(rules(b"DE", europe));
    let hears = |source: u8| {
        card.says(regulatory::CHANGED, &[b'S', b'U', source, 0]);
        dev::poll();
        of(&card, cmd::MCC_UPDATE)
    };
    assert_eq!(hears(5), Vec::<Vec<u8>>::new(), "nobody wants to know");
    on(|w| w.wish(COUNTRY)).unwrap();
    card.commands();
    card.is_in(rules(b"US", |c| if c == 12 { 0 } else { europe(c) }));
    assert_eq!(hears(5), [regulatory::ask(*b"US", 5)]);
    assert_eq!(on(|w| w.rules()).map(|r| (r.country, r.may_start(12))), Some((*b"US", false)));
    // connected: what other access points say does not count, what the firmware knows does
    near(&card);
    dev::connect(AP, b"netz", None).unwrap();
    card.commands();
    assert_eq!(hears(5), Vec::<Vec<u8>>::new());
    assert_eq!(hears(1), [regulatory::ask(*b"US", 1)]);
    // nonsense is no country
    card.says(regulatory::CHANGED, &[0; 4]);
    card.says(regulatory::CHANGED, &[]);
    dev::poll();
    assert_eq!(of(&card, cmd::MCC_UPDATE), Vec::<Vec<u8>>::new());
    crate::lauf::retire();
}

#[test]
fn an_own_network_ends_where_it_is_no_longer_allowed() {
    let (_one, card) = up(rules(b"DE", europe));
    on(|w| w.wish(COUNTRY)).unwrap();
    let start = |channel: u8| Order::Start { channel, interval: 100, dtim: 2, head: vec![0x80; 60], tail: vec![48, 2, 1, 0] };
    let events = || core::iter::from_fn(dev::try_next_event).collect::<Vec<_>>();
    host::order(start(36)).unwrap();
    events();
    // another country that allows the channel: it goes on
    card.is_in(rules(b"FR", europe));
    card.says(regulatory::CHANGED, &[b'R', b'F', 5, 0]);
    assert_eq!((events(), on(|w| w.hosting.on())), (vec![], true));
    // one that does not
    card.is_in(rules(b"XX", |c| if c < 36 { europe(c) } else { europe(c) & !ACTIVE }));
    card.says(regulatory::CHANGED, &[b'X', b'X', 5, 0]);
    assert_eq!(events(), [Event::Disconnected { reason: 3, by_ap: false }]);
    assert!(!on(|w| w.hosting.on()));
    assert_eq!(card.wrong(), 0);
    crate::lauf::retire();
}

#[test]
fn a_restarted_firmware_is_asked_again_and_the_wish_stays() {
    let (_one, card) = up(rules(b"DE", europe));
    on(|w| w.wish(BOTH)).unwrap();
    card.commands();
    start();
    assert_eq!(of(&card, cmd::MCC_UPDATE).len(), 1);
    assert_eq!(on(|w| (w.local.wish, w.rules().map(|r| r.country))), (BOTH, Some(*b"DE")));
    // a card that went and came back knows nothing of it: who wishes says so again
    crate::lauf::retire();
    start();
    assert_eq!(on(|w| w.local.wish), NONE);
    crate::lauf::retire();
}

#[test]
fn a_wish_is_one_byte_with_two_bits() {
    for w in [NONE, SAVE, COUNTRY, BOTH] {
        assert_eq!(Wish::from_bits(w.bits()), Some(w));
    }
    assert!((4..=255).all(|b| Wish::from_bits(b).is_none()));
    assert_eq!(ranges(&[1, 2, 3, 6, 11, 12, 13, 14, 36, 40, 48, 149]), "1-3 6 11-14 36-40 48 149");
    assert_eq!(ranges(&[]), "");
}
