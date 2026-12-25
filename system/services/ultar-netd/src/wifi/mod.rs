//! Wi-Fi networks: scanning, joining open, WPA2-Personal, WPA3-Personal (SAE) and enterprise
//! (802.1X) networks with the service's own supplicant (`ultar_netproto::wpa`), DHCP and DNS,
//! saved networks and automatic reconnection.
//!
//! [`core::WifiCore`] is the logic (no threads, time given in ms);
//! [`worker`] runs it on its own thread next to the kernel sockets, because
//! the handshake must answer the access point within its timeouts, and tells
//! the service loop when the connection changes. [`care`] is what the cards do beside that: save
//! power, keep to the rules of the country.

pub mod cards;
mod cards_host;
pub mod care;
pub mod choose;
pub mod core;
pub mod driver;
mod flags;
mod handshake;
pub mod host;
mod join;
mod link;
pub mod roam;
mod sae_join;
pub mod saved;
mod saved_sign_in;
pub mod sign_in;
pub mod worker;

pub use self::cards::{Card, Cards};
pub use self::cards_host::{HostMaker, Hosting};
pub use self::core::{Command, Joined, ScanAnswer, Seen, WifiCore};
