//! IPv6 of the network service (re-exported from `net`; OFFEN-PLAN 3.18): the retained topic
//! [`Ipv6State`] (`net.ipv6`) says whether IPv6 is on and which addresses, router and name servers
//! each interface has; [`SetIpv6`] (`net.set_ipv6`) chooses a fixed address for a wired interface
//! or lets the network decide.
//!
//! On or off is the setting `network.ipv6` (settings service, off by default): the network service
//! follows it. [`super::NetLink::ipv6`] of `net.state` lists the same addresses without where they
//! are from.

use super::{NetReply, SERVICE};
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Where an IPv6 address is from.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ipv6Origin {
    /// Formed by the device in the router's network (random, a new one every day).
    #[default]
    Auto,
    /// Given by a DHCPv6 server.
    Dhcp,
    /// Set by the person.
    Static,
    /// Valid on this link only (`fe80::…`).
    LinkLocal,
}

/// One address of an interface.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Ipv6Address {
    /// Address with prefix (`2001:db8::5/64`).
    pub address: String,
    /// Where it is from.
    pub origin: Ipv6Origin,
    /// A fixed address that another device in the network has: it is not used.
    pub duplicate: bool,
}

/// How an interface gets its IPv6 address (`net.set_ipv6`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub enum Ipv6Config {
    /// What the network says: router advertisements, DHCPv6.
    #[default]
    Auto,
    /// Fixed address.
    Static {
        /// Address with prefix, `2001:db8:1:2::20/64`.
        address: String,
        /// Router (`None`: local network only).
        gateway: Option<String>,
        /// Name servers (at most four).
        dns: Vec<String>,
    },
}

/// The IPv6 side of one interface.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Ipv6Link {
    /// Interface name.
    pub interface: String,
    /// A fixed address is set.
    pub fixed: bool,
    /// Its addresses, those for the internet first.
    pub addresses: Vec<Ipv6Address>,
    /// The router in use.
    pub gateway: Option<String>,
    /// Name servers.
    pub dns: Vec<String>,
}

/// `net.ipv6` – IPv6 on this device (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Ipv6State {
    /// The kernel can speak it (`false`: another kernel, nothing to switch here).
    pub possible: bool,
    /// Switched on.
    pub on: bool,
    /// The interfaces with a link.
    pub links: Vec<Ipv6Link>,
}

/// `net.set_ipv6` – a fixed IPv6 address for a wired interface, or automatic again (kept across
/// restarts, also set while IPv6 is off).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetIpv6 {
    /// Interface name.
    pub interface: String,
    /// The configuration.
    pub config: Ipv6Config,
}

version_one!(Ipv6Address, Ipv6Link, Ipv6State, SetIpv6);

impl Topic for Ipv6State {
    const TOPIC: &'static str = "net.ipv6";
    const RETAINED: bool = true;
}

call!(SetIpv6, "set_ipv6", NetReply);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_messages_round_trip() {
        let s = Ipv6State {
            possible: true,
            on: true,
            links: vec![Ipv6Link {
                interface: "eth0".into(),
                fixed: true,
                addresses: vec![Ipv6Address {
                    address: "2001:db8::5/64".into(),
                    origin: Ipv6Origin::Static,
                    duplicate: true,
                }],
                gateway: Some("fe80::1".into()),
                dns: vec!["2001:db8::53".into()],
            }],
        };
        assert_eq!(decode::<Ipv6State>(&encode(&s).unwrap()).unwrap(), s);
        let c = SetIpv6 {
            interface: "eth0".into(),
            config: Ipv6Config::Static {
                address: "2001:db8::5/64".into(),
                gateway: None,
                dns: vec![],
            },
        };
        assert_eq!(decode::<SetIpv6>(&encode(&c).unwrap()).unwrap(), c);
        assert_eq!(<SetIpv6 as Call>::METHOD, "set_ipv6");
        assert_eq!(Ipv6State::TOPIC, "net.ipv6");
    }
}
