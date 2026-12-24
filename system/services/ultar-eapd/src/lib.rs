//! # ultar-eapd – the sign-in to a network, in a process of its own
//!
//! **Area:** network (OFFEN-PLAN 8.5). A network with 802.1X asks for a name and a password – or a
//! certificate – before it lets a device in. Whoever stands behind the access point speaks TLS with
//! this device first and is checked only then: the code that reads it (`ultar-eap`, `rustls`) sees
//! bytes of a stranger, with the person's password in its memory. So it does not run in the network
//! service, which may change addresses and routes, but here: own user, no kernel right, no internet
//! socket, no file. It starts when the network service asks and ends when nobody has asked for a
//! while.
//!
//! ```text
//! switch / access point  --EAPOL-->  ultar-netd  --bus: eap.packet-->  ultar-eapd (ultar-eap)
//! ```
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod service;

pub use service::{problem, profile, EapService};
