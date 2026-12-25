//! What the cards are told: each of them, a new one too, and only when something changed.

use super::*;
use crate::wifi::cards::tests::{wlan, Desk, PASS};
use crate::wifi::Command;
use ultar_bus::messages::net::JoinOutcome;

fn told(d: &Desk, card: usize) -> Vec<(&'static str, bool)> {
    std::mem::take(&mut d.airs[card].lock().unwrap().told)
}

fn flag(on: bool) -> SettingValue {
    SettingValue::Flag(on)
}

#[test]
fn only_a_changed_switch_reaches_the_cards() {
    let mut c = Care::default();
    assert!(c.on_setting(POWER, &flag(false)), "read at the start");
    assert!(!c.on_setting(POWER, &flag(false)));
    assert!(c.on_setting(POWER, &flag(true)));
    assert!(c.on_setting(COUNTRY, &flag(true)));
    let both = Care {
        save_power: Some(true),
        country: Some(true),
    };
    assert_eq!(c, both);
    // another setting, or something that is no switch
    assert!(!c.on_setting("developer.wifi_roaming", &flag(false)));
    assert!(!c.on_setting(POWER, &SettingValue::Text("on".into())));
    assert_eq!(c, both);
}

#[test]
fn every_card_is_told_and_one_that_comes_later_too() {
    let mut d = Desk::new("care", 2);
    assert_eq!(d.join("home", Some(PASS)), JoinOutcome::Connected);
    assert_eq!((told(&d, 0), told(&d, 1)), (vec![], vec![]));
    let care = Care {
        save_power: Some(true),
        country: Some(false),
    };
    d.cards.command(Command::Care(care), d.now);
    let want = [("save power", true), ("country", false)];
    assert_eq!((&told(&d, 0)[..], &told(&d, 1)[..]), (&want[..], &want[..]));
    // that the kernel knows nothing of the country does not touch the connection
    d.run(5_000);
    assert_eq!(d.connected(), ["wlan0: home"]);

    // the second is pulled out and comes back: it hears it again, the first does not
    let gone = d.there.lock().unwrap().pop();
    d.cards.command(Command::Cards, d.now);
    d.there.lock().unwrap().push(wlan(1));
    assert_eq!(gone, Some(wlan(1)));
    d.cards.command(Command::Cards, d.now);
    assert_eq!((told(&d, 0), &told(&d, 1)[..]), (vec![], &want[..]));
}

#[test]
fn a_setting_not_heard_of_yet_is_not_guessed() {
    let mut d = Desk::new("care-unknown", 1);
    let care = Care {
        save_power: None,
        country: Some(true),
    };
    d.cards.command(Command::Care(care), d.now);
    assert_eq!(told(&d, 0), [("country", true)]);
    // the only card goes and comes back
    let card = d.there.lock().unwrap().pop().unwrap();
    d.cards.command(Command::Cards, d.now);
    assert_eq!(told(&d, 0), []);
    d.there.lock().unwrap().push(card);
    d.cards.command(Command::Cards, d.now);
    assert_eq!(told(&d, 0), [("country", true)]);
}
