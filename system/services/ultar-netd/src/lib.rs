//! `ultar-netd` – the network service of Ultar OS (area 4, system services).
//!
//! Publishes `net.state` (retained): the wired link and its speed, the Wi-Fi interface
//! and its radio, airplane mode; every wired interface and the Wi-Fi interface on their own
//! (name, MAC, driver, address, router, DNS, speed, state, [`wired`]) and whether the
//! internet is reachable ([`internet`]); and `net.wifi` (retained): the Wi-Fi connection with
//! its address and DNS. Switches the Wi-Fi radio and airplane mode through the
//! kernel's radio switches (HAL [`ultar_hal_linux::rfkill`]); a hardware switch is
//! reported, never overridden. The wanted state is kept in a checked file and restored
//! at start.
//!
//! Wi-Fi networks ([`wifi`]): scan, join open and WPA2-Personal networks with the
//! service's own supplicant (nl80211 through `ultar-hal-netlink`, the 4-way handshake
//! of `ultar-netproto`), DHCP, DNS (`resolv.conf` below `--run`), saved networks (key
//! only, 0600) and automatic reconnection. WPA3-only and enterprise networks are listed
//! but not joined. Where the kernel has no Wi-Fi (the Ultar kernel today) the service
//! says so: `wifi_present: false`, calls answer `NoDevice`.
//!
//! The kernel's barrier ([`firewall`]): `net.firewall` (retained), read from the kernel's
//! report, for ultar-init's `security.state`.
//!
//! Wired interfaces: on the Ultar kernel the kernel holds the DHCP lease (renewed at T1,
//! asked again after the cable comes back) and takes fixed addresses (`net.set_ipv4`, kept
//! below `--state` and given back after a restart); their name servers go to `resolv.conf`
//! after the VPN's and Wi-Fi's. A change from Settings comes on trial (`net.try_ipv4`): it is
//! taken back after 15 s unless kept (`net.keep_ipv4`), see `net.ipv4_trial`.
//!
//! Sharing the internet ([`hotspot`]): the devices behind a cable of this one get addresses, names
//! and its way out (`net.set_hotspot`, `net.hotspot`).
//!
//! IPv6 ([`ipv6`]): the kernel is switched by the setting `network.ipv6` (off by default); fixed
//! addresses (`net.set_ipv6`), its name servers in `resolv.conf`, its state as `net.ipv6`.
//!
//! Hidden networks are joined by name (`net.join_hidden`: the scan probes for the name) and
//! each saved network can be left out of the automatic reconnection (`net.set_auto_connect`,
//! `net.saved`).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod cable;
pub mod calls;
mod calls_saved;
pub mod chip;
pub mod choice;
pub mod dns;
pub mod firewall;
pub mod guard;
pub mod hotspot;
pub mod internet;
pub mod ipv6;
pub mod metric;
pub mod names;
pub mod rate;
pub mod rules;
pub mod service;
pub mod sign_in;
pub mod time;
pub mod wifi;
pub mod wifi_cards;
pub mod wired;

pub use service::{AppIds, NetService};
