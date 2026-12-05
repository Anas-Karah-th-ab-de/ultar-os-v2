//! `ultar-netui` – the Wi-Fi model shared by every surface (area 5, plan UI-UMBAU B1, rule
//! L1 "one function, one place, one logic"): the desktop's quick settings, the Settings app
//! and later the phone, the installer and the lock screen decide alike what the network
//! service (`net.networks/join/disconnect/forget/known`, topics `net.state`, `net.wifi`)
//! reported and what a click does. Each surface brings its own view and its own words: this
//! crate returns plain enums, never catalog keys, and holds no password – a typed password
//! goes from the field straight into the one `net.join` call. The form of a fixed IPv4
//! address is checked here too ([`ipv4`]), so every surface says the same at the same field.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod ipv4;
pub mod join;
pub mod page;
pub mod wifi;

pub use ipv4::{static_config, Ipv4Field, Ipv4Form, Ipv4Problem};
pub use join::{HiddenProblem, Joined, Joining, HIDDEN_SECURITY};
pub use page::{connected_name, wifi_page, wifi_summary, WifiPage, WifiSummary};
pub use wifi::{NetworkClick, NetworkLine, TilePhase, Wifi};
