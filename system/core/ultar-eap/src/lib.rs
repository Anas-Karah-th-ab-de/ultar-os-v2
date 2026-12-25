//! # ultar-eap – signing in to a network with 802.1X
//!
//! **Area:** network, protocol part (pure logic; OFFEN-PLAN 8.5). A company's cable or Wi-Fi opens
//! only after the device has shown who it is to a server behind the switch or access point. This
//! crate is the device's side of that conversation: [`Peer`] takes the server's packets and says
//! what to answer, until there is a key or a reason why not.
//!
//! * EAP-TLS (RFC 5216, RFC 9190), PEAP with MS-CHAPv2 (MS-PEAP, with the binding to the tunnel),
//!   EAP-TTLS with PAP or MS-CHAPv2 (RFC 5281); TLS 1.2 and 1.3 (RFC 9427) from `rustls`;
//! * **the server's certificate is always checked** ([`Trust`]): against the operator's certificate
//!   or the public authorities, with dates and name. A profile without either cannot be made, and
//!   there is no answer "go on anyway";
//! * nothing is sent about the person before the tunnel stands: the outer name is `anonymous`.
//!
//! It opens no file and no socket: the service `ultar-eapd` runs it without any right and without a
//! network, `ultar-netd` carries the packets.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod avp;
pub mod mschap;
pub mod packet;
mod peap;
mod peer;
mod profile;
mod ttls;
mod tunnel;
mod verify;

pub use peer::{Key, Peer, Step};
pub use profile::{Method, Profile, Reason, Trust};

/// Fills a buffer with random bytes; `false`: there are none.
pub type Random = Box<dyn FnMut(&mut [u8]) -> bool + Send>;
