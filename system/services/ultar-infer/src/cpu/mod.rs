//! CPU-Referenzweg (f32, langsam, genau) – Massstab fuer die Grafik-Kerne.

pub mod forward;
pub mod ops;

pub use forward::{top_k, CpuModel};
