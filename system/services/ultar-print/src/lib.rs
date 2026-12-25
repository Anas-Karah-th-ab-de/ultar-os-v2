//! # ultar-print – printing to printers in the local network
//!
//! **Area:** system service (`ultar-printd`, identity `system.printd`, user 854,
//! `docs/archiv/integration/ultar-print.md`, OFFEN-PLAN 11.20). Printers that speak IPP Everywhere
//! (driverless, PWG 5100.14) – nearly every network printer of the last years – are added by
//! their address and used with PDF or PWG raster as the job's format:
//!
//! 1. an app asks to add a printer (`print.add`): only an address in the local network
//!    ([`address`]), only after the person's yes in the system dialog (`sysdialog.print`),
//!    and only when an IPP printer answers there (`Get-Printer-Attributes`, [`ipp`]);
//! 2. an app prints (`print.print`) with one descriptor that carries the data: the person
//!    says yes in the system dialog (app, document, printer, pages, copies), then the data
//!    goes to the printer as it is read (`Print-Job`, chunked HTTP, [`http`]) – encrypted
//!    (IPPS) and only to the key the printer had when it was added, wherever it can.
//!
//! The service never parses a document: the app that already read it in its cell hands over
//! PDF or the raster it drew (`ultar_office::pwg`). It is the only process that may reach a
//! printer for an app (apps have no network), and it reaches nothing but the printers the
//! person added.
//!
//! * [`address`] – typed addresses, the local-network check;
//! * [`discover`] – printers that answer in the home network (mDNS/DNS-SD, only asking);
//! * [`ipp`] – the IPP encoding;
//! * [`http`] – the HTTP POST under it;
//! * [`tls`] – the encrypted way, to a printer known by its key;
//! * [`describe`] – what a printer says it can;
//! * [`store`] – the kept printers, each with its key;
//! * [`service`] – the bus side, `work` what it does beside its loop.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod address;
pub mod describe;
pub mod discover;
pub mod http;
pub mod ipp;
pub mod service;
pub mod store;
pub mod tls;
pub mod wishes;
mod work;

pub use service::PrintService;
