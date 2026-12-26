//! What the fake network and sound services of the tests hold.

use crate::service::fake::Shared;
use ultar_bus::messages::audio::{AppVolume, InputsReply, Output, RoutesReply};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::modem::ModemSummary;
use ultar_bus::messages::net::{
    Hotspot, Ipv4Trial, Ipv6State, JoinOutcome, NetworkInfo, WifiSecurity,
};

/// The network and sound services of the tests: their data in the shared world.
#[derive(Debug, Clone)]
pub struct FakeConnect(pub Shared);

/// One join the fake was asked for: network, password, save, hidden with this security.
pub type FakeJoin = (String, Option<Secret>, bool, Option<WifiSecurity>);

/// What the fake network and sound services hold.
#[derive(Debug, Clone, Default)]
pub struct ConnectWorld {
    /// Access points (`None`: the call fails).
    pub networks: Option<Vec<NetworkInfo>>,
    /// The search is still running (the list is not there yet).
    pub searching: bool,
    /// Saved networks (`None`: the call fails).
    pub known: Option<Vec<String>>,
    /// Saved networks that are not joined automatically.
    pub manual: Vec<String>,
    /// The answer of the next joins (`None`: connected).
    pub join_answer: Option<JoinOutcome>,
    /// A join is still running (its answer comes when this is `false` again).
    pub join_running: bool,
    /// The join that waits for its answer.
    pub join_waiting: Option<FakeJoin>,
    /// Every join: network, password, save, hidden.
    pub joins: Vec<FakeJoin>,
    /// Outputs (`None`: the call fails).
    pub outputs: Option<Vec<Output>>,
    /// Microphones (`None`: the call fails).
    pub inputs: Option<InputsReply>,
    /// `net.ipv4_trial` (`None`: the service does not tell it).
    pub trial: Option<Ipv4Trial>,
    /// The apps that play (`None`: the call fails).
    pub app_streams: Option<Vec<AppVolume>>,
    /// The microphone's level (`None`: none told) and whether somebody watches.
    pub level: (Option<u8>, bool),
    /// `modem.summary` (`None`: no such topic).
    pub modem: Option<ModemSummary>,
    /// `audio.routes` (`None`: the call fails) and the rules of the network service.
    pub rules: RulesWorld,
}

/// What the person chose per network, per app and for calls.
#[derive(Debug, Clone, Default)]
pub struct RulesWorld {
    /// `audio.routes` (`None`: the call fails).
    pub sound: Option<RoutesReply>,
    /// Nobody chose the output in use.
    pub output_automatic: bool,
    /// `net.ipv6` (`None`: no such topic).
    pub ipv6: Option<Ipv6State>,
    /// The rules, the sign-in, the VPN and sharing the internet.
    pub net: crate::service::net::NetWorld,
    /// The app and the permission the launcher asks the person about.
    pub asked: Option<(String, String)>,
    /// What the person answers (`None`: nothing yet).
    pub answer: Option<crate::service::system::Answer>,
    /// `net.hotspot` (`None`: no such topic) and the password of its Wi-Fi.
    pub hotspot: Option<Hotspot>,
    /// `net.hotspot_password`.
    pub hotspot_password: Option<Secret>,
}
