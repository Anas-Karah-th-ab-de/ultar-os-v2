//! One of two cards lent to the hotspot: the played cards of `cards_tests`, the access point of
//! `host_tests`.

use super::*;
use crate::wifi::cards::tests::{wlan, Desk, PASS};
use crate::wifi::host::tests::{Air, Tower};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{HotspotBand, JoinOutcome};
use ultar_hal_netlink::nl80211::WifiEvent;

fn plan(card: &str) -> Option<Plan> {
    Some(Plan {
        interface: card.into(),
        ssid: "Ultar".into(),
        password: Secret::new("abcd-efgh-ijkl".into()),
        band: HotspotBand::Auto,
    })
}

/// Two cards in a network each, and a driver for a third thing.
fn desk(tag: &str) -> (Desk, Air) {
    let (mut d, air) = (Desk::new(tag, 2), Air::default());
    let mast = air.clone();
    d.cards.own.maker = Some(Box::new(move || Some(Box::new(Tower(mast.clone())) as _)));
    assert_eq!(d.join("home", Some(PASS)), JoinOutcome::Connected);
    assert_eq!(d.join("cafe", None), JoinOutcome::Connected);
    d.run(1_000);
    (d, air)
}

/// The order, and whether a network came of it.
fn became(d: &Desk) -> Option<(u64, Result<(), NoHost>)> {
    d.cards.hosting().map(|h| (h.order, h.channel.map(drop)))
}

fn on_air(air: &Air) -> bool {
    air.lock().unwrap().hosting
}

#[test]
fn a_card_lent_to_the_hotspot_is_no_station_until_it_is_back() {
    let (mut d, air) = desk("lent");
    assert_eq!(became(&d), None);
    d.cards.command(Command::Host(1, plan("wlan0")), d.now);
    assert_eq!((became(&d), on_air(&air)), (Some((1, Ok(()))), true));
    // the kernel lists it no more among the stations; it is not looked for, and not lost
    d.there.lock().unwrap().remove(0);
    d.cards.command(Command::Cards, d.now);
    d.run(400_000);
    assert_eq!(d.connected(), ["wlan1: cafe"]);
    // another name: the next network, on the same card
    d.cards.command(Command::Host(2, plan("wlan0")), d.now);
    assert_eq!((became(&d), on_air(&air)), (Some((2, Ok(()))), true));
    d.there.lock().unwrap().insert(0, wlan(0));
    d.cards.command(Command::Host(3, None), d.now);
    assert_eq!((became(&d), on_air(&air)), (None, false));
    d.run(5_000);
    assert_eq!(d.connected(), ["wlan0: home", "wlan1: cafe"]);
}

#[test]
fn a_card_whose_network_did_not_come_or_ended_is_a_station_again() {
    let (mut d, air) = desk("ended");
    let there = |d: &Desk| d.connected().len();
    air.lock().unwrap().unable = true;
    d.cards.command(Command::Host(1, plan("wlan1")), d.now);
    assert_eq!(became(&d), Some((1, Err(NoHost::Unable))));
    d.run(5_000);
    assert_eq!(there(&d), 2);
    air.lock().unwrap().unable = false;
    d.cards.command(Command::Host(2, plan("wlan1")), d.now);
    assert_eq!(there(&d), 1);
    // the firmware started again
    let ended = WifiEvent::Disconnected {
        ifindex: 7,
        reason: 3,
    };
    air.lock().unwrap().tower.push_back(ended);
    d.run(5_000);
    assert_eq!((became(&d), there(&d)), (Some((2, Err(NoHost::Ended))), 2));
    // airplane mode ends everything; afterwards the stations are back, the hotspot is asked for
    d.cards.command(Command::Host(3, plan("wlan1")), d.now);
    d.cards.command(Command::Radio(false), d.now);
    d.run(1_000);
    assert_eq!((became(&d), there(&d)), (Some((3, Err(NoHost::Ended))), 0));
    assert!(!on_air(&air));
    d.cards.command(Command::Radio(true), d.now);
    d.run(5_000);
    assert_eq!(there(&d), 2);
    // the end of the service
    d.cards.command(Command::Host(4, plan("wlan1")), d.now);
    d.cards.end();
    assert!(!on_air(&air));
}
