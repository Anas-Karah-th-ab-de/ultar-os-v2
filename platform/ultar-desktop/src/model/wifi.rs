//! Wi-Fi networks and VPN connections in the quick settings (qs.wifi.list, qs.vpn,
//! qs.vpn.list; contracts `net.networks/join/disconnect/forget/known`, topic `net.wifi`,
//! `vpn.state/set`, docs/archiv/integration/system-services.md §3). What the network service
//! reported and what a click does is the shared Wi-Fi model of `ultar-netui` (the Settings
//! app decides alike); here only the shell's words for it and the VPN. The shell never holds
//! a password – the typed one goes straight from the password field into the `net.join`
//! call.

use ultar_bus::messages::net::{JoinOutcome, NetworkInfo, WifiPhase};
use ultar_bus::messages::vpn::{VpnState, VpnStatus, VpnUnavailable};
pub use ultar_netui::join::Joining;
pub use ultar_netui::wifi::{
    bars, click, connected_ssid, listed, shown_name, NetworkClick, Wifi, MAX_KNOWN, MAX_NETWORKS,
    MAX_SSID,
};
use ultar_netui::wifi::{network_line, tile_phase, NetworkLine, TilePhase};

/// Catalog key of a network's security line.
pub fn security_key(n: &NetworkInfo) -> &'static str {
    match network_line(n) {
        NetworkLine::Connected => "desk.wifi.connected",
        NetworkLine::Unsupported => "desk.wifi.unsupported",
        NetworkLine::SavedOpen => "desk.wifi.saved_open",
        NetworkLine::Open => "desk.wifi.open",
        NetworkLine::Saved => "desk.wifi.saved",
        NetworkLine::Secured => "desk.wifi.secured",
    }
}

/// Catalog key of the line under the password field for a join that did not connect.
pub fn join_error_key(outcome: JoinOutcome) -> &'static str {
    match outcome {
        JoinOutcome::Connected => "desk.wifi.join.connected",
        JoinOutcome::NoDevice => "desk.wifi.join.no_device",
        JoinOutcome::RadioOff => "desk.wifi.join.radio_off",
        JoinOutcome::NotFound => "desk.wifi.join.not_found",
        JoinOutcome::PasswordNeeded => "desk.wifi.join.password_needed",
        JoinOutcome::BadPassword => "desk.wifi.join.bad_password",
        JoinOutcome::WrongPassword => "desk.wifi.join.wrong_password",
        JoinOutcome::Unsupported => "desk.wifi.join.unsupported",
        JoinOutcome::Refused => "desk.wifi.join.refused",
        JoinOutcome::Timeout => "desk.wifi.join.timeout",
        JoinOutcome::Busy => "desk.wifi.join.busy",
        JoinOutcome::Failed => "desk.wifi.join.failed",
    }
}

/// Catalog key of the Wi-Fi tile's line while it is on but not connected.
pub fn phase_key(phase: WifiPhase) -> Option<&'static str> {
    Some(match tile_phase(phase)? {
        TilePhase::Scanning => "desk.wifi.phase.scanning",
        TilePhase::Joining => "desk.wifi.phase.joining",
        TilePhase::Address => "desk.wifi.phase.address",
        TilePhase::Disconnected => "desk.wifi.phase.disconnected",
    })
}

/// The VPN is switched on: up, connecting, or it could not start (pressing the tile switches it off again).
pub fn vpn_on(vpn: &VpnState) -> bool {
    vpn.active.is_some() || matches!(vpn.status, VpnStatus::Up | VpnStatus::Connecting)
}

/// Why the VPN cannot be used (catalog key), or `None`.
pub fn vpn_reason(vpn: &VpnState) -> Option<&'static str> {
    if vpn.available {
        return None;
    }
    Some(match vpn.unavailable {
        Some(VpnUnavailable::NoTun) => "desk.reason.vpn_no_tun",
        Some(VpnUnavailable::NoRight) | None => "desk.reason.vpn_no_right", // physical: a right, not a side
    })
}

/// Catalog key of the VPN tile's state line.
pub fn vpn_key(vpn: &VpnState) -> &'static str {
    match vpn.status {
        VpnStatus::Up => "desk.vpn.up",
        VpnStatus::Connecting => "desk.vpn.connecting",
        VpnStatus::Failed => "desk.vpn.failed",
        VpnStatus::Off if vpn.profiles.is_empty() => "desk.vpn.none",
        VpnStatus::Off => "desk.state.off",
    }
}

#[cfg(test)]
#[path = "wifi_tests.rs"]
mod tests;
