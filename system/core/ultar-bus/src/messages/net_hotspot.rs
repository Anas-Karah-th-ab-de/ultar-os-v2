//! Sharing this device's internet (re-exported from `net`; OFFEN-PLAN 8.1): other devices use its
//! way out, behind a cable or as the guests of a Wi-Fi hotspot. The retained topic [`Hotspot`]
//! (`net.hotspot`) says where it stands; [`SetHotspot`] (`net.set_hotspot`) turns it on and off and
//! keeps how it is to be; [`HotspotPassword`] (`net.hotspot_password`) is what a guest has to type.
//!
//! Guests get an IPv4 address and this device's name service, and the internet the way the device
//! itself has it (through the VPN while one is on). They reach nothing else: no service of this
//! device, and the networks it is in only with [`HotspotSettings::lan`].

use super::{NetReply, SERVICE};
use crate::message::{Call, Message, Topic};
use crate::messages::auth::Secret;
use serde::{Deserialize, Serialize};

/// The band of a Wi-Fi hotspot.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HotspotBand {
    /// The faster one the card may use here, else 2.4 GHz.
    #[default]
    Auto,
    /// 2.4 GHz: every device knows it, and it reaches further.
    Ghz24,
    /// 5 GHz.
    Ghz5,
}

/// How the hotspot is to be.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct HotspotSettings {
    /// The card the guests are behind (`None`: the first Wi-Fi card that can be an access point).
    pub interface: Option<String>,
    /// Name of the Wi-Fi network (1–32 bytes; empty: "Ultar" and the end of the card's address,
    /// [`Hotspot::network`]). A cable has none.
    pub ssid: String,
    /// Its band.
    pub band: HotspotBand,
    /// The guests may also reach the networks this device is in (the printer at home).
    pub lan: bool,
    /// On by itself when the device starts. Without it a hotspot ends when the device goes off.
    pub at_start: bool,
}

/// Where it stands.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HotspotPhase {
    /// Not wanted.
    #[default]
    Off,
    /// Wanted; the service looks whether the card is free, or starts it.
    Starting,
    /// On.
    On,
    /// Wanted, but it cannot be now ([`Hotspot::problem`]). It goes on when that is over.
    Waiting,
}

/// Why it cannot be.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum HotspotProblem {
    /// The card is not there, or no Wi-Fi card can be an access point.
    NoCard,
    /// The card carries this device's own internet: there is nothing to share over it.
    InUse,
    /// At this cable somebody gives out addresses already (a router): a second one would take the
    /// devices there off their network.
    OtherRouter,
    /// Nothing is plugged in.
    NoCable,
    /// The radio is off (airplane mode, Wi-Fi off).
    RadioOff,
    /// This Wi-Fi card cannot be an access point, or not in this band here.
    NoAccessPoint,
    /// The kernel or the driver refused.
    Refused,
}

/// A device that uses it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct HotspotGuest {
    /// The name it gave itself (printable, at most 63 characters).
    pub name: Option<String>,
    /// Its address here.
    pub address: String,
    /// Its hardware address (`aa:bb:cc:dd:ee:ff`; phones make up one per network).
    pub mac: String,
}

/// A card the guests could be behind.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct HotspotCard {
    /// Interface name (`eth1`, `wlan0`).
    pub interface: String,
    /// A Wi-Fi card (else a cable).
    pub wireless: bool,
}

/// Topic `net.hotspot` (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Hotspot {
    /// Where it stands.
    pub phase: HotspotPhase,
    /// Why it waits ([`HotspotPhase::Waiting`]).
    pub problem: Option<HotspotProblem>,
    /// How it is to be.
    pub settings: HotspotSettings,
    /// The card it is on now.
    pub interface: Option<String>,
    /// This device's address there (`10.42.0.1/24`).
    pub address: Option<String>,
    /// The name of the Wi-Fi network in the air.
    #[serde(default)]
    pub network: Option<String>,
    /// There is a way to the internet to share.
    pub internet: bool,
    /// The devices that use it.
    pub guests: Vec<HotspotGuest>,
    /// The cards that could be used now (not the one that carries the internet, no access point
    /// where the driver has none).
    pub cards: Vec<HotspotCard>,
}

/// `net.set_hotspot`. `Failed`: the name or the password cannot be one; `NoDevice`: no such card.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SetHotspot {
    /// On or off.
    pub on: bool,
    /// How it is to be (`None`: as before).
    pub settings: Option<HotspotSettings>,
    /// The Wi-Fi password (8–63 printable ASCII characters; `None`: as before, at the first time
    /// the service makes one up). Kept with the service (0600), never logged.
    pub password: Option<Secret>,
}

/// `net.hotspot_password` – what a guest has to type.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HotspotPassword {}

/// Answer to [`HotspotPassword`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct HotspotPasswordReply {
    /// The password (`None`: none was ever set).
    pub password: Option<Secret>,
}

macro_rules! version_one {
    ($($t:ty),*) => { $(impl Message for $t { const VERSION: u16 = 1; })* };
}
version_one!(
    HotspotSettings,
    Hotspot,
    SetHotspot,
    HotspotPassword,
    HotspotPasswordReply
);

impl Topic for Hotspot {
    const TOPIC: &'static str = "net.hotspot";
    const RETAINED: bool = true;
}

impl Call for SetHotspot {
    type Reply = NetReply;
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "set_hotspot";
}

impl Call for HotspotPassword {
    type Reply = HotspotPasswordReply;
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "hotspot_password";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn what_is_said_of_a_hotspot_round_trips_and_shows_no_password() {
        let state = Hotspot {
            phase: HotspotPhase::Waiting,
            problem: Some(HotspotProblem::OtherRouter),
            settings: HotspotSettings {
                interface: Some("eth1".into()),
                band: HotspotBand::Ghz5,
                ..HotspotSettings::default()
            },
            guests: vec![HotspotGuest {
                name: Some("Telefon".into()),
                address: "10.42.0.17".into(),
                mac: "02:00:00:00:02:01".into(),
            }],
            ..Hotspot::default()
        };
        assert_eq!(decode::<Hotspot>(&encode(&state).unwrap()).unwrap(), state);
        let set = SetHotspot {
            on: true,
            settings: None,
            password: Some(Secret::new("Sesam-oeffne-dich".into())),
        };
        assert_eq!(decode::<SetHotspot>(&encode(&set).unwrap()).unwrap(), set);
        assert!(!format!("{set:?}").contains("Sesam"));
        assert_eq!(
            (Hotspot::TOPIC, SetHotspot::METHOD),
            ("net.hotspot", "set_hotspot")
        );
        assert_eq!(HotspotPassword::METHOD, "hotspot_password");
    }
}
