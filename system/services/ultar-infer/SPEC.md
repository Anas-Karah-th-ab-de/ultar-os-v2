# ultar-infer – Arbeitsregeln und Modellbeschreibung (für alle Agenten verbindlich)

Ziel: llama.cpp vollständig ablösen. Erstes Modell **Qwen3.6-35B-A3B UD-Q4_K_XL** (`qwen35moe`),
Datei auf .12: `/opt/udl/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf`. Zweites Modell später Qwen4-35B-A3B.
Leistungsziel auf .12 (Core Ultra 9 285H, Arc 140T, DDR5-5600 zweikanalig): **75 Token/s Erzeugen**.
Referenz llama.cpp auf .12: `/opt/udl/llama-cpp-current/` (`LD_LIBRARY_PATH` dorthin), Quelltext `/opt/llama.cpp`
(maßgeblich für die Mathematik: `src/models/qwen35moe.cpp`, `src/models/delta-net-base.cpp`, `src/llama-graph.cpp`
`build_moe_ffn`, ggml-Ops in `ggml/src/ggml-cpu/ops.cpp`, Vulkan-Shader in `ggml/src/ggml-vulkan/vulkan-shaders/`).

## Grundregeln
1. **Ultar-kompatibel bleiben:** Rust std, Ziel `x86_64-unknown-linux-gnu` (Ultar hat glibc 2.44 in
   `/pkg/grafik-laufzeit`), Vulkan nur über `ash` mit `loaded` (dlopen `libvulkan.so.1`). Kein `target-cpu=native`,
   kein AVX-Zwang (Ultar sichert AVX-Register noch nicht). Der schnelle Weg darf **nicht** von mehreren
   CPU-Threads abhängen (auf Ultar laufen Threads eines Programms noch nicht parallel). Warten auf die Grafik
   nur über Fences/Timeline-Semaphoren mit Timeout, **nie Dauerpollen** (kostet Grafiktakt).
2. **Kein Code aus llama.cpp kopieren** (eigenes Produkt); lesen und nachbauen ist erlaubt.
3. Jede Änderung: `cargo build --release` + `cargo test --release` grün. Messungen mit Lastangabe (`uptime`) –
   auf .12 laufen fremde Tests anderer Sitzungen, **deren Prozesse nicht anfassen**.
4. Bauen mit allen Kernen (`-j16`). Platte auf .12 ist knapp (≈20 GB frei): `target/` klein halten, keine
   Modellkopien anlegen.
5. Clean Code, kleine Module, Bezeichner Englisch, Kommentare/Doku Deutsch.
6. Arbeitsordner: `/root/rw/ultar-infer` (git, Zweig je Agent: `a-cpu`, `b-vk`, …; Zusammenführung durch die
   Hauptsitzung). Dateien anderer Agenten nicht ändern – fehlt etwas, im eigenen Modul ergänzen und in
   `NOTES-<agent>.md` vermerken.

## Modul-Zuständigkeit
| Datei | Inhalt | Besitzer |
|---|---|---|
| `src/gguf.rs`, `src/quant.rs` | GGUF ohne Kopie (mmap), Formate, CPU-Dequantisierung | Hauptsitzung (fertig) |
| `src/tokenizer.rs` | Qwen-BPE aus GGUF (`tokenizer.ggml.*`, Vor-Tokenisierung `qwen35`/`qwen2`), Chat-Vorlage | Agent A |
| `src/model.rs` | Hyperparameter und Tensor-Zuordnung je Schicht (`ModelDesc`) | Agent A |
| `src/cpu/` | Referenz-Vorwärtsrechnung f32 (langsam, genau), Zustände (KV, Conv, SSM) | Agent A |
| `src/vk/` | Vulkan-Gerät, Puffer, **Gewichte ohne Kopie** (`VK_EXT_external_memory_host` auf die mmap), Pipelines, Befehlspuffer | Agent B |
| `shaders/*.comp` | GLSL-Rechenkerne → SPIR-V mit `glslc` (2026.x auf .12 unter /usr/bin) beim Bau (`build.rs`), eingebettet | Agent B |
| `src/gpu/` | Vorwärtsrechnung auf der Grafik (ein Submit pro Token), Bench | Agent C (nach A+B) |
| `src/spec/` | MTP-Entwurf, gebündelte Prüfung | Agent C |

## Modell `qwen35moe` (Qwen3.6-35B-A3B) – gemessen aus der Datei
- n_embd 2048, 40 Schichten (blk.0–39) + MTP-Block blk.40 (`nextn.*`), Vokabular 248 320, rms_eps 1e-6.
- Schicht il ist **volle Attention**, wenn `(il+1) % 4 == 0` (full_attention_interval 4) → il = 3,7,…,39; sonst linear
  (Gated DeltaNet). (Genau prüfen gegen `hparams.is_recurrent`.)
- Ablauf je Schicht: `h = x + Attn(RMSNorm(x)·attn_norm)`; `x' = h + FFN(RMSNorm(h)·post_attention_norm)`.
  Ende: RMSNorm·output_norm → `output.weight` (Q8_0) → Logits.
- **Volle Attention:** `attn_q` 2048→8192 = je Kopf (16) [Query 256 | Gate 256] verschränkt; Query RMSNorm je Kopf
  (`attn_q_norm` 256); `attn_k`/`attn_v` 2048→512 (2 KV-Köpfe × 256), K RMSNorm je Kopf; RoPE (IMRoPE, n_rot 64 von 256,
  freq_base 1e7; bei Text sind alle Positionsanteile gleich → prüfen, ob es NEOX-Rope auf die ersten 64 Dimensionen
  entspricht); GQA 16/2, Skala 1/√256; Ergebnis · sigmoid(Gate); `attn_output` 4096→2048.
- **Gated DeltaNet:** `attn_qkv` 2048→8192 = [q 16×128 | k 16×128 | v 32×128]; `attn_gate` (z) 2048→4096;
  `ssm_beta`, `ssm_alpha` 2048→32 (F32); β = sigmoid(beta); g = softplus(alpha + ssm_dt.bias) · ssm_a
  (ssm_a ist bereits −exp(A_log)); kausale Conv1d (Kern 4, Kanäle 8192, Zustand 3 Werte je Kanal) + SiLU;
  q, k L2-normiert (eps rms_eps); k-Köpfe 16 → 32 v-Köpfe wiederholt (Zuordnung genau prüfen: repeat vs. interleave);
  Delta-Regel mit Zustand S je v-Kopf 128×128 (Details `delta-net-base.cpp`, inkl. Skalierung von q);
  Ausgabe RMSNorm je Kopf · `ssm_norm`(128) · SiLU(z); `ssm_out` 4096→2048.
- **MoE:** Router `ffn_gate_inp` (F32, 256) → Softmax → Top-8 → Gewichte normiert (Summe 1) → je Experte
  `down(silu(gate·x) ⊙ up·x)` (gate/up 2048→512 Q4_K, down 512→2048 Q5_K/Q6_K), gewichtete Summe;
  geteilter Experte (Q8_0, 512) · sigmoid(`ffn_gate_inp_shexp`·x).
- Bytes pro Token 2,74 GB (78 % dichte Q8_0-Teile) → Bandbreitengrenze ≈ 26 t/s bei 72 GB/s ohne Entwurf.

## Prüfung der Richtigkeit
- Referenz: `llama-server` (CPU oder Vulkan) mit `temperature 0`, `n_probs 10`, festen Prompts (Arabisch, Englisch,
  Code). Vergleich: Top-1 identisch für die ersten 32 Token, Top-10-Wahrscheinlichkeiten |Δ| < 0,02.
- GPU gegen CPU-Referenz: Logits max. relativer Fehler < 1e-2, Top-1 identisch.
- Ausgabe der Bench im selben Format wie `llama-bench`: pp64, pp512, tg128, je 2 Läufe, Mittel ± Abweichung.
