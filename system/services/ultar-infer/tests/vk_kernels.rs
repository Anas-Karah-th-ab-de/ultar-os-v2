//! Grafik-Kerne gegen die CPU-Referenz (echte Tensoren). Wird uebersprungen, wenn kein
//! Vulkan-Geraet oder kein Modell vorhanden ist. Modell: `ULTAR_MODEL` oder Standardpfad auf .12.

use std::path::PathBuf;

use ultar_infer::gguf::Gguf;
use ultar_infer::vk::{check, Weights};

fn model() -> Option<PathBuf> {
    let p = std::env::var("ULTAR_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| "/opt/udl/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf".into());
    p.exists().then_some(p)
}

#[test]
fn kernels_match_cpu() {
    let Some(path) = model() else {
        eprintln!("uebersprungen: Modell fehlt");
        return;
    };
    let ctx = match ultar_infer::vk::open() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("uebersprungen: {e}");
            return;
        }
    };
    let g = Gguf::open(&path).expect("Modell");
    let w = Weights::load(&ctx, &g, &path).expect("Gewichte");
    let res = check::run_all(&ctx, &g, &w).expect("Pruefung");
    let bad: Vec<_> = res.iter().filter(|r| !r.ok).collect();
    assert!(bad.is_empty(), "Abweichungen: {bad:#?}");
}
