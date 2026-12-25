//! The Wi-Fi cards as the service shows them (OFFEN-PLAN 8.2a): `net.wifi` is one connection – the one
//! that carries the internet, else the first that is connected –, `net.wifi_cards` all of them.

use crate::calls::WifiSide;
use crate::service::NetService;
use crate::wifi::core::Command;
use crate::wifi::Card;
use ultar_bus::messages::net::{Leave, NetReply, WifiCard, WifiCards, WifiLink, WifiPhase};
use ultar_bus::{ErrorCode, IncomingRequest};
use ultar_hal_linux::net::Interface;
use ultar_netproto::ie::Security;
use ultar_svckit::Bus;

/// The card that stands for Wi-Fi: the first of those that are furthest, `chosen` before all.
pub fn main_of<'a>(cards: &'a [Card], chosen: Option<&str>) -> Option<&'a Card> {
    let far = |c: &Card| match c.link.phase {
        WifiPhase::Connected if c.interface.as_deref() == chosen => 4,
        WifiPhase::Connected => 3,
        WifiPhase::Associating | WifiPhase::Authenticating | WifiPhase::ObtainingAddress => 2,
        WifiPhase::Scanning | WifiPhase::Disconnected => 1,
        WifiPhase::Off | WifiPhase::NoDevice => 0,
    };
    let best = cards.iter().map(far).max()?;
    cards.iter().find(|c| far(c) == best)
}

/// Every card, and what was said of them.
#[derive(Default)]
pub struct Several {
    /// As last reported.
    pub cards: Vec<Card>,
    /// As last said on the bus: all of them, and the one that stands for Wi-Fi.
    told: Option<WifiCards>,
    told_main: Option<WifiLink>,
    /// The interface that carries the internet.
    chosen: Option<String>,
    /// The kernel's wireless interfaces at the last look.
    there: Option<Vec<String>>,
    /// Interfaces of networks that are there for their own devices only: their name servers are not
    /// everybody's.
    pub local: Vec<String>,
}

impl Several {
    /// The card that stands for Wi-Fi.
    fn main(&self) -> Option<&Card> {
        main_of(&self.cards, self.chosen.as_deref())
    }
}

impl WifiSide {
    /// The card behind interface `name`; before the worker said which is which: the one there is.
    pub fn card(&self, name: &str) -> Option<&Card> {
        let named = self
            .several
            .cards
            .iter()
            .find(|c| c.interface.as_deref() == Some(name));
        named.or_else(|| self.several.cards.first().filter(|c| c.interface.is_none()))
    }

    /// The network interface `name` is in.
    pub fn network(&self, name: &str) -> Option<&str> {
        self.card(name)?.link.ssid.as_deref()
    }

    /// The network interface `name` is in asks for no password.
    pub fn open(&self, name: &str) -> bool {
        let air = self.card(name).and_then(|c| c.air.as_ref());
        air.is_some_and(|a| a.security == Security::Open)
    }

    /// The interface `net.wifi` is about.
    pub fn interface<'a>(&self, list: &'a [Interface]) -> Option<&'a Interface> {
        let main = self.several.main();
        let name = main.and_then(|c| c.interface.as_deref());
        let named = list
            .iter()
            .find(|i| i.wireless && Some(i.name.as_str()) == name);
        named.or_else(|| list.iter().find(|i| i.wireless))
    }

    /// The name servers of the cards' networks, the main one's first; not of a network that is there
    /// for its own devices only.
    pub fn dns(&self) -> Vec<String> {
        let main = self.several.main();
        let name = main.and_then(|c| c.interface.as_ref());
        let first = self
            .several
            .cards
            .iter()
            .filter(|c| c.interface.as_ref() == name);
        let rest = self
            .several
            .cards
            .iter()
            .filter(|c| c.interface.as_ref() != name);
        let local = |c: &&Card| {
            c.interface
                .as_ref()
                .is_some_and(|n| self.several.local.contains(n))
        };
        let all = first.chain(rest).filter(|c| !local(c));
        all.flat_map(|c| c.link.dns.iter().cloned()).collect()
    }

    /// The kernel's wireless interfaces: the worker looks again when one came or went.
    pub fn interfaces(&mut self, list: &[Interface]) {
        let now: Vec<String> = list
            .iter()
            .filter(|i| i.wireless)
            .map(|i| i.name.clone())
            .collect();
        if self
            .several
            .there
            .as_ref()
            .is_some_and(|before| *before != now)
        {
            self.send(Command::Cards);
        }
        self.several.there = Some(now);
    }

    /// What is to be shown of them, if it changed.
    fn shown(&mut self) -> Option<WifiCards> {
        let main = self.several.main();
        let main = main.and_then(|c| c.interface.clone());
        let one = |c: &Card| {
            Some(WifiCard {
                interface: c.interface.clone()?,
                link: c.link.clone(),
                main: c.interface == main,
            })
        };
        let now = WifiCards {
            cards: self.several.cards.iter().filter_map(one).collect(),
        };
        let news = self.several.told.as_ref() != Some(&now);
        news.then(|| {
            self.several.told = Some(now.clone());
            now
        })
    }

    /// `chosen` carries the internet from now on.
    pub fn follow(&mut self, chosen: Option<String>, bus: &Bus<'_, NetService>) {
        self.several.chosen = chosen;
        self.show(bus);
    }

    /// Says what changed.
    pub(crate) fn show(&mut self, bus: &Bus<'_, NetService>) {
        if let Some(main) = self.several.main().cloned() {
            self.air = main.air;
            // (also the first time, when it says that there is no card)
            if self.several.told_main.as_ref() != Some(&main.link) {
                bus.retain(&main.link);
                self.several.told_main = Some(main.link.clone());
            }
            self.link = main.link;
        }
        if let Some(cards) = self.shown() {
            bus.retain(&cards);
        }
    }
}

/// `net.leave`.
pub fn leave(svc: &NetService, request: IncomingRequest) {
    let Ok(l) = request.decode::<Leave>() else {
        let _ = request.fail(ErrorCode::BadPayload);
        return;
    };
    let reply = Box::new(move |outcome| {
        let _ = request.reply(&NetReply { outcome });
    });
    svc.wifi.send(Command::Leave(l.ssid.into_bytes(), reply));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn card(name: &str, phase: WifiPhase, ssid: &str, dns: &str) -> Card {
        Card {
            interface: Some(name.into()),
            link: WifiLink {
                phase,
                ssid: Some(ssid.into()),
                dns: vec![dns.into()],
                ..WifiLink::default()
            },
            air: None,
        }
    }

    #[test]
    fn the_card_with_the_internet_stands_for_wifi() {
        let mut side = WifiSide::new(PathBuf::from("/nonexistent"), None);
        assert_eq!(side.network("wlan0"), None);
        side.several.cards = vec![
            card("wlan0", WifiPhase::Associating, "a", "10.0.0.1"),
            card("wlan1", WifiPhase::Connected, "b", "10.1.0.1"),
            card("wlan2", WifiPhase::Connected, "c", "10.2.0.1"),
        ];
        let main = |s: &WifiSide, chosen| {
            main_of(&s.several.cards, chosen)
                .and_then(|c| c.interface.clone())
                .unwrap()
        };
        assert_eq!(main(&side, None), "wlan1", "the first that is connected");
        assert_eq!(main(&side, Some("wlan2")), "wlan2");
        assert_eq!(
            main(&side, Some("wlan0")),
            "wlan1",
            "not one that is not there yet"
        );
        assert_eq!(side.network("wlan2"), Some("c"));
        side.several.chosen = Some("wlan2".into());
        assert_eq!(side.dns(), ["10.2.0.1", "10.0.0.1", "10.1.0.1"]);
        side.several.local = vec!["wlan1".into()];
        assert_eq!(side.dns(), ["10.2.0.1", "10.0.0.1"]);
        let shown = side.shown().unwrap();
        let mains: Vec<bool> = shown.cards.iter().map(|c| c.main).collect();
        assert_eq!(mains, [false, false, true]);
        assert!(side.shown().is_none(), "said once");
    }
}
