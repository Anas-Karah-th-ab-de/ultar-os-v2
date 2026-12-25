//! Der Katalog der Modelle und die Vorgabe je Gerät (OFFEN-PLAN 5.1a).

use crate::platform::{Kind, Profile};
use serde::Serialize;
use std::path::Path;

/// Ein Modell im Katalog
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    /// Wofür: Gespräch/Werkzeuge bzw. Bilder
    pub role: &'static str,
    pub vision: bool,
    /// Hugging Face: Repo und Datei (GGUF), Projektor-Datei für Bilder
    pub hf_repo: &'static str,
    pub hf_file: &'static str,
    pub hf_mmproj: &'static str,
    /// Ollama-Bibliothek, z. B. "qwen3:1.7b" (leer = nicht dort)
    pub ollama: &'static str,
    /// Größe der Modelldatei (ungefähr, MB) und benötigter Arbeitsspeicher insgesamt (MB): bei den gemessenen
    /// Modellen am laufenden Dienst mit 8192 Token Kontext abgelesen, sonst geschätzt
    pub size_mb: u64,
    pub ram_mb: u64,
    pub langs: &'static str,
    pub note: &'static str,
    /// Lizenz; empfohlen wird nur, was unter Apache-2.0 oder MIT steht
    pub license: &'static str,
    /// SHA-256 der Modelldatei, die hier gemessen wurde (leer: es gilt die Angabe der Quelle)
    pub sha256: &'static str,
}

/// Die Modelle, die man mit einem Wort laden kann (Dateinamen am 22.11.2026 auf Hugging Face/Ollama nachgesehen).
/// Empfohlen werden nur die gemessenen ([`MEASURED`]). Bilder: Projektor (mmproj) aus ggml-org, passend zu
/// llama.cpp-mtmd.
pub const CATALOG: &[Entry] = &[
    Entry {
        id: "qwen3-0.6b",
        name: "Qwen3 0.6B",
        role: "chat",
        vision: false,
        hf_repo: "unsloth/Qwen3-0.6B-GGUF",
        hf_file: "Qwen3-0.6B-Q4_K_M.gguf",
        hf_mmproj: "",
        ollama: "qwen3:0.6b",
        size_mb: 400,
        ram_mb: 900,
        langs: "ar en de +100",
        note: "fast, simple commands",
        license: "Apache-2.0",
        sha256: "",
    },
    Entry {
        id: "qwen3-1.7b",
        name: "Qwen3 1.7B",
        role: "chat",
        vision: false,
        hf_repo: "unsloth/Qwen3-1.7B-GGUF",
        hf_file: "Qwen3-1.7B-Q4_K_M.gguf",
        hf_mmproj: "",
        ollama: "qwen3:1.7b",
        size_mb: 1107,
        ram_mb: 2900,
        langs: "ar en de +100",
        note: "helper on the processor, 6 GB+",
        license: "Apache-2.0",
        sha256: "b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897",
    },
    Entry {
        id: "qwen3-4b",
        name: "Qwen3 4B",
        role: "chat",
        vision: false,
        hf_repo: "unsloth/Qwen3-4B-GGUF",
        hf_file: "Qwen3-4B-Q4_K_M.gguf",
        hf_mmproj: "",
        ollama: "qwen3:4b",
        size_mb: 2500,
        ram_mb: 3600,
        langs: "ar en de +100",
        note: "smart, phones with 8 GB+",
        license: "Apache-2.0",
        sha256: "",
    },
    Entry {
        id: "qwen3-8b",
        name: "Qwen3 8B",
        role: "chat",
        vision: false,
        hf_repo: "unsloth/Qwen3-8B-GGUF",
        hf_file: "Qwen3-8B-Q4_K_M.gguf",
        hf_mmproj: "",
        ollama: "qwen3:8b",
        size_mb: 5000,
        ram_mb: 6500,
        langs: "ar en de +100",
        note: "laptop/PC, 16 GB phones",
        license: "Apache-2.0",
        sha256: "",
    },
    Entry {
        id: "qwen3-30b-a3b",
        name: "Qwen3 30B-A3B (MoE)",
        role: "chat",
        vision: false,
        hf_repo: "unsloth/Qwen3-30B-A3B-GGUF",
        hf_file: "Qwen3-30B-A3B-Q4_K_M.gguf",
        hf_mmproj: "",
        ollama: "qwen3:30b",
        size_mb: 18600,
        ram_mb: 22000,
        langs: "ar en de +100",
        note: "PC/server 32 GB+, fast for its size (3B active)",
        license: "Apache-2.0",
        sha256: "",
    },
    Entry {
        id: "ministral-3-3b",
        name: "Ministral 3 3B",
        role: "chat",
        vision: false,
        hf_repo: "mistralai/Ministral-3-3B-Reasoning-2512-GGUF",
        hf_file: "Ministral-3-3B-Reasoning-2512-Q4_K_M.gguf",
        hf_mmproj: "",
        ollama: "",
        size_mb: 2147,
        ram_mb: 4700,
        langs: "ar en de +8",
        note: "helper on the processor, 8 GB+",
        license: "Apache-2.0",
        sha256: "7e9516cc01a039bb3e2d41227cdf388849bc1c942c4624c84567b1684cd9c0fc",
    },
    Entry {
        id: "qwen3.6-35b-a3b",
        name: "Qwen3.6 35B-A3B (MoE)",
        role: "chat",
        vision: false,
        hf_repo: "unsloth/Qwen3.6-35B-A3B-GGUF",
        hf_file: "Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf",
        hf_mmproj: "",
        ollama: "",
        size_mb: 22854,
        ram_mb: 24000,
        langs: "ar en de +100",
        note: "PC 48 GB+ with graphics (3B active)",
        license: "Apache-2.0",
        sha256: "55983c5a75a1ab969824077b3bb3de4146e82a9234072b48ad4e8f92ad3fe9f1",
    },
    Entry {
        id: "smolvlm2-500m",
        name: "SmolVLM2 500M (vision)",
        role: "vision",
        vision: true,
        hf_repo: "ggml-org/SmolVLM2-500M-Video-Instruct-GGUF",
        hf_file: "SmolVLM2-500M-Video-Instruct-Q8_0.gguf",
        hf_mmproj: "mmproj-SmolVLM2-500M-Video-Instruct-Q8_0.gguf",
        ollama: "",
        size_mb: 540,
        ram_mb: 1100,
        langs: "en",
        note: "sees screen/camera on small phones (English answers)",
        license: "Apache-2.0",
        sha256: "",
    },
    Entry {
        id: "qwen2.5-vl-3b",
        name: "Qwen2.5-VL 3B (vision)",
        role: "vision",
        vision: true,
        hf_repo: "ggml-org/Qwen2.5-VL-3B-Instruct-GGUF",
        hf_file: "Qwen2.5-VL-3B-Instruct-Q4_K_M.gguf",
        hf_mmproj: "mmproj-Qwen2.5-VL-3B-Instruct-Q8_0.gguf",
        ollama: "",
        size_mb: 2700,
        ram_mb: 4200,
        langs: "ar en de +",
        note: "reads screens, documents, Arabic text in images",
        license: "Qwen-Research",
        sha256: "",
    },
    Entry {
        id: "gemma3-4b",
        name: "Gemma 3 4B (vision)",
        role: "vision",
        vision: true,
        hf_repo: "ggml-org/gemma-3-4b-it-GGUF",
        hf_file: "gemma-3-4b-it-Q4_K_M.gguf",
        hf_mmproj: "mmproj-model-f16.gguf",
        ollama: "",
        size_mb: 3300,
        ram_mb: 5000,
        langs: "ar en de +140",
        note: "strong multilingual vision",
        license: "Gemma",
        sha256: "",
    },
    Entry {
        id: "qwen2.5-vl-7b",
        name: "Qwen2.5-VL 7B (vision)",
        role: "vision",
        vision: true,
        hf_repo: "ggml-org/Qwen2.5-VL-7B-Instruct-GGUF",
        hf_file: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf",
        hf_mmproj: "mmproj-Qwen2.5-VL-7B-Instruct-Q8_0.gguf",
        ollama: "",
        size_mb: 5500,
        ram_mb: 8000,
        langs: "ar en de +",
        note: "PC: best screen/document understanding",
        license: "Apache-2.0",
        sha256: "",
    },
];

pub fn find(id: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|e| e.id.eq_ignore_ascii_case(id))
}

/// Grafik für Modelle: NVIDIA (CUDA) / Vulkan-fähige Karte vorhanden?
pub fn gpu() -> Option<String> {
    if Path::new("/dev/nvidia0").exists() {
        return Some("nvidia".into());
    }
    if let Ok(rd) = std::fs::read_dir("/sys/class/drm") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("card") && !n.contains('-') {
                let vendor =
                    std::fs::read_to_string(e.path().join("device/vendor")).unwrap_or_default();
                match vendor.trim() {
                    "0x1002" => return Some("amd".into()),
                    "0x8086" => return Some("intel".into()),
                    "0x10de" => return Some("nvidia".into()),
                    _ => {}
                }
            }
        }
    }
    None
}

/// Womit ein Gerät für den Helfer rechnet. Beides zählt: der Platz und die Zeit je Anfrage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    /// Eine Grafikeinheit rechnet
    Graphics,
    /// Der Prozessor, mit den breiten Befehlen (AVX2 bzw. ARM dotprod): 11–17 s je Anfrage gemessen
    Processor,
    /// Der Prozessor ohne sie: Einlesen vier- bis sechsmal so langsam, über eine Minute je Anfrage
    Slow,
}

/// Modelle für Gespräch und Werkzeuge, die mit den Anfragen des Helfers in drei Sprachen gemessen sind
/// (`ultar-agentd` `modelltest`, Zahlen in docs/technik/helfer.md), das bessere zuerst; `true`: nur mit
/// Grafikeinheit. Empfohlen wird nichts anderes – was hier fehlt, kann man trotzdem selbst wählen.
const MEASURED: [(&str, bool); 3] = [
    ("qwen3.6-35b-a3b", true),
    ("ministral-3-3b", false),
    ("qwen3-1.7b", false),
];

/// Modelle für Bilder unter einer freien Lizenz, das bessere zuerst
const VISION: [&str; 2] = ["qwen2.5-vl-7b", "smolvlm2-500m"];

#[derive(Clone, Debug, Serialize)]
pub struct Recommendation {
    /// Modell für Gespräch und Werkzeuge; None = keines, das hier passt und schnell genug antwortet:
    /// der Helfer versteht dann feste Befehle oder nutzt das Modell eines anderen eigenen Geräts
    pub chat: Option<&'static str>,
    /// Modell für Bilder (Bildschirm, Kamera, mitgebrachte Fotos); None = Gerät zu schwach
    pub vision: Option<&'static str>,
    /// Begründung (englisch, die Oberfläche übersetzt Schlüsselwörter)
    pub why: String,
    pub mem_gb: f64,
    pub cpu: String,
    pub gpu: Option<String>,
}

/// Empfehlung für dieses Gerät. Ob eine Grafikeinheit rechnet, entscheidet dieselbe Frage wie beim Start des
/// Dienstes (`gpubuild::wanted`): die Rechenschnittstelle und ein Prozessor, für den der Bau übersetzt ist.
pub fn recommend(p: &Profile) -> Recommendation {
    let graphics = crate::cpubuild::capable() && ultar_hal_system::render_node_present();
    advise(p, graphics, gpu())
}

fn pace(p: &Profile, graphics: bool) -> Pace {
    let wide = match p.arch {
        "aarch64" => p.simd.contains("dotprod"),
        _ => p.simd.contains("avx2"),
    };
    match (graphics, wide) {
        (true, _) => Pace::Graphics,
        (false, true) => Pace::Processor,
        (false, false) => Pace::Slow,
    }
}

/// Modell, Kontext und Oberfläche müssen gleichzeitig in den Speicher passen: das Modell mit seinem Kontext
/// höchstens 45 % des Speichers am Handy, 60 % am PC (knapp die Hälfte davon ist die Modelldatei, die der Kern
/// jederzeit wieder hergeben kann).
fn advise(p: &Profile, graphics: bool, gpu: Option<String>) -> Recommendation {
    let gb = p.mem_total as f64 / 1e9;
    let share = if p.kind == Kind::Mobile { 0.45 } else { 0.6 };
    let budget_mb = p.mem_total as f64 / 1e6 * share;
    let fits = |id: &str| {
        find(id)
            .filter(|e| e.ram_mb as f64 <= budget_mb)
            .map(|e| e.id)
    };
    let pace = pace(p, graphics);
    let chat = match pace {
        Pace::Slow => None,
        _ => MEASURED
            .iter()
            .filter(|(_, needs)| !needs || pace == Pace::Graphics)
            .find_map(|(id, _)| fits(id)),
    };
    // Bild-Modell: läuft nur bei Bedarf (wird geladen, wenn ein Bild kommt)
    let vision = VISION.iter().find_map(|id| fits(id));
    let mut why = format!("{gb:.1} GB RAM");
    if pace == Pace::Slow {
        why.push_str(", processor without AVX2/dotprod: over a minute per request");
    }
    if let Some(name) = &gpu {
        why.push_str(&format!(", GPU {name}"));
    }
    why.push_str(&format!(", {} cores", p.cpus));
    Recommendation {
        chat,
        vision,
        why,
        mem_gb: (gb * 10.0).round() / 10.0,
        cpu: format!("{} {}", p.arch, p.simd),
        gpu,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(gb: f64, kind: Kind, simd: &str) -> Profile {
        let arch = match kind {
            Kind::Mobile => "aarch64",
            Kind::Desktop => "x86_64",
        };
        Profile {
            kind,
            arch,
            cpus: 8,
            cores: 8,
            big_cpus: vec![6, 7],
            simd: simd.into(),
            mem_total: (gb * 1e9) as u64,
        }
    }

    /// (Gespräch, Bilder) für ein Gerät mit `gb` GB
    type Chosen = (Option<&'static str>, Option<&'static str>);
    fn chosen(gb: f64, kind: Kind, simd: &str, graphics: bool) -> Chosen {
        let r = advise(&profile(gb, kind, simd), graphics, None);
        (r.chat, r.vision)
    }

    #[test]
    fn ohne_grafikeinheit_gibt_der_speicher_das_gemessene_modell() {
        let pc = |gb| chosen(gb, Kind::Desktop, "avx2 fma", false).0;
        assert_eq!(pc(4.0), None);
        assert_eq!(pc(5.6), Some("qwen3-1.7b"));
        assert_eq!(pc(8.2), Some("ministral-3-3b"));
        // auch mit viel Speicher: ein größeres rechnet auf dem Prozessor zu lange
        assert_eq!(pc(96.0), Some("ministral-3-3b"));
        let phone = |gb| chosen(gb, Kind::Mobile, "neon dotprod i8mm", false).0;
        assert_eq!(phone(5.6), None);
        assert_eq!(phone(7.6), Some("qwen3-1.7b"));
        assert_eq!(phone(12.0), Some("ministral-3-3b"));
    }

    #[test]
    fn mit_grafikeinheit_und_viel_speicher_kommt_das_grosse_modell() {
        let pc = |gb| chosen(gb, Kind::Desktop, "avx2 fma", true).0;
        assert_eq!(pc(96.0), Some("qwen3.6-35b-a3b"));
        assert_eq!(pc(32.0), Some("ministral-3-3b"));
    }

    /// Galaxy A30 (ARMv8.0) und PCs ohne AVX2: über eine Minute je Anfrage ist keine Empfehlung
    #[test]
    fn ein_prozessor_ohne_breite_befehle_bekommt_kein_modell_fuer_das_gespraech() {
        let phone = advise(&profile(4.0, Kind::Mobile, "neon"), false, None);
        assert_eq!((phone.chat, phone.vision), (None, Some("smolvlm2-500m")));
        assert!(phone.why.contains("over a minute"), "{}", phone.why);
        assert_eq!(chosen(16.0, Kind::Desktop, "sse4.2", false).0, None);
    }

    /// Die Regeln des Helfers sind rund 3900 Token lang: ein Gerät, dem ein Modell empfohlen wird, muss ihm dafür
    /// auch Platz geben
    #[test]
    fn wo_ein_modell_empfohlen_wird_passen_die_regeln_des_helfers_in_den_kontext() {
        for tenth in 10..=640 {
            for kind in [Kind::Mobile, Kind::Desktop] {
                let p = profile(tenth as f64 / 10.0, kind, "avx2 dotprod");
                let chat = advise(&p, false, None).chat;
                assert!(chat.is_none() || p.auto_ctx() >= 8192, "{kind:?} {tenth}");
            }
        }
    }

    /// Nur Apache-2.0/MIT und nur mit der Prüfsumme der gemessenen Datei
    #[test]
    fn empfohlen_wird_nur_was_frei_und_gemessen_ist() {
        for (id, _) in MEASURED {
            let e = find(id).expect(id);
            assert_eq!((e.license, e.sha256.len(), e.vision), ("Apache-2.0", 64, false), "{id}");
        }
        for id in VISION {
            let e = find(id).expect(id);
            assert_eq!((e.license, e.vision), ("Apache-2.0", true), "{id}");
        }
        for gb in [2.0, 4.0, 8.0, 16.0, 64.0] {
            for kind in [Kind::Mobile, Kind::Desktop] {
                let (chat, vision) = chosen(gb, kind, "avx2 dotprod", true);
                assert!(chat.is_none_or(|c| MEASURED.iter().any(|m| m.0 == c)));
                assert!(vision.is_none_or(|v| VISION.contains(&v)));
            }
        }
    }
}
