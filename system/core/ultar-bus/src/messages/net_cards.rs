//! Several networks at once (re-exported from `net`; OFFEN-PLAN 8.2a): what each Wi-Fi card holds
//! ([`WifiCards`]), leaving one of the networks ([`Leave`]), and how fast the internet behind a
//! network is ([`Rates`]).
//!
//! With one Wi-Fi card nothing of this is needed: [`super::WifiLink`] (`net.wifi`) is its
//! connection. With several, `net.wifi` is the one of the card that carries the internet, else of the
//! first that is connected; `net.join` joins on a card that is free and sees the network best, and
//! leaves the others as they are; `net.disconnect` leaves every network.

use super::{NetReply, NetworkId, WifiLink, SERVICE};
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// One Wi-Fi card and its connection.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct WifiCard {
    /// Interface name (`wlan1`).
    pub interface: String,
    /// Its connection.
    pub link: WifiLink,
    /// This one is `net.wifi`.
    pub main: bool,
}

/// Topic `net.wifi_cards` (retained): the Wi-Fi cards; empty without one.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct WifiCards {
    /// In the kernel's order.
    pub cards: Vec<WifiCard>,
}

/// `net.leave` – leaves this one Wi-Fi network (no automatic reconnection to it until the next
/// join); the other cards keep theirs. `Failed`: no card is connected to it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Leave {
    /// The network's name.
    pub ssid: String,
}

/// How fast the internet behind a network is.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct NetworkRate {
    /// The network.
    pub network: NetworkId,
    /// What came at most in a second while its line was full (kbit/s).
    pub kbit: u32,
}

/// `net.rates` – the networks whose rate is known: seen from ordinary downloads within the last
/// day, never measured with traffic of its own.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rates {}

/// Answer to [`Rates`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct RatesReply {
    /// The rates.
    pub rates: Vec<NetworkRate>,
}

macro_rules! version_one {
    ($($t:ty),*) => { $(impl Message for $t { const VERSION: u16 = 1; })* };
}
version_one!(WifiCard, WifiCards, Leave, NetworkRate, Rates, RatesReply);

impl Topic for WifiCards {
    const TOPIC: &'static str = "net.wifi_cards";
    const RETAINED: bool = true;
}

macro_rules! call {
    ($request:ty, $method:literal, $reply:ty) => {
        impl Call for $request {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
            type Reply = $reply;
        }
    };
}
call!(Leave, "leave", NetReply);
call!(Rates, "rates", RatesReply);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn cards_and_rates_round_trip() {
        let cards = WifiCards {
            cards: vec![WifiCard {
                interface: "wlan1".into(),
                link: WifiLink::default(),
                main: true,
            }],
        };
        assert_eq!(
            decode::<WifiCards>(&encode(&cards).unwrap()).unwrap(),
            cards
        );
        assert_eq!(WifiCards::TOPIC, "net.wifi_cards");
        let r = RatesReply {
            rates: vec![NetworkRate {
                network: NetworkId::Wifi("Zuhause".into()),
                kbit: 16_000,
            }],
        };
        assert_eq!(decode::<RatesReply>(&encode(&r).unwrap()).unwrap(), r);
        assert_eq!((Leave::METHOD, <Rates as Call>::METHOD), ("leave", "rates"));
    }
}
