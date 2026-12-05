//! Ultar Rechenweg (`ultar-infer`) – eigener Inferenzweg statt llama.cpp.
//!
//! Plan: Projekt-Dokument `claude/RECHENWEG-PLAN.md`, Fachdokument: `docs/integration/ultar-infer.md`.
//! Laeuft unveraendert unter Linux und auf dem Ultar-Kern (Linux-ABI): keine Abhaengigkeit von
//! Mehrkern-Threads eines Programms, kein AVX-Zwang, Warten auf die Grafik nur ueber Fences (kein Dauerpollen).

pub mod cpu;
pub mod gguf;
pub mod gpu;
pub mod model;
pub mod quant;
pub mod tokenizer;
pub mod vk;
