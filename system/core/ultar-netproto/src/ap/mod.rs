//! The access point of a hotspot (OFFEN-PLAN 8.1, 4.3f): the frames ([`frame`]), what each station
//! may do ([`host`]) and which channel is quiet ([`channel`]). No sockets, no clock: the caller
//! hands in what the driver heard and does what comes back; the signing in is [`crate::wpa`].

pub mod channel;
pub mod frame;
pub mod host;

pub use frame::{Beacon, Network, Speed, Wish};
pub use host::{Act, Host, Member};
