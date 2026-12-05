//! What the fake network and sound services of the tests hold.

use crate::service::fake::Shared;
use ultar_bus::messages::audio::{AppVolume, Output};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::modem::ModemSummary;
use ultar_bus::messages::net::{Ipv4Trial, JoinOutcome, NetworkInfo, WifiSecurity};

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
    pub inputs: Option<Vec<Output>>,
    /// `net.ipv4_trial` (`None`: the service does not tell it).
    pub trial: Option<Ipv4Trial>,
    /// The apps that play (`None`: the call fails).
    pub app_streams: Option<Vec<AppVolume>>,
    /// The microphone's level (`None`: none told) and whether somebody watches.
    pub level: (Option<u8>, bool),
    /// `modem.summary` (`None`: no such topic).
    pub modem: Option<ModemSummary>,
}
