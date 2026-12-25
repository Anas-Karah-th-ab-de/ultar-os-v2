//! `ultar-contactsd` – the contacts service of Ultar OS (area 4, system services;
//! `docs/archiv/integration/ultar-contactsd.md`).
//!
//! Keeps the contacts of each person in a checked state file (`<dir>/<name>.contacts`,
//! atomic, CRC-32, at most 2000 contacts) and answers for the person in front
//! (`session.state`): `contacts.list` (pages, by name), `contacts.get`, `contacts.add`,
//! `contacts.update`, `contacts.remove`. `contacts.changed` tells followers to ask again.
//! A change is answered "done" only after it is on disk. A damaged file is never
//! overwritten: that person's contacts answer `Unavailable` until it is repaired.
//!
//! Contacts are personal data. The service hands them to whoever the bus policy lets
//! call it and to nobody else; it has no file, socket or right besides its bus
//! connection and its directory.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod book;
pub mod service;

pub use book::Book;
pub use service::ContactsService;
