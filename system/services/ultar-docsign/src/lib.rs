//! # ultar-docsign – signing documents with the person's own key
//!
//! **Area:** system service (`ultar-docsignd`, identity `system.docsignd`, user 853,
//! `docs/archiv/integration/ultar-docsign.md`, OFFEN-PLAN 11.3). The PDF reader prepares the
//! signature in the document (an incremental update with a signature field and the byte
//! range left open, `ultar-office` `pdfedit::sign`) and sends this service only the
//! SHA-256 of the covered bytes. The service
//!
//! 1. asks the person in front in the system dialog (`sysdialog.doc_sign`: which app,
//!    which document, in which name) – without their yes nothing is signed;
//! 2. makes their key at the first yes (ECDSA P-256 from the system's random source,
//!    self-signed certificate in their shown name) and keeps it in its own directory;
//! 3. answers with the CMS signature (PAdES baseline B-B, [`cms`]).
//!
//! The key never leaves the service: the app that reads untrusted PDF files holds no
//! secret, and an app may only ask (bus policy: `app.pdf`).
//!
//! * [`der`] – the DER encodings;
//! * [`cert`] – the self-signed certificate;
//! * [`cms`] – the CMS `SignedData`;
//! * [`keys`] – the keys per person;
//! * [`service`] – the bus side.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod cert;
pub mod cms;
pub mod der;
pub mod keys;
pub mod service;

pub use keys::Keys;
pub use service::DocSignService;
