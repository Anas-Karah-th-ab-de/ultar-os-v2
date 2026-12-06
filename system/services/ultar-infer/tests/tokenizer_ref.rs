//! Abgleich des Tokenizers mit `llama-tokenize --ids` (Referenzdateien in tests/data, erzeugt von
//! tools/tokref.sh). Laeuft nur, wenn das Modell vorhanden ist (Pfad: ULTAR_MODEL oder Standardpfad).

use std::path::{Path, PathBuf};

use ultar_infer::gguf::Gguf;
use ultar_infer::model::{LayerKind, ModelDesc};
use ultar_infer::tokenizer::Tokenizer;

fn model_path() -> Option<PathBuf> {
    let p = std::env::var("ULTAR_MODEL")
        .unwrap_or_else(|_| "/opt/udl/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf".to_string());
    let p = PathBuf::from(p);
    p.exists().then_some(p)
}

fn parse_ids(s: &str) -> Vec<u32> {
    s.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .filter(|t| !t.trim().is_empty())
        .map(|t| t.trim().parse().unwrap())
        .collect()
}

#[test]
fn tokenizer_matches_llama() {
    let Some(mp) = model_path() else {
        eprintln!("Modell fehlt – Test uebersprungen");
        return;
    };
    let g = Gguf::open(&mp).unwrap();
    let tok = Tokenizer::from_gguf(&g).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut n = 0;
    for i in 0.. {
        let tf = dir.join(format!("tok_{i}.txt"));
        if !tf.exists() {
            break;
        }
        let text = std::fs::read_to_string(&tf).unwrap();
        let want = parse_ids(&std::fs::read_to_string(dir.join(format!("tok_{i}.ids"))).unwrap());
        let got = tok.encode(&text, true);
        assert_eq!(got, want, "Text {i}: {text:?}");
        // Rueckweg: Dekodieren ergibt den Text (Sondertoken mit Text)
        assert_eq!(tok.decode(&got, true), text, "decode {i}");
        n += 1;
    }
    assert!(n >= 5, "zu wenige Referenztexte ({n})");
}

#[test]
fn model_desc_qwen35moe() {
    let Some(mp) = model_path() else {
        return;
    };
    let g = Gguf::open(&mp).unwrap();
    let d = ModelDesc::from_gguf(&g).unwrap();
    assert_eq!(d.n_layer, 40);
    assert_eq!(d.mtp.len(), 1);
    assert_eq!(d.n_embd, 2048);
    assert_eq!(d.attn.head_dim, 256);
    assert_eq!(d.n_vocab, 248320);
    assert_eq!(d.ssm.conv_channels(), 8192);
    let full: Vec<usize> = d
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::FullAttention)
        .map(|l| l.index)
        .collect();
    assert_eq!(full, vec![3, 7, 11, 15, 19, 23, 27, 31, 35, 39]);
}
