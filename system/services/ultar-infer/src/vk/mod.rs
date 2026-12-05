//! Vulkan-Rechnung fuer die Grafik (Agent B).
//!
//! Die Vulkan-Schicht selbst (Geraet, Puffer, Rechenkerne, Befehlspuffer, Import der Einblendung) liegt
//! in der HAL-Crate `ultar-hal-vk` (`system/hal/ultar-hal-vk`); hier wird sie nur benutzt – ohne `unsafe`.
//!
//! Aufbau:
//! - [`ctx`], [`buffer`], [`pipeline`], [`cmd`]: aus `ultar-hal-vk` (Geraet, Puffer mit Geraeteadresse,
//!   Rechenkerne aus SPIR-V, Befehlspuffer mit Fence + Timeout und Zeitstempeln).
//! - [`weights`]: Modellgewichte ohne Kopie (`VK_EXT_external_memory_host` auf die mmap), Ersatz: Kopie.
//! - [`kernels`]: fertige Operationen (Matvec, MoE, Router, RMSNorm, ...), zeichnen in einen [`Recorder`] auf.
//! - [`bench`], [`check`]: Bandbreitentest, Mikro-Bench, Pruefung gegen die CPU-Referenz.
//!
//! Alle Kerne bekommen Geraeteadressen (u64) in Push-Konstanten – es gibt keine Deskriptorsaetze.

use std::sync::Arc;

pub mod bench;
pub mod check;
pub mod kernels;
pub mod kernels_seq;
pub mod tokbench;
pub mod weights;

pub use ultar_hal_vk::{buffer, cmd, ctx, pipeline};

pub use buffer::{Buffer, MemKind};
pub use cmd::{CopyRegion, Push, Recorder};
pub use ctx::{Ctx, Dev, Info, VkError, VkResult};
pub use kernels::{EltOp, Kernels, QAct};
pub use pipeline::Kernel;
pub use weights::{LoadMode, WRef, Weights};

/// Eingebettete SPIR-V-Module (von `build.rs` erzeugt)
pub mod spv {
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}

pub(crate) fn verr<T>(m: impl Into<String>) -> VkResult<T> {
    Err(VkError(m.into()))
}

/// Oeffnet das Vulkan-Geraet (Anwendungsname `ultar-infer`)
pub fn open() -> VkResult<Ctx> {
    Ctx::new(c"ultar-infer")
}

/// Baut den eingebetteten Kern `name` (SPIR-V aus `build.rs`)
pub(crate) fn kernel(
    dev: &Arc<Dev>,
    name: &str,
    local: u32,
    subgroup: u32,
    spec: &[u32],
    push: u32,
) -> VkResult<Kernel> {
    let spv = spv::spirv(name).ok_or_else(|| VkError(format!("Kern {name} nicht eingebettet")))?;
    Kernel::new(dev, name, spv, local, subgroup, spec, push)
}
