//! `ultar-apptestd` – the test mode for one's own applications (OFFEN-PLAN 5.16,
//! `docs/archiv/integration/ultar-prueffreigabe.md`).
//!
//! A person names an application of theirs; an administrator sees its name, its addresses and
//! ports and the limits in the system dialog and confirms with their password. Then a tool looks
//! at the open ports and at what the web pages give away – with requests that change nothing: no
//! password is tried, nothing is written, no hole is used.
//!
//! Two programs, so that neither has all of it:
//!
//! * the **service** ([`service`], [`run`]) holds the approval, the gate
//!   (`ultar-prueffreigabe`), the journal and every connection. It looks each name up again,
//!   connects only to the address the gate gave, and understands none of the bytes it passes on.
//! * the **cell** ([`cell`], `ultar-apptest-cell`) reads the answers from outside. It has no
//!   network, no files, no kernel rights and one descriptor: the socket to the service, over
//!   which it asks for each connection ([`wire`]).
//!
//! An application on the internet is tested only when it shows the person's code
//! (`/.well-known/ultar-test.txt`): whoever cannot put a file there does not own it.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod cell;
mod journal;
pub mod plan;
pub mod run;
pub mod service;
pub mod wire;
mod words;

pub use service::AppTest;
