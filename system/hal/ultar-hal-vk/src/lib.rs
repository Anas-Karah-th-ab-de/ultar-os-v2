//! # ultar-hal-vk – Vulkan-Rechen-HAL des Rechenwegs
//!
//! **Bereich:** System-HAL (Bereich 3). Der Rechenweg (`system/services/ultar-infer`) sieht kein
//! `unsafe` und keinen rohen Vulkan-Griff; alles, was Vulkan oder eine Dateieinblendung direkt anfasst,
//! liegt hier:
//!
//! | Modul | Was |
//! |---|---|
//! | [`ctx`] | Instanz, Geraet, eine Compute-Queue, Faehigkeiten ([`Ctx`], [`Info`]) |
//! | [`buffer`] | Geraetepuffer mit Geraeteadresse, dauerhaft eingeblendet ([`Buffer`]) |
//! | [`pipeline`] | Rechenkerne aus SPIR-V, Spezialisierungskonstanten, feste Subgruppengroesse ([`Kernel`]) |
//! | [`cmd`] | Befehlspuffer aufzeichnen, abschicken, mit Fence + Timeout warten, Zeitstempel ([`Recorder`]) |
//! | [`map`] | Einblendung einer Datei (nur lesen oder privat) ([`Mapping`]) |
//! | [`import`] | Fenster einer Einblendung ohne Kopie als Vulkan-Speicher (`VK_EXT_external_memory_host`) |
//!
//! ## Was die sichere Schnittstelle zusichert – und was nicht
//!
//! - Jeder Vulkan-Griff gehoert genau einem Rust-Wert und wird in dessen `Drop` freigegeben; Instanz und
//!   Geraet leben, bis der letzte Puffer/Kern/Recorder weg ist (`Arc<Dev>`).
//! - Ein [`Recorder`] haelt alle Kerne und Puffer, die er aufgezeichnet hat (Dispatch, Fuellen, Kopieren),
//!   bis zur naechsten Aufzeichnung fest und wartet vor dem Freigeben auf seine Fence.
//! - Prozessorzugriffe auf eingeblendeten Speicher sind bereichsgeprueft; gelesen werden nur Typen ohne
//!   ungueltige Bitmuster und ohne Polster ([`Pod`]), geschrieben nur Typen ohne Polsterbytes ([`NoUninit`]).
//! - Ein importiertes Fenster haelt seine Einblendung fest ([`Mapping`] in einem `Arc`).
//! - **Grenze:** Kerne bekommen Geraeteadressen (u64) in Push-Konstanten. Was ein Kern an diesen Adressen
//!   liest oder schreibt, prueft weder Vulkan noch Rust; eine falsche Adresse ist ein Fehler im Kern bzw. im
//!   Aufrufer (Geraetefehler), wie bei jedem Grafikprogramm. Die Adressen gehoeren zu Puffern, die der
//!   Aufrufer am Leben haelt, solange ein Befehlspuffer sie benutzt.

#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![warn(missing_docs)]

pub mod buffer;
pub mod cmd;
pub mod ctx;
pub mod import;
pub mod map;
pub mod pipeline;

pub use buffer::{Buffer, MemKind};
pub use bytemuck::{NoUninit, Pod};
pub use cmd::{CopyRegion, Push, Recorder};
pub use ctx::{Ctx, Dev, Info, VkError, VkResult};
pub use import::HostWindow;
pub use map::Mapping;
pub use pipeline::Kernel;
