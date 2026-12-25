//! Contract of the network service: Wi-Fi, wired link, airplane mode.
//!
//! Version 2 of [`NetState`]: every wired interface ([`NetState::ethernet`]) and the Wi-Fi
//! interface ([`NetState::wifi_link`]) as their own [`NetLink`] (name, MAC, address, router,
//! DNS, speed, state), and whether the internet is reachable ([`Internet`]). [`SetIpv4`]
//! (`net.set_ipv4`) chooses DHCP or a fixed address for a wired interface. Version 3 adds
//! [`NetState::wifi_radio`]: band, channel, security and generation of the Wi-Fi connection.
//!
//! What is real: the wired link and its speed, switching the Wi-Fi radio and airplane
//! mode (the kernel's radio switches; a hardware switch is reported, not overridden),
//! all kept across restarts; listing and joining Wi-Fi networks (open and
//! WPA2-Personal) with the service's own supplicant, DHCP and DNS, saved networks and
//! automatic reconnection. Without a Wi-Fi device (the Ultar kernel has no Wi-Fi
//! drivers yet) [`NetState::networks_supported`] is `false` and the calls answer
//! [`NetOutcome::NoDevice`].
//!
//! Version 1 calls kept unchanged: [`Scan`] (networks by name) and [`Connect`] (join
//! and remember). Added in this release (each its own message, version 1): [`Networks`]
//! (every access point with its security), [`Join`] (with a detailed [`JoinOutcome`]),
//! [`Disconnect`], [`Forget`], [`Known`] and the retained topic [`WifiLink`]
//! (`net.wifi`: connection state, address, DNS).

use super::auth::Secret;
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "net";

/// The wired link.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wired {
    /// Speed in Mbit/s, if the driver says.
    pub speed_mbit: Option<u32>,
}

/// `net.state` – the network of the device (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct NetState {
    /// A Wi-Fi interface exists.
    pub wifi_present: bool,
    /// The Wi-Fi radio is on.
    pub wifi_on: bool,
    /// A hardware switch blocks the Wi-Fi radio.
    pub wifi_switch_off: bool,
    /// The Wi-Fi network in use (`None`: none or unknown).
    pub ssid: Option<String>,
    /// Its signal, 0–100.
    pub signal_percent: Option<u8>,
    /// The wired link, when one is up.
    pub wired: Option<Wired>,
    /// Airplane mode: every radio is off.
    pub airplane: bool,
    /// The device has radios airplane mode can switch.
    pub airplane_possible: bool,
    /// The connection is metered (updates wait).
    pub metered: bool,
    /// Wi-Fi networks can be listed and joined.
    pub networks_supported: bool,
    /// Every wired (Ethernet) interface, cable or not (version 2).
    pub ethernet: Vec<NetLink>,
    /// The Wi-Fi interface, if the device has one (version 2; `None`: no Wi-Fi adapter).
    pub wifi_link: Option<NetLink>,
    /// Whether the internet is reachable (version 2).
    pub internet: Internet,
    /// The radio side of the Wi-Fi connection while there is one: access point, band, security,
    /// generation, width (version 3). The speed is [`NetLink::speed_mbit`] of `wifi_link`.
    pub wifi_radio: Option<WifiRadio>,
}

impl NetState {
    /// The wired interface that speaks for "the cable" (bar icon, quick settings): one with
    /// an address before one still asking for an address before one without a cable. `None`:
    /// no wired adapter (or a service of the first contract version, see [`NetState::wired`]).
    pub fn wired_link(&self) -> Option<&NetLink> {
        let rank = |l: &NetLink| match l.state {
            LinkState::Connected => 0,
            LinkState::Connecting => 1,
            LinkState::NoCarrier => 2,
            LinkState::Off => 3,
        };
        self.ethernet.iter().min_by_key(|l| rank(l))
    }

    /// Whether a wired interface has its link up with an address.
    pub fn wired_connected(&self) -> bool {
        self.wired_link()
            .is_some_and(|l| l.state == LinkState::Connected)
    }
}

/// The kind of a network interface.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LinkKind {
    /// Wired.
    #[default]
    Ethernet,
    /// Wi-Fi.
    Wifi,
}

/// Where an interface stands.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LinkState {
    /// No cable (wired) or not associated (Wi-Fi).
    #[default]
    NoCarrier,
    /// Link up, no address yet (DHCP asking).
    Connecting,
    /// Link up with an address.
    Connected,
    /// Switched off (Wi-Fi radio off, airplane mode).
    Off,
}

/// How an interface got its IPv4 address.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AddressMethod {
    /// DHCP (the default).
    #[default]
    Dhcp,
    /// A fixed address set in the settings.
    Static,
    /// The service cannot tell (the kernel does not say).
    Unknown,
}

/// One network interface as the settings and the shell show it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct NetLink {
    /// Interface name (`eth0`, `wlan0`).
    pub name: String,
    /// Wired or Wi-Fi.
    pub kind: LinkKind,
    /// Hardware address, `aa:bb:cc:dd:ee:ff`.
    pub mac: String,
    /// Kernel driver (`gen-intel-eth`, `virtio-net`, `vmxnet3`), if known.
    pub driver: Option<String>,
    /// State.
    pub state: LinkState,
    /// Speed in Mbit/s while the link is up, if the driver says.
    pub speed_mbit: Option<u32>,
    /// How the address was set.
    pub method: AddressMethod,
    /// IPv4 address with prefix (`10.0.2.15/24`).
    pub address: Option<String>,
    /// Default router.
    pub gateway: Option<String>,
    /// Name servers.
    pub dns: Vec<String>,
    /// DHCP lease length in seconds.
    pub lease_secs: Option<u32>,
    /// IPv6 addresses in use with prefix (empty: none, or IPv6 is off); more in [`Ipv6State`].
    pub ipv6: Vec<String>,
}

/// Whether the internet can be reached (the service checks it after every change and every
/// minute: a name lookup and a TCP connection to its check address).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Internet {
    /// No interface has a link with an address.
    #[default]
    Offline,
    /// An address, but the check address cannot be reached (local network only).
    LocalOnly,
    /// The check address answered.
    Connected,
    /// An address and the first check is still running.
    Checking,
}

/// IPv4 configuration of an interface (`net.set_ipv4`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum Ipv4Config {
    /// Address by DHCP (the default).
    Dhcp,
    /// Ask the DHCP server again now.
    Renew,
    /// Fixed address.
    Static {
        /// Address with prefix, `192.168.1.20/24`.
        address: String,
        /// Default router (`None`: local network only).
        gateway: Option<String>,
        /// Name servers (at most two are used).
        dns: Vec<String>,
    },
}

/// `net.set_ipv4` – DHCP or a fixed address for a wired interface (kept across restarts).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetIpv4 {
    /// Interface name.
    pub interface: String,
    /// The configuration.
    pub config: Ipv4Config,
}

/// One Wi-Fi network.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Network {
    /// Name (data).
    pub ssid: String,
    /// Signal, 0–100.
    pub signal_percent: u8,
    /// Needs a password.
    pub secured: bool,
    /// Joined before.
    pub known: bool,
}

/// `net.set_wifi` – Wi-Fi radio on or off.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SetWifi {
    /// On.
    pub on: bool,
}

/// `net.set_airplane` – airplane mode on or off.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SetAirplane {
    /// On.
    pub on: bool,
}

/// `net.scan` – the Wi-Fi networks around.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Scan {}

/// Answer to [`Scan`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ScanReply {
    /// The result.
    pub outcome: NetOutcome,
    /// The networks (strongest first).
    pub networks: Vec<Network>,
}

/// `net.connect` – join a Wi-Fi network.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Connect {
    /// Name.
    pub ssid: String,
    /// Password of a secured network (never logged).
    pub secret: Option<Secret>,
}

/// How a call went.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum NetOutcome {
    /// Done.
    Done,
    /// No such radio or interface.
    NoDevice,
    /// A hardware switch blocks the radio.
    SwitchOff,
    /// Not in this release (Wi-Fi networks need the supplicant).
    Unsupported,
    /// The kernel refused (or the request was not valid: a bad address, an unknown
    /// interface).
    Failed,
}

/// Answer to the changes.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct NetReply {
    /// The result.
    pub outcome: NetOutcome,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    Wired,
    Network,
    SetWifi,
    SetAirplane,
    Scan,
    ScanReply,
    Connect,
    NetReply,
    SetIpv4
);

/// Version 2: the interfaces (`ethernet`, `wifi_link`) and `internet` were added. Version 3:
/// `wifi_radio` (the layout on the wire changed: a program built before refuses the message).
impl Message for NetState {
    const VERSION: u16 = 3;
}

impl Topic for NetState {
    const TOPIC: &'static str = "net.state";
    const RETAINED: bool = true;
}

macro_rules! call {
    ($t:ty, $m:literal, $r:ty) => {
        impl Call for $t {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $m;
            type Reply = $r;
        }
    };
}
call!(SetWifi, "set_wifi", NetReply);
call!(SetAirplane, "set_airplane", NetReply);
call!(Scan, "scan", ScanReply);
call!(Connect, "connect", NetReply);
call!(SetIpv4, "set_ipv4", NetReply);

#[path = "net_wifi.rs"]
mod wifi;
pub use wifi::*;

#[path = "net_code.rs"]
mod code;
pub use code::NetCode;

#[path = "net_more.rs"]
mod more;
pub use more::*;

#[path = "net_rules.rs"]
mod rules;
pub use rules::*;

#[path = "net_ipv6.rs"]
mod ipv6;
pub use ipv6::*;

#[path = "net_signin.rs"]
mod signin;
pub use signin::*;

#[path = "net_cards.rs"]
mod cards;
pub use cards::*;

#[path = "net_hotspot.rs"]
mod hotspot;
pub use hotspot::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_state_round_trips_and_names_the_cable_interface() {
        let s = NetState {
            wired: Some(Wired {
                speed_mbit: Some(1000),
            }),
            airplane_possible: true,
            ..NetState::default()
        };
        assert_eq!(decode::<NetState>(&encode(&s).unwrap()).unwrap(), s);
        let links = NetState {
            ethernet: vec![NetLink {
                name: "eth0".into(),
                mac: "52:54:00:12:34:56".into(),
                state: LinkState::Connected,
                address: Some("10.0.2.15/24".into()),
                gateway: Some("10.0.2.2".into()),
                dns: vec!["10.0.2.3".into()],
                lease_secs: Some(86400),
                ..NetLink::default()
            }],
            internet: Internet::LocalOnly,
            ..NetState::default()
        };
        assert_eq!(decode::<NetState>(&encode(&links).unwrap()).unwrap(), links);
        // the cable's interface: the one with an address wins over one without a cable
        let mut two = links.clone();
        two.ethernet.insert(
            0,
            NetLink {
                name: "eth1".into(),
                ..NetLink::default()
            },
        );
        assert_eq!(two.wired_link().map(|l| l.name.as_str()), Some("eth0"));
        assert!(two.wired_connected());
        two.ethernet.truncate(1);
        assert_eq!(
            two.wired_link().map(|l| l.state),
            Some(LinkState::NoCarrier)
        );
        assert!(!two.wired_connected());
        assert!(NetState::default().wired_link().is_none());
    }

    #[test]
    fn calls_round_trip_and_the_secret_stays_hidden() {
        let set = SetIpv4 {
            interface: "eth0".into(),
            config: Ipv4Config::Static {
                address: "192.168.1.20/24".into(),
                gateway: Some("192.168.1.1".into()),
                dns: vec![],
            },
        };
        assert_eq!(decode::<SetIpv4>(&encode(&set).unwrap()).unwrap(), set);
        assert_eq!(<SetIpv4 as Call>::METHOD, "set_ipv4");
        assert_eq!(<NetState as Message>::VERSION, 3);
        let c = Connect {
            ssid: "home".into(),
            secret: Some(Secret::new("pass-word".into())),
        };
        assert_eq!(decode::<Connect>(&encode(&c).unwrap()).unwrap(), c);
        assert!(!format!("{c:?}").contains("pass-word"));
    }

    #[test]
    fn the_wifi_radio_travels_with_the_state_and_names_its_channel() {
        // the radio side of the Wi-Fi connection travels with the state
        let radio = WifiRadio {
            bssid: "02:00:00:00:00:d8".into(),
            frequency_mhz: 5180,
            security: WifiSecurity::Wpa2Personal,
            standard: Some(WifiStandard::Ac),
            width_mhz: Some(80),
        };
        assert_eq!(radio.channel(), Some(36));
        let with_radio = NetState {
            wifi_radio: Some(radio.clone()),
            ..NetState::default()
        };
        assert_eq!(
            decode::<NetState>(&encode(&with_radio).unwrap()).unwrap(),
            with_radio
        );
        let channel = |f| {
            WifiRadio {
                frequency_mhz: f,
                ..radio.clone()
            }
            .channel()
        };
        assert_eq!(
            [2412, 2472, 2484, 5745, 5955, 3000].map(channel),
            [Some(1), Some(13), Some(14), Some(149), Some(1), None]
        );
    }

    #[test]
    fn wifi_messages_round_trip() {
        let j = Join {
            ssid: "home".into(),
            secret: Some(Secret::new("pass-word".into())),
            remember: true,
        };
        assert_eq!(decode::<Join>(&encode(&j).unwrap()).unwrap(), j);
        assert!(!format!("{j:?}").contains("pass-word"));
        let l = WifiLink {
            phase: WifiPhase::Connected,
            ssid: Some("home".into()),
            signal_percent: Some(70),
            address: Some("10.0.0.2/24".into()),
            router: Some("10.0.0.1".into()),
            dns: vec!["10.0.0.1".into()],
        };
        assert_eq!(decode::<WifiLink>(&encode(&l).unwrap()).unwrap(), l);
        let n = NetworksReply {
            outcome: NetOutcome::Done,
            networks: vec![NetworkInfo {
                ssid: "x".into(),
                bssid: "02:00:00:00:00:01".into(),
                signal_percent: 50,
                frequency_mhz: 2412,
                security: WifiSecurity::Wpa2Personal,
                known: false,
                joinable: true,
                connected: false,
            }],
        };
        assert_eq!(decode::<NetworksReply>(&encode(&n).unwrap()).unwrap(), n);
        assert_eq!(<Join as Call>::METHOD, "join");
        assert_eq!(<WifiLink as Topic>::TOPIC, "net.wifi");
        let k = KnownReply {
            ssids: vec!["a".into()],
        };
        assert_eq!(decode::<KnownReply>(&encode(&k).unwrap()).unwrap(), k);
        assert_eq!(<Forget as Call>::METHOD, "forget");
        assert_eq!(<Disconnect as Call>::METHOD, "disconnect");
        assert_eq!(<Networks as Call>::METHOD, "networks");
        assert_eq!(<Known as Call>::METHOD, "known");
        let r = JoinReply {
            outcome: JoinOutcome::WrongPassword,
        };
        assert_eq!(decode::<JoinReply>(&encode(&r).unwrap()).unwrap(), r);
    }
}
