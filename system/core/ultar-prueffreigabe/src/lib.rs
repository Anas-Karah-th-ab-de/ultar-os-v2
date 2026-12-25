//! The gate of the test mode for one's own applications (OFFEN-PLAN 5.16).
//!
//! Before anything of a test leaves this device, it asks here. The gate knows one [`Grant`]: the
//! targets, addresses and ports a person confirmed, the pace, the number of requests and the
//! time. It answers yes or no and writes every answer down; it opens no connection itself and
//! contains no testing tool.
//!
//! * **No grant, no network.** [`Gate::closed`] refuses every address: then only source text and
//!   local files are looked at.
//! * **Every look-up is checked again.** A name counts only together with the addresses it leads
//!   to **now**; one address outside the grant refuses the request (a name that points somewhere
//!   else after the approval, DNS rebinding). The connection goes to the address in the
//!   [`Permit`], never to the name.
//! * **Every redirect is a new target** ([`Gate::redirect`]): it passes the same check or ends.
//! * **Stop is for good.** [`Stop`] ends the grant from any thread, at once; a new test needs a
//!   new approval.
//! * **No journal, no request.** A decision that cannot be written down is a no.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod gate;
pub mod grant;
pub mod place;

pub use gate::{Denied, Entry, Gate, Journal, Permit, Stop, Verdict};
pub use grant::{Bad, Draft, Grant, Net, Target};
pub use place::Place;
