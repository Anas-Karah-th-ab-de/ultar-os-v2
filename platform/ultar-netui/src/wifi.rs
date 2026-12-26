//! What a surface knows of Wi-Fi and what a click on a network does: one row per network
//! name (the strongest access point, the connected one first), joining without asking
//! (open or saved), asking for the password first, leaving the connected one.

use ultar_bus::messages::net::{NetworkInfo, SavedNetwork, WifiLink, WifiPhase, WifiSecurity};
use ultar_i18n::plain_name;

/// Most networks listed (one row per name).
pub const MAX_NETWORKS: usize = 12;
/// Most saved networks kept.
pub const MAX_KNOWN: usize = 64;
/// Longest network name shown (characters; names are at most 32 octets).
pub const MAX_SSID: usize = 32;

/// What a surface knows of Wi-Fi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wifi {
    /// `net.wifi`: the connection (`None`: the service never reported).
    pub link: Option<WifiLink>,
    /// The access points of the last `net.networks` (`None`: not asked yet or no answer).
    pub networks: Option<Vec<NetworkInfo>>,
    /// A new list is asked for ([`Wifi::ask_again`]); the last one is shown until it is there.
    pub again: bool,
    /// The saved networks (`net.known`), at most [`MAX_KNOWN`].
    pub known: Vec<String>,
    /// The saved networks with their choices (`net.saved`; empty: not asked, or a service
    /// that does not offer it – then every saved network connects automatically).
    pub saved: Vec<SavedNetwork>,
    /// The join of a network that needs a password, while it is asked for.
    pub joining: Option<crate::join::Joining>,
    /// A join without password step that runs now (an open or saved network).
    pub connecting: Option<String>,
}

impl Wifi {
    /// Keeps the access points, at most four per listed network.
    pub fn set_networks(&mut self, mut networks: Vec<NetworkInfo>) {
        networks.truncate(MAX_NETWORKS * 4);
        self.networks = Some(networks);
        self.again = false;
    }

    /// A new list is wanted, after a change to the network `connected` now. The rows stay until it
    /// is there – a page that emptied itself for the seconds of a search moved the saved networks
    /// below it up and down – and each says at once whether it is connected and saved.
    pub fn ask_again(&mut self, connected: Option<&str>) {
        for n in self.networks.iter_mut().flatten() {
            n.connected = connected == Some(n.ssid.as_str());
            n.known = self.known.contains(&n.ssid);
        }
        self.again = self.networks.is_some();
    }

    /// Keeps the saved networks, at most [`MAX_KNOWN`].
    pub fn set_known(&mut self, mut ssids: Vec<String>) {
        ssids.truncate(MAX_KNOWN);
        self.known = ssids;
    }

    /// Keeps the saved networks with their choices (also their names, as `known`).
    pub fn set_saved(&mut self, mut saved: Vec<SavedNetwork>) {
        saved.truncate(MAX_KNOWN);
        self.known = saved.iter().map(|s| s.ssid.clone()).collect();
        self.saved = saved;
    }

    /// Whether saved network `ssid` is joined automatically (`true` when not known).
    pub fn auto_connect(&self, ssid: &str) -> bool {
        (self.saved.iter())
            .find(|s| s.ssid == ssid)
            .is_none_or(|s| s.auto_connect)
    }

    /// The networks as listed (see [`listed`]); empty before the first answer.
    pub fn listed(&self) -> Vec<&NetworkInfo> {
        listed(self.networks.as_deref().unwrap_or_default())
    }

    /// The listed networks except the connected one (it is shown on its own).
    pub fn others(&self) -> Vec<&NetworkInfo> {
        let mut all = self.listed();
        all.retain(|n| !n.connected);
        all
    }

    /// The connected network as listed, if the last list has it.
    pub fn connected(&self) -> Option<&NetworkInfo> {
        self.listed().into_iter().find(|n| n.connected)
    }

    /// What a click on `ssid` does.
    pub fn click(&self, ssid: &str) -> NetworkClick {
        click(self.networks.as_deref().unwrap_or_default(), ssid)
    }

    /// Whether the network `ssid` asks for a sign-in with a name (802.1X).
    pub fn asks_sign_in(&self, ssid: &str) -> bool {
        let mut around = self.networks.iter().flatten();
        around.any(|n| n.ssid == ssid && n.security == WifiSecurity::Enterprise)
    }

    /// Whether `n` is saved (the access point says so, or `net.known` lists its name).
    pub fn is_saved(&self, n: &NetworkInfo) -> bool {
        n.known || self.known.contains(&n.ssid)
    }
}

/// What a click on a network row does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkClick {
    /// Join without asking (open, or saved).
    Join(String),
    /// Ask for the password first.
    AskPassword(String, WifiSecurity),
    /// Ask for the sign-in (802.1X: a company's or a university's network) – Settings does.
    AskSignIn(String),
    /// Leave it (it is the connected one).
    Disconnect,
    /// Nothing: the network cannot be joined (the row says why).
    Nothing,
}

/// One network as listed (the strongest access point of its name): connected first, then
/// saved, then the stronger signal; nameless (hidden) access points are left out.
pub fn listed(networks: &[NetworkInfo]) -> Vec<&NetworkInfo> {
    let mut out: Vec<&NetworkInfo> = Vec::new();
    for n in networks.iter().filter(|n| !n.ssid.is_empty()) {
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) if n.connected || (!o.connected && o.signal_percent < n.signal_percent) => {
                *o = n
            }
            Some(_) => {}
            None => out.push(n),
        }
    }
    out.sort_by_key(|n| (!n.connected, !n.known, std::cmp::Reverse(n.signal_percent)));
    out.truncate(MAX_NETWORKS);
    out
}

/// What a click on `ssid` does.
pub fn click(networks: &[NetworkInfo], ssid: &str) -> NetworkClick {
    let Some(n) = listed(networks).into_iter().find(|n| n.ssid == ssid) else {
        return NetworkClick::Nothing;
    };
    if n.connected {
        NetworkClick::Disconnect
    } else if !n.joinable {
        NetworkClick::Nothing
    } else if n.known || n.security == WifiSecurity::Open {
        NetworkClick::Join(n.ssid.clone())
    } else if n.security == WifiSecurity::Enterprise {
        NetworkClick::AskSignIn(n.ssid.clone())
    } else {
        NetworkClick::AskPassword(n.ssid.clone(), n.security)
    }
}

/// What the line under a network's name says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkLine {
    /// It is the connected one.
    Connected,
    /// This device cannot join it (WEP, ways of 802.1X it does not speak).
    Unsupported,
    /// Saved, without password.
    SavedOpen,
    /// Without password.
    Open,
    /// Saved, with password.
    Saved,
    /// Needs a password.
    Secured,
}

/// The line under a network's name.
pub fn network_line(n: &NetworkInfo) -> NetworkLine {
    if n.connected {
        return NetworkLine::Connected;
    }
    match (n.security, n.joinable) {
        (_, false) => NetworkLine::Unsupported,
        (WifiSecurity::Open, _) if n.known => NetworkLine::SavedOpen,
        (WifiSecurity::Open, _) => NetworkLine::Open,
        (_, _) if n.known => NetworkLine::Saved,
        _ => NetworkLine::Secured,
    }
}

/// The signal as 0–4 bars (DESKTOP-SPEC §4.1 icons: the fan in four steps).
pub fn bars(signal_percent: u8) -> u8 {
    match signal_percent {
        0..=19 => 0,
        20..=39 => 1,
        40..=59 => 2,
        60..=79 => 3,
        _ => 4,
    }
}

/// A network's name as shown: at most [`MAX_SSID`] characters, everything in it to be seen
/// (whoever runs the access point chose it).
pub fn shown_name(ssid: &str) -> String {
    plain_name(ssid).chars().take(MAX_SSID).collect()
}

/// The connected network's name for a Wi-Fi tile (board: "KM-Office").
pub fn connected_ssid(link: Option<&WifiLink>) -> Option<String> {
    let link = link?;
    let shown = matches!(
        link.phase,
        WifiPhase::Connected | WifiPhase::ObtainingAddress
    );
    shown
        .then_some(link.ssid.as_deref())
        .flatten()
        .map(shown_name)
}

/// What a Wi-Fi tile says while the radio is on but no network is in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilePhase {
    /// Looking for networks.
    Scanning,
    /// Associating or in the handshake.
    Joining,
    /// Asking for an address.
    Address,
    /// Not connected.
    Disconnected,
}

/// The tile's line of a connection phase (`None`: no device, off, or connected).
pub fn tile_phase(phase: WifiPhase) -> Option<TilePhase> {
    match phase {
        WifiPhase::Scanning => Some(TilePhase::Scanning),
        WifiPhase::Associating | WifiPhase::Authenticating => Some(TilePhase::Joining),
        WifiPhase::ObtainingAddress => Some(TilePhase::Address),
        WifiPhase::Disconnected => Some(TilePhase::Disconnected),
        _ => None,
    }
}

#[cfg(test)]
#[path = "wifi_tests.rs"]
pub(crate) mod tests;
