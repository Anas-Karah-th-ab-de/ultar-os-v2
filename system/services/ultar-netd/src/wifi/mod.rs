//! Wi-Fi networks: scanning, joining open, WPA2-Personal and WPA3-Personal (SAE) networks with the
//! service's own supplicant (`ultar_netproto::wpa`), DHCP and DNS, saved
//! networks and automatic reconnection.
//!
//! [`core::WifiCore`] is the logic (no threads, time given in ms);
//! [`worker`] runs it on its own thread next to the kernel sockets, because
//! the handshake must answer the access point within its timeouts, and tells
//! the service loop when the connection changes.

pub mod choose;
pub mod core;
pub mod driver;
mod flags;
mod join;
mod link;
mod sae_join;
pub mod saved;
pub mod worker;

pub use self::core::{Command, Joined, ScanAnswer, Seen, WifiCore};
