//! ultar-llm – lokales Sprachmodell als Dienst im Rust-Kern von Ultar OS (Handy und Desktop).
//! Doku: docs/archiv/legacy/LLM-DIENST.md

pub mod client;
pub mod config;
pub mod cpubuild;
pub mod engine;
pub mod gpubuild;
pub mod guide;
pub mod http;
#[cfg(feature = "infer")]
pub mod infer;
#[cfg(feature = "llama")]
pub mod llama;
pub mod models;
pub mod place;
pub mod platform;
pub mod sample;
pub mod service;
pub mod thoughts;
