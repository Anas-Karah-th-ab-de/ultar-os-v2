//! Calls and topic of the network service added for the Settings pages (re-exported from
//! `net`; every message here is new, version 1): joining a hidden network by its name
//! ([`JoinHidden`], a directed probe for that name), the saved networks with their
//! "connect automatically" choice ([`Saved`], [`SetAutoConnect`]), and a fixed IPv4 address
//! on trial ([`TryIpv4`]): the service takes the old setting back by itself after
//! [`IPV4_TRIAL_SECS`] unless [`KeepIpv4`] comes first; [`RevertIpv4`] takes it back at
//! once; the retained topic [`Ipv4Trial`] (`net.ipv4_trial`) says which interface waits.

use super::{Ipv4Config, JoinReply, NetReply, Secret, WifiSecurity, SERVICE};
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Seconds an IPv4 change on trial waits for [`KeepIpv4`] before the service takes it back.
pub const IPV4_TRIAL_SECS: u16 = 15;

/// `net.join_hidden` – join a network that does not send its name (the service probes for
/// it by name). The answer is a [`JoinReply`] like `net.join`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct JoinHidden {
    /// The name, 1–32 octets.
    pub ssid: String,
    /// The security the person chose: `Open`, `Wpa2Personal` or `Wpa3Personal` (others are
    /// answered `Unsupported`). An access point of another kind is not joined.
    pub security: WifiSecurity,
    /// Password of a secured network (never logged).
    pub secret: Option<Secret>,
    /// Save it (it is then probed for by name when reconnecting).
    pub remember: bool,
}

/// One saved network.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SavedNetwork {
    /// Name.
    pub ssid: String,
    /// Joined again automatically when in range.
    pub auto_connect: bool,
    /// Hidden: probed for by name.
    pub hidden: bool,
}

/// `net.saved` – the saved networks with their choices, most recently used first.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Saved {}

/// Answer to [`Saved`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SavedReply {
    /// The networks.
    pub networks: Vec<SavedNetwork>,
}

/// `net.set_auto_connect` – join a saved network automatically, or only when asked.
/// `Failed`: not saved.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetAutoConnect {
    /// Name.
    pub ssid: String,
    /// Automatically.
    pub on: bool,
}

/// `net.try_ipv4` – like `net.set_ipv4` (not `Renew`), but on trial: kept only after
/// [`KeepIpv4`]; without it the service sets the previous configuration again after
/// [`IPV4_TRIAL_SECS`] (also after a restart, the trial is never stored).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct TryIpv4 {
    /// Interface name.
    pub interface: String,
    /// The configuration to try.
    pub config: Ipv4Config,
}

/// `net.keep_ipv4` – keep the configuration on trial. `Failed`: none waits (it was taken
/// back already).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct KeepIpv4 {
    /// Interface name.
    pub interface: String,
}

/// `net.revert_ipv4` – take the configuration on trial back now.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct RevertIpv4 {
    /// Interface name.
    pub interface: String,
}

/// `net.ipv4_trial` – the interface whose IPv4 configuration waits for "keep" (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Ipv4Trial {
    /// The interface (`None`: nothing on trial).
    pub interface: Option<String>,
    /// The last trial ended by being taken back (not kept).
    pub reverted: bool,
}

version_one!(
    JoinHidden,
    SavedNetwork,
    Saved,
    SavedReply,
    SetAutoConnect,
    TryIpv4,
    KeepIpv4,
    RevertIpv4,
    Ipv4Trial
);

impl Topic for Ipv4Trial {
    const TOPIC: &'static str = "net.ipv4_trial";
    const RETAINED: bool = true;
}

call!(JoinHidden, "join_hidden", JoinReply);
call!(Saved, "saved", SavedReply);
call!(SetAutoConnect, "set_auto_connect", NetReply);
call!(TryIpv4, "try_ipv4", NetReply);
call!(KeepIpv4, "keep_ipv4", NetReply);
call!(RevertIpv4, "revert_ipv4", NetReply);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_added_messages_round_trip_and_hide_the_password() {
        let j = JoinHidden {
            ssid: "attic".into(),
            security: WifiSecurity::Wpa2Personal,
            secret: Some(Secret::new("pass-word".into())),
            remember: true,
        };
        assert_eq!(decode::<JoinHidden>(&encode(&j).unwrap()).unwrap(), j);
        assert!(!format!("{j:?}").contains("pass-word"));
        let s = SavedReply {
            networks: vec![SavedNetwork {
                ssid: "home".into(),
                auto_connect: false,
                hidden: true,
            }],
        };
        assert_eq!(decode::<SavedReply>(&encode(&s).unwrap()).unwrap(), s);
        let t = TryIpv4 {
            interface: "eth0".into(),
            config: Ipv4Config::Dhcp,
        };
        assert_eq!(decode::<TryIpv4>(&encode(&t).unwrap()).unwrap(), t);
        assert_eq!(<JoinHidden as Call>::METHOD, "join_hidden");
        assert_eq!(<SetAutoConnect as Call>::METHOD, "set_auto_connect");
        assert_eq!(<KeepIpv4 as Call>::METHOD, "keep_ipv4");
        assert_eq!(<RevertIpv4 as Call>::METHOD, "revert_ipv4");
        assert_eq!(<Saved as Call>::METHOD, "saved");
        assert_eq!(Ipv4Trial::TOPIC, "net.ipv4_trial");
    }
}
