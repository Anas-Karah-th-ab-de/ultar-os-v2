//! Vulkan-Laufzeit fuer die Grafik-Rechnung (Agent B).
//!
//! Aufbau:
//! - [`ctx`]: Instanz, Geraet, eine Compute-Queue, Faehigkeiten ([`Ctx`]).
//! - [`buffer`]: Gerätepuffer mit Geraeteadresse (Buffer Device Address), vom Prozessor einsehbar.
//! - [`pipeline`]: Rechenkerne aus eingebettetem SPIR-V, Spezialisierungskonstanten, feste Subgruppengroesse.
//! - [`cmd`]: Befehlspuffer aufzeichnen, abschicken, mit Fence + Timeout warten, Zeitstempel.
//! - [`weights`]: Modellgewichte ohne Kopie (`VK_EXT_external_memory_host` auf die mmap), Ersatz: Kopie.
//! - [`kernels`]: fertige Operationen (Matvec, MoE, Router, RMSNorm, ...), zeichnen in einen [`Recorder`] auf.
//! - [`bench`], [`check`]: Bandbreitentest, Mikro-Bench, Pruefung gegen die CPU-Referenz.
//!
//! Alle Kerne bekommen Geraeteadressen (u64) in Push-Konstanten – es gibt keine Deskriptorsaetze.

pub mod bench;
pub mod buffer;
pub mod check;
pub mod cmd;
pub mod ctx;
pub mod kernels;
pub mod kernels_seq;
pub mod pipeline;
pub mod tokbench;
pub mod weights;

pub use buffer::{Buffer, MemKind};
pub use cmd::{Push, Recorder};
pub use ctx::{Ctx, Dev, Info, VkError, VkResult};
pub use kernels::{EltOp, Kernels, QAct};
pub use pipeline::Kernel;
pub use weights::{LoadMode, WRef, Weights};

/// Eingebettete SPIR-V-Module (von `build.rs` erzeugt)
pub mod spv {
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}
