//! Vorwaertsrechnung auf der Grafik (Agent C): Decode-Schritt als ein vorab aufgezeichneter Befehlspuffer,
//! Prefill in Bloecken, Erzeugen (`gen`), Messung im Format von llama-bench (`bench`), Pruefung gegen die
//! CPU-Referenz (`gcheck`), MTP-Spekulation (`spec`). Siehe ``docs/archiv/integration/ultar-infer.md` (Prüfung, Teil C)`.

pub mod cli;
pub mod model;
pub mod run;
pub mod spec;
pub mod stream;

pub use model::{GpuModel, Key, Opts, Out, MAXN, WIDE};
