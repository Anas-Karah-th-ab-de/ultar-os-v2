//! Ultar Rechenweg (`ultar-infer`) – eigener Inferenzweg statt llama.cpp.
//!
//! Plan: Projekt-Dokument `claude/RECHENWEG-PLAN.md`, Fachdokument: `docs/archiv/integration/ultar-infer.md`.
//! Laeuft unveraendert unter Linux und auf dem Ultar-Kern (Linux-ABI): keine Abhaengigkeit von
//! Mehrkern-Threads eines Programms, kein AVX-Zwang, Warten auf die Grafik nur ueber Fences (kein Dauerpollen).

// alles unsafe (Vulkan, Einblendung) liegt in der HAL-Crate ultar-hal-vk
#![forbid(unsafe_code)]

pub mod cpu;
pub mod gguf;
pub mod gpu;
pub mod model;
pub mod quant;
pub mod tokenizer;
pub mod vk;
