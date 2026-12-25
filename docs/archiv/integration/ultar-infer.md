# ultar-infer – eigener Rechenweg für Sprachmodelle (Ersatz für llama.cpp)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 23.12.2026 (Abbruch beim Einlesen, veralteter Sicherungspunkt; Zweig `offen/prod-hlf2` auf `main`-Schnitt 5b958fc7d, Linux: Unit-Tests, die Tests auf der Grafik sind nicht gelaufen) / 15.12.2026 · geprüft gegen `main` 64d4fc34 (Modellpaket mit Teilvokabular, Zweig `offen/5.1g-modellpaket`, server1); vorher `main` 06490700 (Teilvokabular für Qwen4, Teil G: Zweig `offen/5.1g-mtp30`, server1/server3); vorher `main` 550c9818 (Kette je Schicht, Teil G: Zweig `offen/5.1g-kette`, server1); vorher `main` c8de7303 (Kerne für 2 Spalten, Teil G: Zweig `offen/5.1g-spalten`, server1); vorher `main` e63f436e (Bandbreite und MTP für Qwen4, Teil G: Zweig `offen/5.1g-bandbreite`, server1/server3); vorher `main` 2a6b1b2b (Abstand beim Erzeugen behoben, Teil G: Zweig `offen/5.1g-ultar-auftrag`, server3); vorher `main` 2a6b1b2b (Laden und Tempo unter dem Ultar-Kern, 8-Bit-Weg, Teil G: Zweig `offen/5.1g-qwen4-ultar`, server3 .68); vorher `main` 2df2f8a1 (Qwen4 unter dem Ultar-Kern am Beelink, Teil G: Zweig `fix/5.1g-qwen4-ultar-kern`, server3 .68); vorher `main` bb19631b (Qwen4-MTP, Teil G: Zweig `offen/5.1g-qwen4-mtp`, server1 .17); vorher `main` 8f224639 (Qwen4, Teil G: Zweig `offen/5.1g-qwen4`, server1 .17; Wächter der Prüfrunde: Zweig `doku/helfer-pruefung`; vorher `main` fd6cdfb7, Zweig `offen/5.1g-tempo`: Tempo, Teil F; vorher `claude/project-thread-irjzsb`: Rechenkern im Dienst, Teil E) · Beleg: Linux (.12 = server1 .17, Core Ultra 9 285H, Arc 140T, Mesa 25.2) für Tempo und echtes Modell (05.12., Teil F 13.12.); Teil E zusätzlich mit lavapipe und Testmodellen (13.12.); am Ultar-Kern und am Gerät nicht gelaufen

## Zweck

Ersetzt llama.cpp durch einen eigenen Weg in Rust: Modell aus GGUF ohne Umpacken laden, Tokenizer, Vorwärtsrechnung
auf der Grafik (Vulkan, eigene Rechenkerne, ein vorab aufgezeichneter Befehlspuffer je Token) und spekulatives
Dekodieren mit dem MTP-Kopf des Modells. Erstes Modell: Qwen3.6-35B-A3B (`qwen35moe`). Vorgabe des Inhabers vom
05.12.2026: **Geschwindigkeit darf keine Qualität kosten** – Standard ist nur, was gegenüber dem Original-Modell
verlustfrei ist (f32-Aktivierungen, MTP mit greedy-gleicher Ausgabe); 8-Bit-Aktivierungen nur als Schalter.

Das Programm ist für den Ultar-Kern gebaut (Linux-ABI, glibc, Vulkan dynamisch über `ash` mit `loaded` aus
`/pkg/grafik-laufzeit`, kein `target-cpu=native`, kein AVX-Zwang, Geschwindigkeit unabhängig von mehreren CPU-Fäden,
Warten auf die Grafik nur über Fences).

**Laufzeit im Abbild (seit 24.12.2026).** `make-vmware.sh` legt mit `GPU_RUNTIME` Lader, C-Bibliothek, Vulkan-Lader und
Mesas Intel-Treiber des Pakets `grafik-laufzeit` samt Lizenztexten in die geprüfte Systempartition
(`/usr/lib/ultar/pkg/grafik-laufzeit`), der Kern zeigt den Ordner unter `/pkg` (`fs::packages`; mit Entwicklerzugang gehen
`/data/pkg` und andere Platten vor). `build-release.sh` nimmt die Laufzeit aus den Teilen von Ultar Office und bricht ohne sie
ab. `ultar-llm` übergibt nur, wo es `/dev/dri/renderD128` gibt und der Prozessor x86-64-v3 kann (`gpubuild.rs`); sonst rechnet
der Bau für AVX2 oder der für jeden PC. Vorher lag der Grafik-Bau im Release, aber keine Laufzeit dafür: er lief nie.

## Aufbau

| Teil | Datei | Inhalt |
|---|---|---|
| GGUF | `src/gguf.rs` | Datei per mmap, Metadaten, Tensor-Ausschnitte ohne Kopie |
| Formate | `src/quant.rs` | Q8_0, Q4_K, Q5_K, Q6_K, IQ4_NL, F16, BF16, F32: Blockgrößen, Dequantisierung (Referenz der Kerne) |
| Modell | `src/model.rs` | `ModelDesc`: Hyperparameter, Schichttypen (linear/voll), Tensoren je Schicht, MTP-Block; Qwen4 in `model/q4.rs`: `Qwen4Desc`, HC-Mischer, PLE, Indexer, Zeilenausschnitte (`TensorRef::rows`) |
| Tokenizer | `src/tokenizer.rs` | Qwen-BPE (Byte-Ebene, Vor-Tokenisierung `qwen35`/`qwen2` ohne Regex-Crate), Sondertoken, ChatML |
| CPU-Referenz | `src/cpu/` | f32-Vorwärtsrechnung Token für Token (KV, Conv- und SSM-Zustand); Qwen4 in `cpu/forward/hc.rs` |
| Vulkan-HAL | `system/hal/ultar-hal-vk/` | eigenes Crate mit sicherer API, einzige Stelle mit `unsafe` (je Block `SAFETY:`-Begründung): Gerät (`Ctx`), Puffer (`Buffer::write`/`read` bereichsgeprüft, nur `Pod`-Typen, Fehler statt Abbruch), Pipelines (`Kernel`), Befehlspuffer (`Recorder`, eigener Pool, hält aufgezeichnete Puffer/Kerne fest, `copy` bereichsgeprüft), Einblendung der Datei (`Mapping`), Import per `VK_EXT_external_memory_host` (`HostWindow`). Grenze: Geräteadressen in Push-Konstanten prüft die HAL nicht |
| Vulkan | `src/vk/` | `mod.rs` (Re-Exporte der HAL, `vk::open()`), Gewichte (Kopie; Import der mmap als Schalter), Rechenkerne (`kernels.rs` + `kernels/{q8,moe,ops}.rs`, `kernels_seq.rs`), Prüfungen (`check.rs` + `check/`), Mikro-Bench (`bench.rs` + `bench/kbench.rs`), Gerüst-Token (`tokbench.rs` + `tokbench/{plain,fused}.rs`). `ultar-infer` selbst hat `#![forbid(unsafe_code)]` |
| Grafik-Vorwärtsrechnung | `src/gpu/` | Decode-Schritt als ein Befehlspuffer (40 Schichten, Ausgabekopf, Argmax, Schrittzähler; `model/` mit `bufs.rs`, `layer.rs`, `moe.rs`, `head.rs`), Prefill in Blöcken, MTP-Spekulation (`spec.rs`, Befehle in `spec/tool.rs`) |
| Kerne | `shaders/*.comp`, `*.glsl` | beim Bau mit `glslc` zu SPIR-V und eingebettet (`build.rs`); ohne `glslc` baut das Crate ohne Kerne (Warnung). Formatvarianten erzeugt `tools/gen-shaders.sh` |
| Werkzeuge | `tools/` | Abgleich mit llama.cpp (`ref-check.sh`, `ref_compare.py`), Teilvokabular (`mkvocab.sh`) |

Unterbefehle: `info`, `desc`, `tensors`, `tokenize`, `cpu-gen`, `vkinfo`, `bw`, `kbench`, `kcheck`, `tokbench`,
`gen`, `bench`, `gcheck`, `ppl`, `spec`, `vocab`. Beispiel mit MTP:
`ultar-infer gen <modell.gguf> <prompt> 128 --chat --k 4 --adaptive --subset <sub65536.bin>`.

Mathematik `qwen35moe` (gegen llama.cpp geprüft): Schicht voll, wenn (il+1) % 4 = 0, sonst Gated DeltaNet; volle
Attention mit Query-Gate, RMSNorm je Kopf, NEOX-RoPE auf den ersten 64 Dimensionen, GQA q-Kopf h → kv-Kopf h/8,
Skala 1/16; DeltaNet: Conv (Zustand 3 je Kanal) + SiLU, L2-Norm, v-Kopf h nutzt k-Kopf h % 16, S ← S·exp(g),
d = β(v − S·k), S += k ⊗ d, o = S·q/√128, gated RMSNorm; MoE: Softmax über 256, Top-8, p/Σp, geteilter Experte
· sigmoid(gate). Einzelheiten in „Prüfung“, Teil A.

## Verhalten und Grenzen

Gemessen auf .12 (Linux), Original Qwen3.6-35B-A3B UD-Q4_K_XL, f32-Weg, Fremdlast 2–6:

| | pp64 | pp512 | tg128 |
|---|---|---|---|
| llama.cpp b12064 (direkt davor / danach) | 93,7 / 109,2 | 221,2 / 270,8 | 14,73 / 16,05 |
| ultar-infer, ohne Entwurf | 50,9 | 51,3 | 18,14 (49,9 GB/s von 79,9 GB/s gemessener Grafik-Lesebandbreite) |
| ultar-infer, MTP (Ausgabe gleich ohne Entwurf) | – | – | Code 32,1 (k = 4) · Englisch 22,0 · Arabisch 22,3 (128 Token) |

- Richtigkeit: Top-1 96/96 gegen die CPU-Referenz, max. relativer Logit-Fehler 1,45e-6; die CPU-Referenz trifft
  llama.cpp (f32-Einstellung) Top-1 32/32 in drei Sprachen.
- 8-Bit-Aktivierungen (`--q8`, `--q8moe`): Perplexität gleich, aber KL 0,9–1,5e-2 und 2,7–4,1 % abweichende Argmax –
  deshalb nicht Standard; `--q8moe` mit MTP ist nicht greedy-gleich.
- Grenzen: ohne Entwurf höchstens rund 29 t/s (2,74 GB Gewichte je Token, 78 % davon dichte Q8_0-Teile); jede weitere
  Prüfspalte beim MTP kostet rund 17 ms (MoE und f32-Ausgabekopf); Prefill noch 4–5-mal langsamer als llama.cpp.
- Laden: 22,8 GB in 6–9 s bei warmem Seitencache (Kopie in Gerätespeicher). Der Import der nur lesbaren mmap endet
  auf i915 mit `VK_ERROR_DEVICE_LOST`; eine beschreibbare private Einblendung geht, kopiert aber beim ersten Zugriff.
- Ein Befehlspuffer sollte unter ~1 s Grafikzeit bleiben (i915 bricht bei ~2 s ab). HOST_CACHED ist auf ANV nicht
  kohärent: Puffer immer über `write`/`read` (flush/invalidate).
- Formate ohne Dequantisierung (z. B. Q4_0, Q2_K, Q3_K) weist `ModelDesc::from_gguf` schon beim Laden mit Fehler ab;
  die CPU-Referenz bricht deshalb nie mitten in der Rechnung ab.
- Im Dienst seit 13.12. (Teil E): `ultar-llm` nimmt `ultar-infer` im Bau mit Grafikeinheit für `qwen35moe`-Modelle
  (Rechenkern `infer`); am Gerät noch nicht gelaufen. Qwen4 (`qwen4exp`) kann `ultar-infer` noch nicht.

**Tempo-Einordnung (Ziel des Inhabers 13.12.: 40–60 Token/s erzeugen am Beelink).** Rechnung aus den Messungen
vom 05.12., nicht am Gerät gemessen: ein Schritt liest 2,74 GB (dichte Teile Q8_0 2,14 GB, Experten 0,61 GB); bei
80 GB/s Grafik-Lesebandbreite liegt die Decke ohne Entwurf bei 29 Token/s, erreicht sind 18,1 (62 %). Mit MTP
kostet jede Prüfspalte ≈ 17 ms (Experten je Spalte, benachbarte Token wählen meist andere Experten). Verlustfrei
sind damit bei ~85 % der Bandbreite etwa 30 Token/s bei Fließtext und um 40 bei Code/JSON erreichbar (gemessen:
22 / 32). 40–60 auch bei Fließtext gibt es nur mit weniger Bytes je Token: Variante mit dichten Teilen in Q5_K
und K/V/Kopf in Q6_K (`RW-dense5`, Projektablage `claude/LEISTUNG-MESSUNGEN.md`: 1,9 GB je Token, llama.cpp
+23 %, Perplexität +1,1 %) – nach der Vorgabe „Geschwindigkeit darf keine Qualität kosten“ nicht Standard,
aber vom Rechenkern ohne Änderung lesbar (Q5_K/Q6_K-Kerne vorhanden).

## Prüfung

`cargo test -p ultar-infer --release` (Unit-Tests; `tests/tokenizer_ref.rs` gegen gespeicherte Token-IDs von
llama-tokenize; `tests/vk_kernels.rs` und `tests/gpu_seq.rs` brauchen die Intel-Grafik und das Modell unter
`/opt/udl/models/` und überspringen sonst). Am Modell: `ultar-infer kcheck <modell>` (alle Kerne gegen die
CPU-Referenz), `gcheck` (ganze Rechnung gegen die CPU-Referenz mit Lehrerzwang), `ppl` (Perplexität und KL gegen den
f32-Weg), `tools/ref-check.sh` (CPU-Referenz gegen `llama-server`). Die Messreihen der vier Arbeitsschritte folgen.

Erzeugen für den Dienst (Teil E): `tests/stream.rs` mit den Testmodellen aus `tools/mini-model.py`
(`ULTAR_INFER_MINI=<mini.gguf>`, `ULTAR_INFER_ECHO=<echo.gguf>`, sonst übersprungen).

Ohne Intel-Grafik (Linux, Mesa lavapipe): `ULTAR_VK_DEVICE=0 LP_NATIVE_VECTOR_WIDTH=512 ULTAR_Q6_OLD=1` (Subgruppe 16;
der neue Q6_K-Kern bricht lavapipe ab). So laufen `cargo test -p ultar-infer -p ultar-hal-vk` (inkl. `tests/gpu_seq.rs`)
und mit kleinen Testmodellen `gen`, `gcheck`, `spec`, `tokbench`, `kcheck` bis vor `matvec_multi`. Nicht auf lavapipe
belegbar (kein 8-Bit-Skalarprodukt bzw. Absturz in lavapipe): alle 8-Bit-Wege (`--q8`, `--q8moe`, `matvec_q`,
`matvec_multi`, verschmolzenes Gerüst), der neue Q6_K-Kern, `ULTAR_MOEG=1` sowie Geschwindigkeit und das echte Modell –
das belegt nur .12.

### Teil A – Tokenizer, Modellbeschreibung, CPU-Referenz

#### Stand
- `src/model.rs` – `ModelDesc::from_gguf` (Hyperparameter, Schichttyp, Tensor-Referenzen je Schicht, MTP-Block separat).
  Erweiterbar ueber Aufzaehlungen `Mixer` (Full/Linear) und `LayerKind`; Qwen4 (Sparse Attention, N-Gramm-Embeddings)
  kaeme als weitere Variante hinzu. `block_count` 41 = 40 Hauptschichten + `nextn_predict_layers` 1 (blk.40).
- `src/tokenizer.rs` – Qwen-BPE (GPT-2-Bytes), Vor-Tokenisierung `qwen35`/`qwen2` selbst umgesetzt (ohne Regex-Crate),
  Sondertoken-Abtrennung (laengste zuerst; Control nur mit `parse_special`, UserDefined immer), `encode`, `decode`,
  `chatml` (wie die Jinja-Vorlage der GGUF: Antwortbeginn `<think>\n` bzw. `<think>\n\n</think>\n\n`).
- `src/cpu/` – `ops.rs` (Matvec ueber `dequant_row` bzw. direktes Q8_0-Skalarprodukt, RMSNorm, L2, RoPE, Softmax),
  `forward.rs` (`CpuModel::forward(token) -> logits`, Zustaende KV/Conv/SSM).
- `ultar-infer cpu-gen <modell> <prompt|@datei> <n> [--threads N] [--dump-logits datei] [--force ids|@datei] [--chat]`,
  `ultar-infer tokenize …`, `ultar-infer desc …`.
- `tools/ref-check.sh` (Abnahme gegen llama-server), `tools/ref_compare.py`, `tools/variant-check.sh` (Lehrerzwang +
  Varianten ueber Umgebung), `tools/tokref.sh` (Referenz-IDs via llama-tokenize), Tests `tests/tokenizer_ref.rs`.

#### Aenderungen ausserhalb der eigenen Dateien (begruendet)
- `Cargo.toml`: Abhaengigkeit `unicode-properties = "0.1"` (reines Rust) fuer Unicode-Kategorien L/M/N der
  Vor-Tokenisierung. Keine C-Abhaengigkeit.
- `src/lib.rs`: nur Moduldeklarationen `cpu`, `model`, `tokenizer` ergaenzt.
- `src/gguf.rs`, `src/quant.rs`: unveraendert.

#### Mathematik (geprueft am llama.cpp-Quelltext und durch Messung)
- **Schichttyp:** linear (Gated DeltaNet) wenn `(il + 1) % full_attention_interval != 0`, sonst volle Attention
  → voll: 3, 7, 11, …, 39 (10 Schichten), linear: 30 Schichten. MTP blk.40 hat volle Attention-Tensoren.
- **Volle Attention:** `attn_q` liefert je Kopf h (16) zusammenhaengend `[q 256 | gate 256]` (Kopf h ab h·512).
  q: RMSNorm je Kopf (·`attn_q_norm`), dann RoPE. k (2 Koepfe à 256): RMSNorm je Kopf (·`attn_k_norm`), RoPE. v ohne Norm.
  GQA: q-Kopf h nutzt kv-Kopf **h / 8** (Block, ggml-mul_mat-Broadcast). Skala 1/√256. Ausgabe · sigmoid(gate), dann `attn_output`.
- **RoPE:** Typ IMROPE, Abschnitte [11,11,10,0] → bei Text (alle Positionsanteile = pos) identisch zu **NEOX auf den
  ersten 64 Dimensionen**: Paare (i, i+32), i = 0..31, θ_i = pos · 1e7^(−2i/64); Dimensionen 64..255 unveraendert.
  (Sektor = i mod 32 → t/h/w, Sektor 30 → t, 31 → h; nie „e“.)
- **Gated DeltaNet (je Token):**
  ```
  qkv = W_qkv·x (8192) ; z = W_gate·x (4096) ; b = W_beta·x (32) ; a = W_alpha·x (32)
  beta_h = sigmoid(b_h) ; g_h = softplus(a_h + dt_bias_h) · ssm_a_h      # ssm_a = −exp(A_log); softplus(x>20)=x
  conv: c = 0..8191: y_c = Σ_{i=0..3} w[c][i]·win_c[i], win_c = [s_c0, s_c1, s_c2, qkv_c] (aelteste zuerst)
        s_c ← [s_c1, s_c2, qkv_c] ; u_c = silu(y_c)
  q_k = u[0..2048] (16×128), k_k = u[2048..4096] (16×128), v = u[4096..8192] (32×128)
  q, k: L2-Norm je Kopf, x / max(‖x‖, 1e-6)
  fuer v-Kopf h = 0..31:  kh = h mod 16                     # Kachelung (ggml_repeat), NICHT h/2 – gemessen: h/2 ergibt Unsinn
      S_h ← exp(g_h) · S_h                                   # S_h[j][i], j = v-Index, i = k-Index, 128×128
      d_j = beta_h · (v_hj − Σ_i S_h[j][i]·k_kh,i)           # erst Zerfall, dann Delta
      S_h[j][i] += k_kh,i · d_j
      o_hj = (Σ_i S_h[j][i]·q_kh,i) / √128                  # Skalierung von q mit 1/√S_k
      o_h = RMSNorm(o_h)·ssm_norm (128) · silu(z[h·128..])  # gated RMSNorm je Kopf
  out = W_ssm_out · o (4096 → 2048)
  ```
- **MoE:** Router `ffn_gate_inp` (F32) → Softmax ueber 256 → Top-8 → Gewichte p_e / Σ p (Summe ≥ 6.1e-5),
  kein weiterer Skalierungsfaktor. Experte: `down_e(silu(gate_e·x) ⊙ up_e·x)`; Experten-Tensor e = Matrix e
  (Byte-Offset e · Zeilen · Zeilenbytes). Geteilter Experte: `down_sh(silu(gate_sh·x) ⊙ up_sh·x) · sigmoid(ffn_gate_inp_shexp·x)`.
- **Normen:** RMSNorm y = x / √(mean(x²)+1e-6) · w (Summe in f64 wie ggml). Residuen: h = x + Attn(RMSNorm(x)·attn_norm),
  x' = h + MoE(RMSNorm(h)·post_attention_norm); Ende RMSNorm·output_norm → `output.weight`.

#### Abgleich mit llama.cpp (Abnahme)
Referenz: `llama-server` (Build 12064, 51fe42c5d) mit `-ngl 99` (Vulkan, Arc 140T) **in f32-Einstellung**:
`GGML_VK_DISABLE_INTEGER_DOT_PRODUCT=1 GGML_VK_DISABLE_COOPMAT=1 GGML_VK_DISABLE_COOPMAT2=1 GGML_VK_DISABLE_F16=1`,
`-ctk f32 -ctv f32`. Ergebnisse siehe Abschnitt „Messwerte“.

Warum nicht `-ngl 0`: llama-server auf dem CPU-Weg blieb bei diesem Modell auf .12 nach „progress = 0.50“ der
Prompt-Verarbeitung (4 von 8 Token in ~15–20 s) mehrere Minuten ohne Fortschritt stehen (3 Versuche, -t 8/16, Rechner
mit Last 12–23 und vollem Swap). Nicht weiter untersucht.

Warum f32-Einstellung: Mit Standard-Vulkan (Q8_1-Aktivierungen in Ganzzahl-Skalarprodukten, f16) weicht llama.cpp
selbst deutlich ab – gemessen mit Lehrerzwang (`tools/variant-check.sh`): Top-1 30/32 (en) und 31/32 (ar),
max |Δp| 0,235 (en, Schritt 5), 0,156 (ar), Mittel je Schritt 0,03. In f32 verschwinden diese Abweichungen
(Mittel 0,0003–0,0009), d. h. sie stammen aus der Quantisierung der Aktivierungen in llama.cpp, nicht aus der Referenz.
Folge fuer die Grafik-Kerne: Q8_1-Aktivierungen kosten messbar Genauigkeit; als Massstab gilt die f32-Referenz.

Gepruefte Varianten (Lehrerzwang en/ar): KV-Cache auf f16 gerundet (`ULTAR_KV_F16=1`) → praktisch gleich
(Mittel 0,0328 statt 0,0331 gegen Standard-Vulkan); k-Kopf `h/2` statt `h mod 16` (`ULTAR_GDN_MAP=div`) → Top-1 0–1/32.

#### Messwerte (05.12.2026, .12, Last ~12–15 durch fremde Laeufe)
Lauf `OUT=ref-final tools/ref-check.sh` (Vulkan f32, greedy, 32 Token, n_probs 10):

| Prompt | Prompt-Token gleich | Top-1 gleich | max abs(Δp) Top-10 | Mittel max je Schritt |
|---|---|---|---|---|
| Englisch (8 Token) | ja | 32/32 | 0,0175 (Schritt 5, Fast-Gleichstand 0,474/0,491) | 0,0009 |
| Arabisch (14 Token) | ja | 32/32 | 0,0008 | 0,0003 |
| Code (15 Token) | ja | 32/32 | 0,0146 | 0,0006 |

Abnahme fuer alle drei: OK.

Tokenizer: `tests/tokenizer_ref.rs` – 6 Texte (Englisch mit Kontraktionen, Arabisch mit Harakat und arabischen
Ziffern, Deutsch mit Umlauten/ß/Anfuehrungszeichen, Rust-Code mit Tabs/Leerzeilen, Emoji/ZWJ-Familie/CJK/Ligatur/
Hochzahl, ChatML-Sondertoken) – identisch zu `llama-tokenize --ids`, Rueckweg `decode` ergibt den Text.

Geschwindigkeit CPU-Referenz (Decode, f32 ueber Dequantisierung): 16 Threads ≈ 0,33 s/Token, 1 Thread ≈ 1,29 s/Token.
Logits mit 1 und 16 Threads **bitgleich** (`tools/det-check.sh`, `cmp`).

#### Offene Punkte
- Prompt wird Token fuer Token gerechnet (kein Chunk-Verfahren der DeltaNet); fuer die Referenz ausreichend.
- MTP-Block (blk.40) nur beschrieben, nicht gerechnet.
- `chatml` bildet nur Nachrichten + Antwortbeginn nach (keine Werkzeug-/Systemlogik der Jinja-Vorlage).
- Unicode-Tabellen kommen aus `unicode-properties`; bei seltenen Zeichen kann die Unicode-Version von llama.cpp abweichen.

### Teil B – Vulkan-Laufzeit und Rechenkerne

Stand 05.12.2026, Server .12 (Core Ultra 9 285H, Arc 140T „Intel(R) Graphics (ARL)“, Mesa 25.2 ANV, i915,
Kernel 6.8, DDR5-5600 2-kanalig = 89,6 GB/s theoretisch). Alle Zahlen gemessen; auf .12 liefen waehrenddessen
fremde Sitzungen (u. a. ein zweiter `llama-server` mit Qwen4-35B auf derselben Grafik, `ultar-camerad` mit
2×100 % CPU). Messungen wurden mit `quiet.sh` gestartet (wartet, bis fremde llama-server < 5 % CPU haben);
trotzdem schwanken Kernzeiten zwischen Laeufen um bis zu ±20 % (Grafiktakt teilt sich das Leistungsbudget
mit der CPU-Last). Last je Messung steht dabei (`uptime`).

#### 1. Ergebnis in Kuerze

| Groesse | Wert |
|---|---|
| **Decke Grafik** (reiner Lesekern, Geraetespeicher / kopierte Gewichte) | **79,5–80,2 GB/s** (89 % von 89,6), Last 2,9–5,9 |
| Grafik liest importierte Gewichte (MAP_PRIVATE, Prozessor-Seiten) | 71,8 GB/s |
| Prozessor liest 4,3 GB (1 / 8 / 16 Threads) | 24–25 / 59–65 / 62–77 GB/s |
| Laden 22,84 GB (Copy, Seitencache warm) | 6,4–8,0 s + 0,54 s erster Grafikzugriff |
| Laden (ImportPrivate) | 0,00 s + 6,1–7,2 s erster Grafikzugriff (Seitencache warm), 20–67 s wenn fremde Sitzungen den Seitencache verdraengt hatten |
| Geruest-Token N=1 (alle Gewichtszugriffe eines Decode-Schritts, 795 Dispatches, **ein** Befehlspuffer) | f32-Weg 57–60 ms (16,7–17,6 Schritte/s); **8-Bit-x-Weg 51 ms (19,3/s), bestes 44,6 ms** |
| Geruest-Token N=4 (Pruefung von 4 Spalten) | f32 103–105 ms, 8-Bit-x 79,6 ms → 50 Token/s bei voller Annahme |
| `cargo build --release -j16`, `cargo test --release` | gruen (50 Kernpruefungen in `tests/vk_kernels.rs`) |

Das Geruest enthaelt *nicht* den Attention-/DeltaNet-Kern, RoPE, Conv1d (Agent C); es liest aber alle 2,75 GB
Gewichte je Token mit echten Abhaengigkeiten. llama.cpp (vollstaendig) liegt auf .12 bei 14,6 t/s.

#### 2. Laufzeit-API (`src/vk/`)

```rust
use ultar_infer::{gguf::Gguf, vk::{Ctx, Weights, Kernels, MemKind, EltOp, QAct, Push}};
let ctx = ultar_infer::vk::open()?;             // Geraet, eine Compute-Queue (ULTAR_VK_DEVICE=<i> erzwingt)
let g = Gguf::open(path)?;
let w = Weights::load(&ctx, &g, path)?;         // Standard Copy; ULTAR_WEIGHTS=copy|private|import
let k = Kernels::new(&ctx)?;                    // Pipelines werden beim ersten Gebrauch gebaut und gemerkt
let x  = ctx.buffer(2048 * 4 * n, MemKind::Device)?;   // x.addr = Geraeteadresse (u64)
let rb = ctx.buffer(64, MemKind::Readback)?;            // fuer Rueckgaben; write()/read() machen flush/invalidate
let qkv = w.get(&g, "blk.0.attn_qkv.weight").unwrap(); // WRef { addr, ty, ne, row_bytes, n_bytes }

let mut rec = ctx.recorder()?;                  // ein Befehlspuffer + Fence + Zeitstempel-Pool
rec.begin()?;
k.embed(&mut rec, &emb, tok.addr, x.addr, 2048, n)?;     // Token-IDs aus Geraetespeicher
rec.barrier();                                   // zwischen abhaengigen Schritten (Aufrufer setzt sie)
k.rmsnorm(&mut rec, x.addr, 2048, Some((norm.addr, 2048)), xn.addr, 2048, 2048, n, 1e-6)?;
rec.barrier();
k.matvec(&mut rec, &qkv, xn.addr, y.addr, n)?;           // f32-Weg (genau)
let qa = k.quantize_x(&mut rec, xn.addr, 2048, 2048, n, qbuf.addr)?; rec.barrier();
k.matvec_q(&mut rec, &qkv, qkv.rows(), &qa, y.addr, 8192, false)?; // 8-Bit-x-Weg (schneller)
...
k.argmax(&mut rec, logits.addr, 248320, 248320, n, scratch.addr, tok.addr)?; // naechster Token bleibt auf der Grafik
rec.end()?;
loop { rec.submit()?; rec.wait(Duration::from_secs(5))?; }   // derselbe Befehlspuffer fuer jeden Token
```

- **Adressen statt Deskriptoren:** alle Kerne bekommen Geraeteadressen (Buffer Device Address) in
  Push-Konstanten; Unterbereiche einfach per `buf.at(off)` bzw. `addr + bytes`. Keine 4-GiB-Bindinggrenze.
- **Ein Token = ein Befehlspuffer:** aufzeichnen einmal, `submit()`+`wait()` je Schritt. Push-Konstanten sind beim
  Aufzeichnen eingefroren → **alles, was sich je Token aendert (Position, KV-Laenge), muss aus einem Geraetepuffer
  gelesen werden** (z. B. ein kleiner „Schritt“-Puffer, den der Prozessor vor `submit` mit `write` setzt oder ein Kern
  hochzaehlt). Token-IDs laufen bereits ueber Puffer (argmax → embed).
- Warten nur ueber Fence mit Timeout (`wait`), kein Pollen. Zeitstempel: `rec.timestamp()`/`times_ns()`,
  Profil-Marken `rec.mark("…")` + `rec.profile()` (nur mit `rec.profiling = true`).
- Ein Befehlspuffer sollte < ~1 s Grafikzeit haben: i915 meldete bei ~2 s „Fence expiration time out“
  (`time_us` teilt lange Messfolgen deshalb auf).
- Mehrspaltig (spekulatives Pruefen): alle Kerne nehmen `ncols` Spalten (x/y spaltenweise hintereinander,
  Abstand `x_stride`/`y_stride` in Floats). `matvec` teilt > 8 (Q8_0) bzw. > 4 (K-Quants) Spalten selbst auf.

##### Kerne (`Kernels`)
| Funktion | Inhalt |
|---|---|
| `matvec`, `matvec_ex` | y (+)= W·x fuer Q8_0, Q4_K, Q5_K, Q6_K, F32, BF16; Experten-Tensoren = mehr Zeilen; `accumulate` |
| `quantize_x`, `matvec_q` | x → int8 je 32er-Block (+Skala, Blocksumme), Matvec mit OpSDot (DP4a) fuer Q8_0/Q4_K/Q5_K |
| `router` (= matvec + `topk`) | Logits (F32/BF16, ≤256 Experten) → Softmax → Top-k → normiert; schreibt IDs/Gewichte in Geraetepuffer |
| `moe_gate_up` | je Spalte 8 Experten aus dem ID-Puffer, gate und up in einem Durchlauf, SiLU·Mul verschmolzen. Auch fuer den geteilten Experten nutzbar (ID-Puffer mit 0, `n_used`=1) |
| `moe_down` | down (Q5_K/Q6_K/…) aller Plaetze mit gewichteter Summe, optional `y +=` |
| `rmsnorm`, `l2norm` | je Zeile; Kopf-Normen ueber `rows = Spalten·Koepfe`, Gewicht mit Index `i % wn` |
| `eltwise`/`elt` | Add, Mul, SiLU·Mul, a·sigmoid(b) (auch mit einem b je Zeile: `b_inc = 0`), Copy, Scale, Axpy, SiLU, Sigmoid |
| `embed` | Q8_0-Zeilen fuer Token-IDs aus Geraetespeicher |
| `argmax` | 2 Stufen, kleinster Index bei Gleichstand, Ergebnis u32 im Geraetespeicher |

Einstellungen (Umgebung): `ULTAR_SG` (16; 32 war gemessen schlechter), `ULTAR_NSG` (4 Subgruppen je Gruppe),
`ULTAR_R` (2 Zeilen je Subgruppe), `ULTAR_MAXC`, `ULTAR_MAXCQ` (8), `ULTAR_U` (1), `ULTAR_KST` (0 = aus).

#### 3. Gewichte ohne Kopie – was gemessen wurde

1. **`VK_EXT_external_memory_host` auf die nur lesbare mmap aus `Gguf` (MAP_SHARED, PROT_READ):** Import und
   Puffer gehen durch (6 Fenster ≤ 4 GiB, seitenausgerichtet, Tensor-Adresse = Fenster + Versatz), aber der erste
   Dispatch endet mit **`VK_ERROR_DEVICE_LOST`**. Ursache: ANV legt fuer Host-Zeiger ein i915-userptr-Objekt ohne
   `I915_USERPTR_READ_ONLY` an; der Kern pinnt die Seiten mit Schreibrecht → auf schreibgeschuetzten Seiten Fehler.
2. **`ImportPrivate`** (eigene Einblendung MAP_PRIVATE lesen+schreiben, dann Import): funktioniert, alle Pruefungen
   gruen. Beim ersten Grafikzugriff legt der Kern aber fuer jede Seite eine private Kopie an (Copy-on-Write durch
   das Pinnen) – es ist also auch eine Kopie (22,8 GB anonymer Speicher), nur im Kern. Die Grafik liest diese
   Prozessor-Seiten (snooped) mit **71,8 GB/s** statt 80 GB/s.
3. **`Copy`** (Geraetespeicher anlegen, `memcpy` aus der mmap, 1 Thread): 6,4–8,0 s fuer 22,84 GB bei warmem
   Seitencache, Grafik liest **79,9 GB/s**. → **Standard ist `Copy`**; `private` bleibt als Wahl.
   Ein echter Weg ohne Kopie braeuchte MAP_SHARED mit Schreibrecht auf die Modelldatei (Seiten wuerden als
   schmutzig zurueckgeschrieben, mtime aendert sich, Fehlzugriffe der Grafik koennten die Datei veraendern) –
   bewusst nicht gemacht.

#### 4. R0 Bandbreite (`ultar-infer bw <modell>`)

Lesekern `bw.comp`: Raster-Schritt-Schleife oder zusammenhaengende Abschnitte je Arbeitsgruppe, bestes von 21
Rastern. Messung 01:55, Last 2,9:

| Lesen | GB/s | % von 89,6 |
|---|---|---|
| Grafik, Geraetespeicher 6,4 GB | 79,5 (80,1–80,2 in anderen Laeufen) | 89 % |
| Grafik, Prozessor-gecachter Speicher 2,1 GB | 80,5–80,6 | 90 % |
| Grafik, kopierte Gewichte 6,2 GB (29 groesste Tensoren) | **79,9** | 89 % |
| Grafik, importierte Gewichte (ImportPrivate) | 71,8 | 80 % |
| Prozessor 1 Thread (nur SSE2-Schleife) | 24,2–24,9 | 27 % |
| Prozessor 8 / 16 Threads (nur Einordnung) | 58,8–65,5 / 61,2–77,3 | – |

Erste Messung (00:44–01:06, Last 13–15, Raster nur Schritt-Schleife) ergab 62,5 GB/s – die Abschnitts-Variante
und weniger Fremdlast bringen die 80 GB/s. **Decke fuer die Kernbewertung: 79,9 GB/s.**

#### 5. Kerne: Mikro-Bench (`ultar-infer kbench <modell> 1 4`)

Gewichte Copy, Decke 79,9 GB/s, Messung 01:55, Last 2,9–3,0. Zeit je Dispatch inkl. Barriere, Mittel ueber 20
Aufrufe, die durch alle Schichten wechseln (keine Cache-Treffer). GB/s = Gewichtsbytes / Zeit.

| Kern | N | µs | GB/s | % Decke | 8-Bit-x: µs | GB/s | % |
|---|---|---|---|---|---|---|---|
| Ausgabekopf Q8_0 248320×2048 (540 MB) | 1 | 11151 | 48,5 | 61 | 8796 | 61,4 | **77** |
| | 4 | 13872 | 39,0 | 49 | 11700 | 46,2 | 58 |
| attn_qkv Q8_0 2048→8192 (17,8 MB) | 1 | 412 | 43,3 | 54 | 323 | 55,2 | 69 |
| | 4 | 507 | 35,2 | 44 | 429 | 41,6 | 52 |
| attn_q Q8_0 2048→8192 | 1 | 398 | 44,8 | 56 | 312 | 57,2 | 72 |
| attn_gate Q8_0 2048→4096 | 1 | 213 | 41,8 | 52 | 184 | 48,4 | 61 |
| ssm_out Q8_0 4096→2048 | 1 | 238 | 37,5 | 47 | 176 | 50,5 | 63 |
| attn_output Q8_0 4096→2048 | 1 | 235 | 37,9 | 47 | 150 | 59,3 | 74 |
| ffn_up_shexp Q8_0 2048→512 (1,1 MB) | 1 | 39 | 28,6 | 36 | 41 | 27,2 | 34 |
| ffn_down_shexp Q8_0 512→2048 | 1 | 34 | 32,6 | 41 | 25 | 45,4 | 57 |
| alle gate-Experten Q4_K (151 MB) | 1 | 2698 | 56,0 | 70 | 2252 | 67,1 | **84** |
| alle gate-Experten Q5_K (blk 39) | 1 | 3472 | 53,2 | 67 | 3130 | 59,0 | 74 |
| alle down-Experten Q5_K (185 MB) | 1 | 3622 | 51,0 | 64 | 3249 | 56,8 | 71 |
| alle down-Experten Q6_K (220 MB) | 1 | 7249 | 30,4 | 38 | – | – | – |
| Router F32 256×2048 | 1 | 31 | 67,3 | 84 | | | |
| Router BF16 256×2048 (blk 40) | 1 | 11 | 93,3 | 117 (Cache) | | | |
| **MoE gate+up** Q4_K 8×(2048→512)·2, SiLU·Mul | 1 | 155 | 61,1 | 77 | | | |
| | 4 | 559 | 67,5 | **85** | | | |
| **MoE down** Q5_K 8×(512→2048), gewichtet | 1 | 127 | 45,5 | 57 | | | |
| | 4 | 403 | 57,3 | 72 | | | |
| MoE down Q6_K (3 Schichten) | 1 | 299 | 23,0 | 29 | | | |
| Router F32 + Softmax/Top-8 (2 Dispatches) | 1 | 21,7 | | | | | |
| RMSNorm 2048 / je Kopf 16×256 | 1 | 4,6 / 3,4 | | | | | |
| SiLU·Mul 2048 | 1 | 2,4 | | | | | |
| Argmax 248320 (2 Dispatches) | 1 | 11,4 | 87 (Lesen) | | | | |
| Embedding Q8_0 | 1 | 2,3 | | | | | |

Hinweise:
- Ziel „≥ 75 % der Decke bei N=1 fuer grosse Matrizen“: **erreicht mit dem 8-Bit-x-Weg fuer den Ausgabekopf (77 %),
  attn_output (74 %), gate-Experten Q4_K (84 %), MoE gate+up (77–85 %)**; knapp verfehlt fuer attn_qkv/attn_q
  (69–72 %); der f32-Weg liegt in dieser Messung bei 47–61 %. In einer frueheren Messung (01:31, Last 2,8,
  Gewichte ImportPrivate, Decke damals 68,3) erreichte der f32-Weg 58,9 GB/s am Ausgabekopf und 51,6 GB/s bei
  attn_qkv – der f32-Weg ist rechenlastiger und leidet staerker, wenn der Grafiktakt wegen CPU-Last sinkt.
- Kleine Matrizen (1 MB) bleiben bei 30–57 %: Start/Ende eines Dispatches und Barriere (~2–3 µs) dominieren.
- Q6_K (nur down-Experten der Schichten 34, 38, 39, < 1 % der Bytes je Token): 2-Byte-ausgerichtete Bloecke
  → 16-Bit-Ladezugriffe → 29–38 %. Nicht weiter optimiert.

##### Genauigkeit (`ultar-infer kcheck <modell>`, `cargo test --release`)
Fehlermass: max |gpu − ref| / max |ref| (normweise) gegen `quant::dequant_row` mit f64-Summen, echte Tensoren,
x gleichverteilt in [−1, 1]. f32-Weg: alle Matvec-Formate, N = 1/3/16, MoE gate+up/down (Q4_K, Q5_K, Q6_K),
Router F32/BF16 (IDs identisch), Normen, Elementweise, Embedding, Argmax: **max. 9,6e-7** (Grenze 1e-3).
8-Bit-x-Weg (Q8_0/Q4_K/Q5_K, N = 1/5/16): **3,3e-3 … 5,1e-3** (Grenze 1e-2; Rundung der Aktivierungen auf 8 Bit
je 32er-Block, wie llama.cpp sie auf dem Prozessor ebenfalls macht). Fuer die Pruefung gegen die CPU-Referenz
(Logits < 1e-2, Top-1 gleich) muss Agent C das am echten Modell bestaetigen; sonst f32-Weg nehmen.

#### 6. Geruest-Token (`ultar-infer tokbench <modell> 1,2,4,8 [Token]`)

Ein Befehlspuffer je Schritt: Embedding (IDs vom vorigen Argmax) → 40 Schichten (Norm, alle Matvecs der Schicht,
Router+Top-8, geteilter Experte, MoE gate+up/down, Gate, Residuen) → Norm → Ausgabekopf → Argmax. Es fehlen nur
Attention-/DeltaNet-Kern, RoPE, Conv1d (rechnen wenig, lesen kaum Gewichte). Gewichte Copy, Last 2,9–4,2:

| Variante | N | Grafik Median | bestes | Schritte/s | Token/s (×N) | GB/s |
|---|---|---|---|---|---|---|
| f32-Weg | 1 | 55,5–59,9 ms | 49,0 | 16,7–18,0 | 16,7–18,0 | 46–48 |
| 8-Bit-x (Dichte Q8_0 per `quantize_x` + `matvec_q`) | 1 | **51,0–51,7 ms** | 44,6 | 19,3–19,6 | 19,3–19,6 | 53 |
| f32-Weg | 4 | 103–105 ms | 90 | 9,5–9,7 | 38–39 | 44 |
| 8-Bit-x | 4 | **79,6 ms** | 78,8 | 12,6 | **50** | – |
| f32-Weg | 8 | 166 ms | 149 | 6,0 | 48 | 42 |

Profil N=1 (Marken je Abschnitt, 8-Bit-x-Weg): Attention-Matvecs 17,2 ms, attn_output/ssm_out 6,8 ms,
Router+geteilter Experte 3,5 ms, MoE gate+up 7,4 ms, MoE down 5,6 ms, Ausgabekopf 8,6 ms, Normen/Elementweise
1,9 ms. Ideal bei 79,9 GB/s waeren 34 ms je Token (2,75 GB).
Wanduhr je Schritt = Grafikzeit (Abschicken/Warten kostet < 0,5 ms).

Folgerung fuer 75 t/s: N=1 allein reicht nicht (Bandbreitengrenze 29 t/s). Mit gebuendelter Pruefung (N=4: 79,6 ms
fuer 4 Spalten; MoE-Bytes wachsen mit N, dichte Bytes nicht) und MTP-Entwurf sind bei hoher Annahmerate
~40–50 t/s in Reichweite dieser Kerne; fuer 75 t/s muessen v. a. die dichten Q8_0-Matvecs bei N=4–8 und
die MoE-Teile weiter zulegen (siehe offene Punkte).

#### 7. Was nicht geholfen hat / gescheitert ist

- Erste Matvec-Fassung (Lane je Blockpaar, 17 einzelne 32-Bit-Ladezugriffe mit 68 Byte Abstand zwischen Lanes,
  x mit 256 Byte Abstand): 25–26 GB/s fuer Q8_0, 4–8 % bei N=16. Ursache: nicht zusammenhaengende Zugriffe
  (viele Cachezeilen je Ladebefehl). Neu: Lane l ↔ 4 Werte l eines Blockpaars, benachbarte Lanes lesen
  benachbarte Woerter (Shuffle fuer den 2-Byte-Versatz), K-Quants ein qs-Wort je Lane → 2× schneller.
- Subgruppe 32 statt 16: deutlich schlechter (Register). R = 4 Zeilen je Subgruppe: schlechter als R = 2.
- Mehrere Blockpaare je Schleifendurchlauf (U = 2/4/8): kein Gewinn → U = 1.
- K-Aufteilung auf mehrere Subgruppen fuer kleine Matrizen (`ULTAR_KST`): kein Gewinn → aus.
- MoE down mit einer Arbeitsgruppe je Zeile (8 Subgruppen = 8 Plaetze, Summe ueber Shared Memory): nicht schneller
  als eine Subgruppe je Zeile mit Schleife → alte Fassung behalten.
- Ein einziger Kern mit 16 Spalten (f32-Weg): 5–7 % der Decke (Registerueberlauf) → automatische Aufteilung.
- `GL_EXT_integer_dot_product` kennt das glslc 2023.8 auf .12 nicht (auch glslangValidator 15.1 nicht) →
  OpSDot ueber `GL_EXT_spirv_intrinsics` (`spirv_instruction(id = 4450)`), `spirv-val` ok.
- Ohne Barrieren (nur Messung) war das Geruest nicht schneller (eher langsamer) – Barrieren kosten wenig.
- Speichertyp „HOST_CACHED“ ist auf ANV **nicht** HOST_COHERENT → ohne flush/invalidate falsche Ergebnisse;
  `Buffer::write/read` erledigen das jetzt.

#### 8. Offene Punkte

1. 8-Bit-x-Weg auch fuer MoE gate+up/down (DP4a) – vermutlich +10–15 % in diesen Teilen.
2. Dichte Q8_0 mit N = 4–8 (spekulatives Pruefen): heute ~2,1 ms je zusaetzlicher Spalte am Ausgabekopf.
3. Kleine Matrizen (geteilter Experte 1,1 MB, Router, alpha/beta) zusammenlegen: z. B. shexp gate/up ueber
   `moe_gate_up` (schon so im Geruest), qkv+gate+alpha+beta als ein Dispatch ueber mehrere Tensoren.
4. Q6_K-Kerne (29–38 %).
5. Ladezeit haengt am Seitencache: wenn andere Sitzungen ihn verdraengen, liest Copy/Private von der Platte
   (gemessen bis 67 s). Abhilfe waere O_DIRECT-Lesen mit mehreren Anfragen (ein Thread) direkt in den
   Geraetespeicher.
6. `src/lib.rs` (Hauptsitzung) um `pub mod vk;` ergaenzt; `Cargo.lock` eingecheckt; `src/main.rs` nur um
   Unterbefehle `tensors`, `vkinfo`, `bw`, `kbench`, `kcheck`, `tokbench` erweitert.

#### 9. Dateien

- `system/hal/ultar-hal-vk/src/{ctx,buffer,pipeline,cmd,map,import}.rs` (seit dem Umbau; vorher `src/vk/`)
- `src/vk/{weights,kernels,bench,check,tokbench}.rs` mit den Unterordnern `kernels/`, `bench/`, `check/`,
  `tokbench/`, `build.rs` (glslc → SPIR-V, eingebettet)
- `shaders/*.glsl` (Teile), `shaders/*.comp` (Kerne; `mv_*`, `mvq_*`, `moe_*` erzeugt `tools/gen-shaders.sh`)
- `tests/vk_kernels.rs` (ueberspringt ohne Grafik/Modell)

### Teil C – Vorwärtsrechnung auf der Grafik, Bench, MTP

Stand 05.12.2026, Server .12 (Core Ultra 9 285H, Arc 140T, Mesa ANV). Alle Zahlen gemessen; Last steht dabei
(`uptime`, 1-min-Mittel). Auf .12 liefen fremde Sitzungen (`/root/ui`-Bauten/-Tests, zwei `ultar-camerad` mit je
100 % CPU, zeitweise Agent D, ein ruhender `llama-server`). Messlaeufe starten ueber `c-tools/quiet.sh` (wartet auf
Last < 7 und keine fremden Grafik-Laeufe); Schwankungen ±10 % bleiben.

**Vorgabe des Inhabers (05.12., verbindlich):** Geschwindigkeit darf keine Qualitaet kosten. Massstab und Zielmodell
ist das **Original** `Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf`; dense5 (Hebel 1) nur Nebenmessung. 8-Bit-Aktivierungen nur
als Standard, wenn verlustfrei (Top-1 identisch, KL < 1e-4 im Mittel, PPL gleich) – **das ist nicht der Fall
(Abschnitt 3), Standard ist deshalb der f32-Weg**, 8-Bit nur als Schalter (`--q8`, `--q8moe`).
MTP-Spekulation ist greedy-identisch geprueft (Abschnitt 6) und der Hauptweg zu mehr Token/s.

#### 1. Was gebaut ist

| Teil | Datei | Inhalt |
|---|---|---|
| Sequenz-Kerne | `shaders/conv_step.comp` | kausale Conv1d (Kern 4) + SiLU, Zustand f32 [8192][3], Token fuer Token ueber n Spalten, optional Sicherung je Spalte |
| | `shaders/dn_step.comp` | Gated-DeltaNet-Schritt, **ein Dispatch je Schicht**: Zustand f32 32×128×128 im Geraetespeicher; eine Subgruppe (16 Lanes × 8 Werte) haelt 2 Zeilen j in Registern ueber alle Spalten des Blocks; L2-Norm q/k, β = sigmoid, g = softplus(a+dt)·A, Zerfall, Delta-Regel, Ausgabe – alles im Kern |
| | `shaders/dn_gnorm.comp` | gated RMSNorm je Kopf (RMSNorm · ssm_norm · silu(z)) |
| | `shaders/attn_prep.comp` | q/k RMSNorm je Kopf, RoPE NEOX (erste 64 Dim., cos/sin-Tabelle in f32 genau wie die CPU-Referenz), K/V → KV-Cache (f16, `--kv32` f32) an Position pos[0]+c |
| | `shaders/attn_part.comp`, `attn_reduce.comp` | volle Attention mit geteilter Softmax: Abschnitte à 128 Positionen, Arbeitsgruppe = (Abschnitt, KV-Kopf, Spalte) fuer die 8 Query-Koepfe des KV-Kopfes; Zusammenfuehrung + ·sigmoid(Gate). L = pos[0]+c+1 aus dem Geraetepuffer (kausal im Block); leere Abschnitte enden sofort → ein Befehlspuffer fuer jede Laenge bis `--ctx` (Standard 4096, getestet bis 8192 Puffer) |
| | `shaders/seq_advance.comp` | Schrittzaehler: st[0] += n, optional out_ids[st[1]++] = tok[0] |
| | `shaders/mvf_q8_0.comp` | **exakter Q8_0-Matvec mit f32-x** (keine 8-Bit-Rundung): Einheiten wie Agent Ds mvx (Blockpaar je Lane, 16-Byte-Ladezugriffe, alle N Spalten gegen die Gewichtsregister → Gewicht je Aufruf einmal gelesen), 8 Lanes je Zeile |
| Rust | `src/vk/kernels_seq.rs` | `SeqKernels` (eigener Pipeline-Cache, Aufrufe der Kerne oben, `matvec_f`) |
| | `src/gpu/model/` | `GpuModel`: Puffer, Aufzeichnung eines Blocks (n = 1…16 Spalten) ueber 40 Schichten + Ausgabekopf + Argmax + Zaehler, Prefill, Decode, Logits |
| | `src/gpu/run.rs`, `cli.rs` | `gen`, `bench`, `gcheck`, `ppl`, Profil |
| | `src/gpu/spec.rs` | MTP-Spekulation (`spec`) |
| Tests | `tests/gpu_seq.rs` | Conv, DeltaNet, Attention (L bis 300, 3 Abschnitte, KV f32/f16), mvf (K 512/2048/4096, N 1/3/8/11) gegen f64: max. rel. Fehler 1,3e-7 / 1,9e-7 / 4,0e-7 (f16: 5,1e-6) / ≤ 1,6e-7 |

Unterbefehle: `gen <modell> <prompt|@datei> <n> [--chat] [--reps K] [--q8|--q8moe] [--kv32]`,
`bench <modell> [--profile] [--reps K] [--q8|--q8moe]`, `gcheck <modell> <ref-ordner> [--bs 16,1] [--both] [--kv32]`,
`ppl <modell> @text [--n 1024] --q8|--q8moe`, `spec <modell> <prompt> <n> [--chat] [--k 1,2,3] [--subset datei]
[--adaptive] [--vocab R] [--runs R] [--profile]`, `vocab <modell> <ausgabe> <n> <dateien…>`; `gen … --k K
[--adaptive] [--subset datei]` erzeugt mit MTP. Werkzeuge: `tools/mkvocab.sh` (Teilvokabular), `tools/gen-moeg.sh`.
Aenderungen an fremden Dateien (nur Erweiterungen): `src/lib.rs` (`pub mod gpu;`), `src/vk/mod.rs`
(`pub mod kernels_seq;`), `src/main.rs` (Unterbefehle + Kopfkommentar). Zweig `d-kern` ist eingemischt
(`705506a`); dessen Kerne nutze ich fuer `--q8/--q8moe` (rmsnorm_q, mvx inkl. Q6_K, moe_*_q, matvec_q_gated).

##### Decode-Schritt = ein vorab aufgezeichneter Befehlspuffer
Embedding liest tok[0] (Geraetespeicher) → 40 Schichten → output_norm → Ausgabekopf → Argmax schreibt tok[0] →
`seq_advance` zaehlt st[0] (Position = KV-Laenge) hoch und haengt den Token an `out_ids`. Kein Wert je Token kommt
aus Push-Konstanten; derselbe Befehlspuffer laeuft ohne Prozessor-Eingriff beliebig oft, auch K Schritte je Submit
(`--reps K`). Je Token nur `submit` + Fence-Wait. Residuen direkt per `accumulate` (ssm_out/attn_output, beide
MoE-down), sigmoid(Gate) des geteilten Experten im Abschnitt von Top-8 → 11 Abschnitte je Schicht.
`--reps 4` bringt +2 % (18,14 → 18,51 t/s, Original f32).

##### Prefill
Prompt in Bloecken zu 16 Spalten (`--bs`), dichte Teile/MoE ueber die n-Spalten-Kerne, Conv/DeltaNet/Attention je
Block in einem Dispatch Token fuer Token. Nur der letzte Block rechnet den Ausgabekopf. Block 16 und 1 liefern
bitgleiche Logits (gcheck `--bs 16,1`, identische Fehlerzahlen).

#### 2. Richtigkeit (Lehrerzwang gegen `cpu-gen --dump-logits`, 3 Prompts en/ar/code × 32 Token)

Fehlermass je Schritt: max|gpu−ref| / max|ref|. Referenz `c-tools/ref.sh` (Prompts wie `tools/ref-check.sh`).

| Modell | Weg | KV | Top-1 gleich | max. rel. Fehler |
|---|---|---|---|---|
| **Original** | **f32 (Standard, mvf)** | f32 | **96/96** | **1,45e-6** (Block 16 und 1 gleich) |
| | f32 | f16 | 96/96 | 4,3e-2 (en Schritt 5), gegen CPU mit f16-KV (`ref/orig16`): **2,2e-5** |
| | 8-Bit dicht (`--q8`) | f32 | **93/96** | 1,3e-1 |
| | 8-Bit dicht+MoE (`--q8moe`) | f32 | **94/96** | 1,8e-1 |
| dense5 | f32 | f32 | 96/96 | 1,0e-6 |
| | `--q8` / `--q8moe` | f32 | 95/96 / 94/96 | 6,3e-2 / 6,2e-2 |

- Die f16-KV-Ausreisser kommen allein aus der f16-Rundung des KV-Caches (gleich gerundete CPU-Referenz: 2,2e-5).
  f16 ist Standard (halber Speicher, wie llama.cpp); `--kv32` fuer die genaue Abnahme. Top-1 ist in beiden 96/96.
- 8-Bit-Abweichungen nur an Fast-Gleichstaenden (Abstand 0,007–0,26), aber nicht verlustfrei → nur Schalter.

#### 3. 8-Bit gegen f32: Perplexitaet und KL (`ppl`, Original, 1023 Positionen, KV f16)

| Text | Weg | PPL f32 | PPL 8-Bit | ΔNLL ± SE | KL Mittel | KL max | Top-1 gleich |
|---|---|---|---|---|---|---|---|
| llama.cpp README (en/Markdown) | `--q8` | 3,2089 | 3,1875 | −0,0067 ± 0,0062 | **1,19e-2** | 0,74 | 995/1023 |
| | `--q8moe` | 3,2089 | 3,2208 | +0,0037 ± 0,0067 | **1,50e-2** | 1,21 | 988/1023 |
| Teil A (de) | `--q8` | 14,82 | 14,74 | −0,0057 ± 0,0049 | **9,6e-3** | 0,76 | 988/1023 |
| | `--q8moe` | 14,82 | 14,73 | −0,0061 ± 0,0048 | **8,9e-3** | 0,28 | 981/1023 |

PPL innerhalb der Streuung gleich, aber **KL ≈ 1e-2 (Ziel < 1e-4) und 2,7–4,1 % andere Argmax** → 8-Bit ist nicht
verlustfrei. **Standard bleibt f32.**

#### 4. Bench (Format wie llama-bench, je 2 Laeufe nach Vorlauf, `bench` gegen `llama-bench -p 64,512 -n 128 -r 2`)

**Original UD-Q4_K_XL** (04:14–04:22, Last 2,3–6,4; llama.cpp direkt davor/danach):

| Weg | pp64 | pp512 | tg128 | GB/s beim Erzeugen |
|---|---|---|---|---|
| llama.cpp davor | 93,72 ± 2,06 | 221,18 ± 8,05 | 14,73 ± 0,01 | |
| **ultar-infer f32 (Standard, verlustfrei)** | 50,91 ± 0,46 | 51,34 ± 0,18 | **18,14 ± 0,01** | 49,9 (2,751 GB/Token) |
| ultar-infer f32, `--reps 4` | | | 18,51 ± 0,02 | |
| ultar-infer `--q8moe` (nicht verlustfrei) | 85,09 ± 0,27 | 77,75 ± 11,32 | 13,13 ± 0,00 | 36,1 |
| llama.cpp danach | 109,15 ± 0,96 | 270,77 ± 5,01 | 16,05 ± 0,23 | |
| **ultar-infer f32 + MTP** (greedy-identisch, Abschnitt 6) | | | **22–32** je nach Text | |

Ladezeit 8,7 s (Seitencache warm; bis 43 s, wenn fremde Laeufe den Seitencache verdraengt haben).

**dense5 (Nebenmessung)** (03:24–03:30, Last 3,6–5,4): llama.cpp pp64 108,80 / pp512 252,97 / tg128 17,81 (danach
107,38 / 211,22 / 16,04); ultar-infer f32 47,76 / 48,36 / 22,44 (46,8 GB/s); `--q8moe` 106,32 / 106,63 / **26,25**.
(Vor dem Einmischen von d-kern und vor mvf.)

#### 5. Wo die Zeit hingeht (Decode, Original, f32, Profil-Marken, 04:22, Last 6,3)
Grafikzeit 50,1 ms je Schritt (mit Marken; ohne ≈ 54 ms Wanduhr bei 18,1 t/s):

| Abschnitt | ms | % |
|---|---|---|
| Matvec qkv/gate/alpha/beta (30 lineare Schichten) | 12,8 | 25,5 |
| Ausgabekopf Q8_0 + Argmax | 7,7 | 15,3 |
| MoE gate+up (+ geteilter Experte down) | 7,4 | 14,7 |
| Matvec ssm_out/attn_output | 6,6 | 13,2 |
| MoE down | 5,1 | 10,2 |
| Router + geteilter Experte gate/up | 3,9 | 7,7 |
| Matvec q/k/v (10 volle Schichten) | 3,2 | 6,3 |
| DeltaNet (Conv, Schritt, gated Norm) | 1,9 | 3,8 |
| Normen/Elementweise | 0,9 | 1,9 |
| Attention (Norm, RoPE, KV, Softmax) | 0,7 | 1,4 |

Dichte Q8_0-Matvecs (mvf) ~57–74 GB/s, Ausgabekopf 540 MB in 7,7 ms = 70 GB/s; MoE f32 (alte Kerne von Agent B,
ohne Experten-Dedup) und Router F32 sind die naechsten Hebel fuer den verlustfreien Weg.
mvf gegen den alten f32-Matvec (gleiche Last): Schritt 64,5 → 55,9 ms; qkv 17,8 → 14,8, ssm_out/attn_output
10,1 → 8,2, Kopf 10,6 → 7,4 ms.

#### 6. MTP-Spekulation (`spec`, Original, f32, greedy-identisch)

Ablauf und Rechnung: Kopf von `src/gpu/spec.rs`. MTP-Eingang ist der normierte Endzustand (output_norm bzw.
shared_head_norm des vorigen MTP-Schritts) – Versuch ohne Endnorm (`ULTAR_MTP_H=raw`): Annahme 67 % statt 69 %
(en, k=1) → normiert bleibt. Je Runde: Pruefblock (k+1 Spalten, Zustandssicherung, Argmax je Spalte), Prozessor
zaehlt Treffer, ein Befehlspuffer fuer Ruecksprung + MTP-Nachlauf + k−1 Entwuerfe. **In allen Laeufen (3 Prompts,
k = 1…7, voller Kopf, Teilvokabular, anpassbares k) war die Ausgabe Token fuer Token gleich der ohne Entwurf.**

Prompts (`--chat`, 128 Token): en „Write a short story about a robot learning to paint.“, code „Write a Python
function that parses a CSV file …“, ar „اكتب فقرة قصيرة عن تاريخ مدينة دمشق.“ Messung 04:41–04:52, Last 3–4,5, je 1 Lauf.

**Pruefzeit je Spaltenzahl N = k+1** (Grafik, Mittel ueber alle Laeufe): N=2 63–71 ms, N=3 80–86, N=4 94–107,
N=5 108–125, N=6 130–145, N=7 146–163, N=8 165–181 ms (N=1 ohne Entwurf ≈ 50–54 ms). Je weitere Spalte ≈ 17 ms –
fast nur MoE (die 8 Experten je Spalte sind meist verschieden) und der f32-Ausgabekopf.

**Entwurfskosten je Token:** voller Kopf (Q8_0, 540 MB) 9–11 ms; Teilvokabular 65536 Zeilen 3,9–5,3 ms;
32768 3,1–4,1 ms.

| Prompt | ohne Entwurf | voller Entwurfskopf: bestes k | Teilvokabular 65536: bestes k | Annahme Pos. 1 (voll / 65536) |
|---|---|---|---|---|
| code | 19,8–20,8 t/s | k=2 27,1 (k=3 27,0, k=4 26,2) | **k=4 32,1 t/s** (k=3 31,5) | 94 % / 94 % |
| en | 18,0–18,3 | k=1 20,9 | k=1 22,0 | 69 % / 67 % |
| ar | 17,8–17,9 | k=1 21,9 | k=2 22,2 | 78 % / 65 % |

Annahme je Position (bedingt), code voller Kopf k=7: 88 / 87 / 85 / 76 / 85 / 91 / 90 %; en k=4: 66 / 47 / 44 / 27 %;
ar k=4: 82 / 57 / 33 / 17 %. Fuer en/ar wurde in keinem Lauf mehr als 4 Entwuerfe hintereinander angenommen.

**Teilvokabular fuer den Entwurfskopf** (`ultar-infer vocab`, `spec --subset`, `tools/mkvocab.sh`): die n
haeufigsten Token aus lokalen Texten (Arabisch 93 Dateien ×3 gewichtet: ibis-office-i18n, ar-SY-Dokumente,
ar.ftl; Englisch 54 llama.cpp-Dokumente; Code 174 C++/Python/Rust-Dateien; 2,66 Mio. Token, 27 948 verschiedene;
Rest bis n mit den kleinsten IDs aufgefuellt). Kompakte Kopie der Kopfzeilen (65536 × 2176 B = 143 MB), Argmax-Index
→ Token-ID per `map_id`. Geprueft wird immer mit dem vollen Kopf → Ausgabe unveraendert.
Befund zum frueheren Einbruch (`--vocab 32768` = einfach die ersten 32768 IDs): fuer Arabisch Annahme **4 %**
(arabische Token haben hohe IDs) – die Teilmenge war falsch gewaehlt, nicht falsch abgebildet. Mit der
Haeufigkeitsliste: code/en praktisch wie voller Kopf, ar 65 % statt 78 % (der arabische Textbestand ist klein,
fehlende Token liegen ausserhalb der Liste; 32768 und 65536 geben fuer ar dieselbe Annahme, weil nur 28k Token
vorkamen). Rueckfall auf den vollen Kopf bei unsicherem Teil-Argmax ist **nicht** umgesetzt (offen).

##### 6b. Anpassbares k (`--adaptive`, k ≤ kmax, Start 2; Teilvokabular 65536; 04:55–05:05, Last 2,7–4,4, 2 Laeufe)
Die Zahl der Entwuerfe je Runde aendert nur die Arbeit, nicht das Ergebnis (geprueft: gleich ohne Entwurf).

| Regel | code | en | ar |
|---|---|---|---|
| alles angenommen → k+1, nichts → k−1 (kmax 3) | 31,8 | 19,2 | 20,5 |
| k = ⌊gleitendes Mittel⌋+1 (kmax 4) | 28,3 | **22,7** | **22,8** |
| **alles angenommen → k+1, sonst ⌊Mittel⌋+1 (kmax 4) – eingebaut** | 30,9 | 21,3 | 22,3 |
| bestes festes k (zum Vergleich) | 32,1 (k=4) | 22,0 (k=1) | 22,2 (k=2) |

Eingebaute Regel liegt je Text 0–4 % unter dem besten festen k, ohne k vorher zu kennen. Feinabstimmung offen.
Gebrauch: `ultar-infer gen <modell> <prompt> <n> --chat --k 4 --adaptive --subset vocab/sub65536.bin`.

**Baum-Entwurf (Top-2 je Position):** nicht gebaut. Grund (gemessen): jede weitere Pruefspalte kostet ≈ 17 ms,
N=8 ≈ 170 ms; ein Baum mit 2 Kandidaten je Ebene braucht fuer Tiefe 3 schon 7–14 Spalten. Dazu muesste der
DeltaNet-/Conv-Kern je Spalte vom Zustand des Elternknotens starten (heute Kette) und die Attention eine Baummaske
bekommen. Bei 17 ms je Spalte bringt das erst etwas, wenn die MoE-Pruefkosten je Spalte deutlich sinken.

**Gruppierte MoE fuer den Pruefblock** (`ULTAR_MOEG=1`, Kerne `moeg_*`): jeden in einem Block gewaehlten Experten
einmal lesen und fuer alle Spalten rechnen. Gemessen **langsamer** (N=4: MoE 67,8 statt 55 ms; N=1 14,4 statt
12,5 ms): benachbarte Token waehlen ueberwiegend verschiedene Experten (wenig zu sparen), dafuer rechnet der Kern
jeden Experten fuer alle Spalten und braucht 2 Abschnitte mehr. Zudem lag der Logit-Fehler gegen die CPU-Referenz
(KV f32) bei 3,5e-2 statt 1,5e-6 (Top-1 96/96) – Ursache nicht gefunden. → aus.

#### 7. Gescheitertes / Befunde
- **mvf mit aufgerollter Spaltenschleife:** bei N=4 ~10× langsamer (Pruefblock 534 ms statt 92 ms) – der Uebersetzer
  hielt x aller Spalten in Registern (Ueberlauf). `[[dont_unroll]]` auf der Spaltenschleife behebt es.
- mvf mit R = 2/4 Zeilen je Lane: 6× bzw. 1,6× langsamer (Register). 4 Lanes je Zeile schlechter als 8; 16 ≈ 8.
- **`--q8moe` bei MTP nicht greedy-identisch** (dense5: erste Abweichung bei Token 22–49): die MoE-Kerne mit
  Experten-Dedup rechnen je nach Blockzusammensetzung anders. Mit f32 sind alle Laeufe identisch.
- **Teilvokabular fuer Entwuerfe (`--vocab 32768`)**: fuer Englisch/Code fast gleiche Annahme wie voll, fuer
  **Arabisch unbrauchbar** (Annahme 4 %, arabische Token-IDs liegen hoeher) → Standard ist volles Vokabular.
- `--q8moe` auf dem Original langsamer als f32 (tg128 13,1 statt 18,1 t/s, zwei Messungen; Ursache nicht untersucht; auf dense5 dagegen 26,3 statt 22,4).
- Einmal lieferte die Zeitstempel-Differenz eines Pruefblocks einen negativen Wert (−105 s im Mittel einer Reihe);
  nur die Anzeige betroffen, Wanduhr-t/s stimmen.
- Erster gcheck-Lauf langsam: Lesen der Logits direkt aus Geraetespeicher (ungecacht) ~1 s je MB → Kopie in einen
  Prozessor-gecachten Puffer.
- GLSL: `out` ist ein Schluesselwort. `pkill -f` mit dem eigenen Muster in der ssh-Zeile beendet die eigene Shell.
  Lange Laeufe ueber ssh im Vordergrund brechen ab, wenn die Verbindung kurz weg ist → `nohup … &`.
- Prefill ist langsam (pp512 51 t/s f32 gegen 220–270 bei llama.cpp): Bloecke zu 16 Spalten mit Matvec-Kernen,
  MoE f32 liest jeden Experten je Spalte. Braucht Matmul-/gruppierte MoE-Kerne (offen).

#### 8. Offene Punkte
1. **Verlustfreie Geschwindigkeit:** MoE f32 (Kerne von Agent B, 60–77 % der Decke) und Router F32 sind beim
   Erzeugen ~33 % der Zeit und bestimmen die Pruefkosten je Spalte (≈ 17 ms). Ein f32-x-MoE-Kern in Einheiten-Bauart
   (wie mvx/mvf) ist der naechste Hebel; die 8-Bit-Kerne von Agent D sind schneller, aber nicht verlustfrei.
2. Pruefblock N=4 liegt bei 94–107 ms (Geruest 8-Bit: ~60 ms) – Abstand fast ganz MoE f32 + f32-Kopf.
3. Teilvokabular: arabischer Textbestand vergroessern; Rueckfall auf den vollen Kopf bei unsicherem Teil-Argmax.
4. Baum-Entwurf erst, wenn eine Pruefspalte deutlich billiger ist (Abschnitt 6).
5. Prefill (pp512 51 t/s) braucht Matmul-/gruppierte Kerne fuer viele Spalten.
6. `--q8moe` auf dem Original langsamer als f32 – an Agent D/Hauptsitzung (Profil fehlt).
7. Gruppierte MoE (`ULTAR_MOEG=1`): Ursache des Logit-Fehlers 3,5e-2 ungeklaert (abgeschaltet).

### Teil D – Kerne für mehrere Spalten

Stand 05.12.2026, Server .12 (Core Ultra 9 285H, Arc 140T, Mesa 25.2 ANV), Decke 79,9 GB/s (Teil B).
Alle Zahlen gemessen. Auf .12 liefen fremde Sitzungen (2 × `ultar-camerad` mit je 100 % CPU, Testlaeufe aus
`/root/ui`, `llama-server`, zeitweise Agent C mit `ultar-infer spec` auf derselben Grafik). Messungen ab 02:41
starten erst, wenn `d-quiet.sh` „ruhig“ meldet (kein fremdes ultar-infer/llama-bench, llama-server < 5 % CPU,
ab 03:05 zusaetzlich Last < 8). Kernzeiten schwanken trotzdem um ±10–20 %; Last steht je Messung dabei.
Skripte: `/root/rw/d-bench.sh`, `d-tb.sh`, `d-sweep.sh`, `d-quiet.sh`, `d-kc.sh`, `d-isa.sh`; Logs `/root/rw/d-logs/`.

#### 1. Ergebnis in Kuerze

- **Neuer 8-Bit-x-Weg „Einheiten-Kerne“ (`mvx_*`)** fuer Q8_0, Q4_K, Q5_K, **Q6_K**: eine Lane rechnet 64
  zusammenhaengende Werte einer Zeile („Einheit“) mit 16-Byte-Vektorladezugriffen (statt 4 Werte je Lane bzw.
  16-Bit-Einzelzugriffe), Gewichte der Einheit in Registern, dann **alle N Spalten** gegen diese Register →
  jedes Gewicht wird je Aufruf genau einmal gelesen (bis 8 Spalten je Dispatch, mehr wird geteilt).
  `matvec_q` nutzt ihn automatisch (Signatur unveraendert), `has_q` kennt jetzt auch Q6_K.
- Ziel Zeit(N=4) ≤ 1,3 × Zeit(N=1), Zeit(N=8) ≤ 1,6 × Zeit(N=1): **erreicht** fuer Ausgabekopf Q8_0/Q6_K,
  attn_qkv/q/gate, ssm_out/attn_output (Q8_0, Q5_K), alle gate-Experten Q4_K, down-Experten Q6_K;
  knapp verfehlt nur down-Experten Q5_K bei N=8 (1,64–1,75).
- **Q5_K/Q6_K bei N=1 ≥ 75 % der Decke:** Q6_K-Ausgabekopf 96–97 %, attn_qkv Q5_K 81–95 %, ssm_out/attn_output
  Q5_K 75–86 %. Auch der f32-Weg fuer Q6_K ist neu (32-Bit-Vektorladen, `*_q6_kx`): Ausgabekopf 15,2 → 7,5–8,9 ms.
- **MoE mit 8-Bit-x** (`moe_gate_up_q`, `moe_down_q`) inkl. **Experten-Dedup ueber Spalten**: waehlen mehrere
  Spalten denselben Experten, wird er nur einmal gelesen. Genauigkeit: Kern = 8-Bit-Referenz bis 1e-6;
  Abweichung zu exakt down ≤ 7,8e-3, gate·up (Produkt zweier gerundeter Werte) ≤ 1,34e-2.
- **`matvec_multi`** (mehrere Matrizen, auch gemischte Formate inkl. F32, ein Dispatch): richtig, aber im Geruest
  **kein messbarer Gewinn** (Dispatches ohne Barriere dazwischen ueberlappen ohnehin).
- **Verschmolzene Kerne gegen Barrieren** (`rmsnorm_q`, `quantize_x_op`, `matvec_q_gated`, Residuum per
  `accumulate`): ohne Barrieren waere das Geruest 10–20 % schneller; die Verschmelzung spart je Schicht
  6 Barrieren und 4 Dispatches, bringt gemessen aber nur 0–6 % (innerhalb der Streuung, s. 4.1).
- **Geruest-Token** (8-Bit-x, beide Modelle) siehe Abschnitt 4: dense5 N=1 45,8 → 32,3–33,8 ms,
  N=4 107,8 → 61,5–63,6 ms, N=8 215,9 → 104,7–110,9 ms (unverschmolzen); verschmolzen 32,5–35,6 / 61,3–63,8 /
  101,8–106,5 ms → bis 30,7 t/s (N=1), 65,2 t/s (N=4 ×4), 78,6 t/s (N=8 ×8, volle Annahme vorausgesetzt).
  Q4_K_XL: N=1 51,0 → 43,6–47,0 ms, N=8 145,9 → 109,9–122,2 ms.

#### 2. Neue/erweiterte Funktionen (`src/vk/kernels.rs`) – fuer Agent C

Bestehende Signaturen sind unveraendert. Neu (zusaetzlich):

```rust
// 8-Bit-x-Matvec: unveraendert aufrufen; intern jetzt Einheiten-Kern (mvx) fuer Q8_0/Q4_K/Q5_K/Q6_K, K % 64 == 0
// (Q6_K: K % 512 == 0). ULTAR_MVQ_OLD=1 nimmt die alten mvq-Kerne (nur Vergleich, ohne Q6_K).
k.matvec_q(rec, &w, w.rows(), &qa, y, y_stride, accumulate)?;
k.has_q(ty); k.x_fits(ty, K);                       // Q6_K jetzt dabei

// MoE mit 8-Bit-x (ersetzt moe_gate_up/moe_down, Ergebnis-Layout gleich):
let qa = k.quantize_x(rec, xn, 2048, 2048, n, qbuf)?;             rec.barrier();
k.moe_gate_up_q(rec, &gate_exps, &up_exps, &qa, ids, 8, h)?;      // h f32 [c][s][512]
rec.barrier();
let qh = k.quantize_x(rec, h, 512, 512, 8 * n, qhbuf)?;           rec.barrier();   // QAct::bytes(512, 8n)
k.moe_down_q(rec, &down_exps, &qh, ids, wts, 8, y, 2048, n, accumulate)?;
// Geteilter Experte: moe_gate_up_q mit ids = Puffer voller Nullen, n_used = 1 (Dedup → 1× gelesen fuer alle Spalten)

// Mehrere Matrizen, dasselbe x, ein Dispatch (≤ 8 Eintraege; Formate Q8_0/Q4_K/Q5_K/Q6_K/F32 gemischt):
use ultar_infer::vk::kernels::MvItem;
k.matvec_multi(rec, &[MvItem::new(&qkv, big), MvItem::new(&gate, z), MvItem::new(&alpha, a), MvItem::new(&beta, b)], &qa)?;
//   MvItem { w, m, y, y_stride, accumulate } fuer Teilzeilen/Abstaende/y +=. Tabelle haelt Kernels (lebt mit Kernels).

// Verschmolzen (sparen je einen Dispatch + Barriere):
let qa = k.rmsnorm_q(rec, x, 2048, Some((norm_w, 2048)), Some((xn, 2048)), 2048, n, eps, qbuf)?; // Norm + QAct (+ f32 xn)
let qo = k.quantize_x_op(rec, EltOp::SiluMul, z, 4096, o, 4096, 4096, n, qobuf)?; // quant(silu(z)·o); auch Mul, SigmoidGate
k.matvec_q(rec, &ssm_out, 2048, &qo, x, 2048, true)?;              // Residuum direkt: x += W·o
k.matvec_q_gated(rec, &down_shexp, 2048, &qhs, x, 2048, gs)?;      // x += sigmoid(gs[c]) · W·hs
k.moe_down_q(rec, &down_exps, &qh, ids, wts, 8, x, 2048, n, true)?; // x += Σ w·down·h
```

Reihenfolge-Hinweis: `matvec_q_gated` und `moe_down_q` schreiben beide ins Residuum → **Barriere dazwischen**
(nicht im selben Abschnitt). Router (F32) bleibt beim f32-Weg (8-Bit-x koennte die Top-8-Auswahl kippen).
Das vollstaendige Beispiel steht in `src/vk/tokbench/fused.rs` → `record` (eine Schicht = 11 Barrieren statt 17).

Umgebung: `ULTAR_RX` (Zeilen je Lane-Gruppe im mvx, Standard 1), `ULTAR_RXD` (moe_down_q, 1), `ULTAR_NSG` (4,
gemessen bester Wert), `ULTAR_Q6_OLD` (alter Q6_K-f32-Kern), `ULTAR_MVQ_OLD`; Geruest: `ULTAR_TB_Q8`,
`ULTAR_TB_NOFUSE`, `ULTAR_TB_MULTI`, `ULTAR_TB_MOE_F32`, `ULTAR_TB_NOBARRIER`, `ULTAR_TB_PROFILE`.

#### 3. Kerne: vorher/nachher (GB/s bzw. % der Decke 79,9 GB/s)

`kbench`, Zeit je Dispatch inkl. Barriere, Mittel ueber 20 Aufrufe durch alle Schichten. 8-Bit-x-Zeilen enthalten
die Quantisierung von x (eigener Dispatch). „vorher“ = `9580e7d` (02:05, Last 3,9–4,4); „nachher“ = Einheiten-Kerne
(Q4_K_XL 02:29 Last 5,6–5,8 und 02:56 Last 5,9 (NSG-Lauf); dense5 02:27 Last 6,2–7,6); Klammer = Wiederholung
02:51–02:52 bei Last 9–12.

##### Q4_K_XL (dichte Teile Q8_0)

| Kern | N | vorher f32 µs (%) | vorher 8-Bit-x µs (%) | **nachher 8-Bit-x µs (%)** | N/N=1 |
|---|---|---|---|---|---|
| Ausgabekopf Q8_0 540 MB | 1 | 11186 (60) | 8380 (81) | **6924 (98)** (7331/92) | 1 |
| | 4 | 13861 (49) | 10867 (62) | **7205 (94)** (7630/89) | 1,04 |
| | 8 | 21567 (31) | 19891 (34) | **7850 (86)** (8093/84) | 1,13 |
| attn_qkv Q8_0 17,8 MB | 1 | 389 (57) | 322 (69) | **257 (87)** | 1 |
| | 4 | 508 (44) | 413 (54) | **270 (83)** | 1,05 |
| | 8 | 765 (29) | 727 (31) | **322 (69)** | 1,25 |
| ssm_out Q8_0 4096→2048 | 1 | 229 (49) | 174 (64) | **138 (81)** | 1 |
| | 4 | 301 (37) | 229 (49) | **144 (78)** | 1,04 |
| | 8 | 436 (26) | 351 (32) | **183 (61)** | 1,33 |
| attn_output Q8_0 | 1 | 235 (47) | 172 (65) | **141 (79)** | 1 |
| | 4 | 311 (36) | 227 (49) | **148 (75)** | 1,05 |
| | 8 | 423 (26) | 394 (28) | **185 (60)** | 1,31 |
| ffn_up_shexp Q8_0 1,1 MB | 1 / 4 / 8 | 40 / 54 / 51 | 46 / 53 / 56 (30/26/25 %) | **25 / 29 / 36 (55/48/39 %)** | |
| gate-Experten Q4_K (alle, 151 MB) | 1 | 2307 (82) | 2108 (90) | **1836 (103)** | 1 |
| | 4 | 4592 (41) | 3630 (52) | **2105 (90)** | 1,15 |
| | 8 | 9467 (20) | 10195 (19) | **2604 (73)** | 1,42 |
| down-Experten Q5_K (alle) | 1 | 3603 (64) | 2754 (84) | **2403 (96)** | 1 |
| | 4 | 8641 (27) | 4752 (49) | **3217 (72)** | 1,34 |
| | 8 | 14913 (15) | 11765 (20) | **4223 (55)** | 1,76 |
| down-Experten Q6_K (alle) | 1 | 7102 (39) | – | **3294 (84)** | 1 |
| | 4 | 20013 (14) | – | **3599 (77)** | 1,09 |
| | 8 | 37962 (7) | – | **4799 (57)** | 1,46 |
| MoE gate+up Q4_K 8×(2048→512)·2 | 1/4/8 | 142/524/1039 (83/90/91) | – | **149/506/1103 (79/87/78)** | |
| MoE down Q5_K 8×(512→2048) | 1/4/8 | 101/391/709 (71/74/81) | – | **99/344/709 (73/79/74)** | |
| MoE down Q6_K | 1/4/8 | 261/967/1643 (33/36/42) | – | **109/379/774 (79/85/81)** | |

MoE-Bytes = 8 Experten je Spalte (zufaellig, kaum doppelt). Mit „geteilten“ Experten (Spalte c nimmt die
Experten von Spalte c/2) liest der 8-Bit-Weg je Aufruf nur die verschiedenen Experten: N=4 gate+up 298 µs statt
494, down Q5_K 195 statt 330 µs (02:51). Der alte f32-Weg liest jeden Experten je Spalte.

##### dense5 (dichte Teile Q5_K, K/V + Ausgabekopf Q6_K)

| Kern | N | vorher f32 µs (%) | vorher 8-Bit-x µs (%) | **nachher 8-Bit-x µs (%)** | N/N=1 |
|---|---|---|---|---|---|
| Ausgabekopf Q6_K 417 MB | 1 | 15235 (34) | – (kein 8-Bit) | **5357 (97)** (5404/97) | 1 |
| | 4 | 33600 (16) | – | **5498 (95)** (5488/95) | 1,03 |
| | 8 | 65659 (8) | – | **6393 (82)** (6396/82) | 1,19 |
| attn_qkv Q5_K 11,5 MB | 1 | 227 (64) | 190 (76) | **152 (95)** (177/81) | 1 |
| | 4 | 448 (32) | 345 (42) | **173 (84)** (188/77) | 1,14 |
| | 8 | 830 (17) | 792 (18) | **238 (61)** (234/62) | 1,57 |
| attn_gate Q5_K | 1/4/8 | 108/222/426 (67/33/17) | 112/177/409 (64/41/18) | **82/101/140 (88/71/52)** | 1,23/1,71 |
| ssm_out Q5_K 4096→2048 | 1 | 134 (54) | 99 (73) | **87 (83)** | 1 |
| | 4 | 299 (24) | 170 (42) | **98 (73)** | 1,13 |
| | 8 | 540 (13) | 454 (16) | **122 (59)** | 1,41 |
| attn_output Q5_K | 1/4/8 | –/295/531 | 96/160/417 (75/45/17) | **87/93/114 (83/78/63)** | 1,07/1,31 |
| ffn_up_shexp Q5_K 0,7 MB | 1/4/8 | 27/40/89 | 28/53/78 (32/17/12 %) | **18/22/29 (50/41/31 %)** | |
| gate-Experten Q4_K (alle) | 1 | 2290 (83) | 2024 (93) | **1964 (96)** | 1 |
| | 4 | 4385 (43) | 3847 (49) | **2102 (90)** | 1,07 |
| | 8 | 8751 (22) | 10237 (18) | **2875 (66)** | 1,46 |
| down-Experten Q5_K (alle) | 1 | 3072 (75) | 2679 (86) | **2478 (93)** | 1 |
| | 4 | 7140 (32) | 4855 (48) | **2916 (79)** | 1,18 |
| | 8 | 14666 (16) | 12583 (18) | **4053 (57)** | 1,64 |
| Q6_K f32-Weg Ausgabekopf | 1/4/8 | 15235/33600/65659 | | **7491/13231/26258 (70/39/20 %)** | |

#### 4. Geruest-Token (`tokbench … 1,2,4,8 30`, ULTAR_TB_Q8=1)

Grafik-Median je Schritt (ms), Token/s = N / Zeit. „vorher“ 02:06 (Last 4,4–4,5; dichte Q8_0 per 8-Bit-x, MoE f32,
dense5-Q6_K f32). „nachher, unverschmolzen“ = Einheiten-Kerne + 8-Bit-MoE (ULTAR_TB_NOFUSE), 02:35–02:36 (Last 3,1–3,3)
und 02:52–02:54 (Last 7–11, zwei Laeufe).

| Modell | N | vorher | nachher unverschmolzen | Token/s vorher → nachher |
|---|---|---|---|---|
| Q4_K_XL | 1 | 50,97 | 43,59 / 45,73 / 45,83 | 19,6 → 22,9 |
| | 2 | 62,47 | 52,35 / 53,77 / 53,62 | 32,0 → 38,2 |
| | 4 | 79,02 | 73,43 / 72,91 / 73,70 | 50,6 → 54,5 |
| | 8 | 145,87 | 122,18 / 114,18 / 120,45 | 54,8 → 65,5–70,1 |
| dense5 | 1 | 45,78 | 32,40 / 33,80 / 32,98 | 21,8 → 30,9 |
| | 2 | 58,20 | 41,06 / 42,84 / 42,22 | 34,4 → 48,7 |
| | 4 | 107,80 | 63,57 / 61,71 / 61,52 | 37,1 → 65,0 |
| | 8 | 215,91 | 110,85 / 105,82 / 104,68 | 37,1 → 76,4 |

Varianten (02:54–02:56, Last 7–9, unverschmolzen):
- `ULTAR_TB_NOBARRIER` (falsches Ergebnis, nur Zeit): Q4_K_XL 39,9 / 47,0 / 63,6 / 102,9 ms; dense5 28,2 / 36,3 /
  53,9 / 93,0 ms → Barrieren kosten 12–15 % (~680 Barrieren je Schritt, ≈ 7 µs je Barriere: Auslauf der Gruppen).
- `ULTAR_TB_MULTI` (matvec_multi fuer qkv/gate/alpha/beta bzw. q/k/v): dense5 32,3 / 42,8 / 64,4 / 113,7 ms
  (02:35) – kein Gewinn (N=8 eher schlechter, der gemischte Kern hat mehr Registerdruck).
- `ULTAR_TB_MOE_F32` (alte MoE-Kerne): dense5 34,2 / 44,3 / 67,9 / 118,9 ms → 8-Bit-MoE bringt 4–12 %.

##### 4.1 Verschmolzen gegen unverschmolzen (Aufgabe 5, nur Geruest)

`record_fused` (Standard mit ULTAR_TB_Q8): 725 statt 996 Dispatches (N=1), 11 statt 17 Barrieren je Schicht.
Abwechselnd gemessen 03:10–03:14, Last 6–8 (je 2 Laeufe, Median ms):

| Modell | N | verschmolzen | unverschmolzen | ohne Barrieren (verschmolzen, falsch) |
|---|---|---|---|---|
| Q4_K_XL | 1 | 47,96 / 44,63 | 47,04 / 45,87 | 37,50 |
| | 2 | 55,34 / 53,27 | 54,23 / 53,73 | 47,27 |
| | 4 | 75,94 / 72,16 | 73,94 / 73,41 | 62,83 |
| | 8 | 120,57 / 109,89 | 116,10 / 117,39 | 103,93 |
| dense5 | 1 | 35,62 / 32,54 | 35,03 / 34,59 | 31,41 |
| | 2 | 44,38 / 41,59 | 44,76 / 43,89 | 37,98 |
| | 4 | 63,77 / 61,32 | 67,23 / 63,96 | 56,66 |
| | 8 | 106,49 / 101,76 | 107,16 / 102,61 | 96,72 |

Befund: 6 Barrieren weniger je Schicht bringen nur 0–6 % (innerhalb der Streuung); ganz ohne Barrieren waeren es
10–20 %. Die Kosten haengen also nicht an der Zahl der Barrieren allein, sondern am Auslauf der grossen Matvecs
(jede Barriere wartet auf die letzten Gruppen). Ansatz fuer spaeter: mehr unabhaengige Arbeit je Abschnitt
(z. B. Router/geteilter Experte einer Schicht parallel zu Experten der vorigen ist wegen der Abhaengigkeit nicht
moeglich; eher Spalten-Pipelining oder gezielte Barrieren nur auf die betroffenen Puffer).
Bestwerte dense5 verschmolzen: N=1 30,7 t/s, N=4 65,2 t/s (×N), N=8 78,6 t/s (×N, bei voller Annahme).

Profil dense5 **verschmolzen** (03:18, Last 7,6; Profil-Marken kosten etwas): N=1 **31,85 ms** = Attention-Matvecs 8,74 ·
Ausgang 3,41 · Router+shexp 2,45 · MoE gate+up 6,06 · MoE down 4,37 · Ausgabekopf 5,42 · Normen 1,33.
N=4 **59,44 ms** (67,3 t/s ×4): MoE gate+up 20,4 + down 14,7. N=8 **96,72 ms** (82,7 t/s ×8): MoE gate+up 42,4 +
down 28,6 = 73 %.

Profil dense5 (unverschmolzen, 02:37, Last 5): N=1 33,2 ms = Attention-Matvecs 9,9 · Ausgang 3,6 · Router+shexp 2,8 ·
MoE gate+up 6,6 · MoE down 3,9 · Ausgabekopf 6,7 · Normen/Elementweise 1,5. N=8 119,7 ms: MoE gate+up 47,7 +
MoE down 28,8 = 64 % – bei N=8 dominieren die Experten (bis 64 verschiedene je Schicht).

#### 5. Wie die Einheiten-Kerne arbeiten (shaders/)

- `mvx_head.glsl`: `sdota` = OpSDotAccSat (dp4a mit Akkumulator, per `GL_EXT_spirv_intrinsics`), `RU4a`
  (uvec4 mit 4-Byte-Ausrichtung – LSC laedt das in einem Zugriff), `ksm` (K-Quant-Skala/Minimum ohne Verzweigung),
  Spezialisierungskonstante `KX` = K.
- `dotx_<fmt>.glsl`: je Format `w_load` (Einheit einer Zeile → 16 gepackte int8-Woerter + Skalen),
  `x_load` (64 Byte x + Skalen der Spalte), `w_dot`.
  - Q8_0: Einheit = Blockpaar (68 Byte = 17 Woerter: 4 × uvec4 + 1), Block 0 per 16-Bit-Trichterverschiebung.
  - Q4_K/Q5_K: Einheit = Abschnitt j (32 qs-Bytes, bei Q5_K + 32 qh-Bytes), 5-Bit-Werte beim Laden gepackt.
  - Q6_K: Einheit = (Block, Haelfte, l16) = 4 Gruppen à 16 Werte; Bloecke nur 2-Byte-ausgerichtet → je 16 Byte
    ein uvec4 + 1 Wort von der abgerundeten Adresse und 16-Bit-Verschiebung; q−32 als int8 per Bit-Trick
    (`s6`: t = q^0x20, Bit 5 in Bits 6/7 kopieren). Voraussetzung K % 512 == 0.
- `mvx_main.glsl`: Lanes je Zeile = min(K/64, Subgruppe) (Zweierpotenz; K=512 → 2 Zeilen je Subgruppe),
  Summe per Shuffle-Xor, R = 1 Zeile je Lane-Gruppe (R ≥ 2 kostet Register, s. 6).
- `moex_gate_up.glsl` / `moex_down.glsl` + `moex_common.glsl`: Ballot-Maske der (Spalte, Platz)-Paare je Experte;
  gate_up: Arbeitsgruppe je (Zeilenblock, Paar), rechnet nur beim ersten Paar eines Experten – dann fuer alle
  Spalten mit diesem Experten; down: jede Subgruppe geht die verschiedenen Experten durch, Summe je Spalte in
  Registern (keine Atomics).
- `mvm.comp` (matvec_multi): Tabelle im Geraetespeicher, Format-Teile per `#define` umbenannt, `switch` je Gruppe.
- `rmsnorm_q.comp`, `quant_x.comp` (mit Vor-Op), `dot_q6_kx.glsl` (Q6_K f32 mit Vektorladen).

#### 6. Fehlversuche / Befunde

- **R ≥ 2 Zeilen je Lane-Gruppe** (x fuer mehrere Zeilen wiederverwenden): Registerdruck. Q5_K attn_qkv N=4:
  R=1 79 %, R=2 48 %, R=3 34 %, R=4 14 % (Ueberlauf). Nur der Q6_K-Kopf bei N=1/2 profitiert minimal (93→97 %) →
  R = 1 fest (`ULTAR_RX` zum Probieren).
- **64-Bit-Adressrechnung je Ladebefehl** (ISA mit `INTEL_DEBUG=cs`, `MESA_SHADER_CACHE_DISABLE=true`): jede
  Lane-Adresse kostet add/cmp/add + 4 mov; Mesa 25.2 faltet konstante Versaetze fuer A64 nicht in den Ladebefehl.
  K als Spezialisierungskonstante: N=8 1218 → 1156 Befehle (Q5_K), Spills 1:2 → 0. Bei N=8 bleiben ~110 Befehle
  je Spalte und Einheit (davon ~45 Adressen) → N=8 ist rechenbegrenzt (55–70 % statt ~90 %).
- `u64vec4`-Laden (32 Byte je Zugriff): Uebersetzer teilt wieder in 4 × 16 Byte, gleiche Befehlszahl.
- Verzweigte K-Quant-Skalen (`k_scale_min` mit if) wurden zu divergenten Zweigen je Lane → `ksm` ohne Verzweigung.
- `matvec_multi`: richtig, aber im Geruest kein Gewinn (s. 4).
- `ULTAR_NSG` 2/4/8 fuer die Q8_0-Matrizen: 4 am besten (8: −25…−30 %).
- Q6_K-f32 mit K = 512 (down-Experten): nur die Haelfte der Lanes arbeitet (mv_main kennt keine Zeilenplaetze);
  „alle Experten“ 8,4–8,8 ms wie vorher, MoE down Q6_K f32 aber 261 → 127–150 µs.
- Genauigkeit gate·up 8-Bit: Abweichung zu exakt bis 1,34e-2 (blk.34, Produkt zweier gerundeter Skalarprodukte),
  Kern gegen 8-Bit-Referenz 9e-7 → Pruefgrenze dort 2·TOL_Q8; ob das fuer Top-1/Logits reicht, muss Agent C am
  echten Modell bestaetigen (sonst f32-MoE-Kerne nehmen, die bleiben).

#### 7. Pruefungen

`kcheck` beide Modelle gruen (Q4_K_XL 155, dense5 149 Pruefungen, Stand 9821ee9; Log `d-logs/kcheck-f.log`).
Neu: alle 8-Bit-Kerne zusaetzlich **gegen eine CPU-Referenz mit derselben 8-Bit-Rundung** (Grenze 1e-3, gemessen
1e-7…4e-4) und gegen exakt (1e-2); matvec_q N = 1/2/4/5/8/16, Ausgabekopf und K=4096 mit N=1/8, matvec_multi
(DeltaNet- und Attention-Satz, N = 1/3/8, gemischt F32/Q4_K/Q5_K/Q6_K/Q8_0), MoE 8-Bit mit geteilten Experten
(N=3), rmsnorm_q, quantize_x_op, matvec_q_gated, Q6_K-f32-Kern. `cargo build --release -j16`, `cargo test --release`
gruen.

#### 8. Offene Punkte

1. N=8 ist rechenbegrenzt (Adressrechnung, s. 6). Moeglich: x der Spalten in Shared Memory mit 32-Bit-Adressen
   und dauerhaften Arbeitsgruppen (je Gruppe viele Zeilen), oder QAct-Ablage mit (d, s) verschraenkt (−1 Ladebefehl
   je Spalte bei K-Quants; aendert das dokumentierte QAct-Layout → nur mit Agent C).
2. down-Experten Q5_K N=8: 1,64–1,76 × N=1 (Ziel 1,6).
3. Barrieren: verschmolzenes Geruest spart 6 je Schicht; weitere Kandidaten: Router-Top-k mit geteiltem Experten
   zusammen, Attention-Gate (Kopf-verschraenkt) direkt in die Quantisierung.
4. Kleine K=4096-Matrizen mit wenig Zeilen (ssm_out/attn_output Q8_0): 72–81 %, nur 2048 Zeilen = 512 Gruppen.
5. Q6_K-f32 bei K = 512 nur halbe Lanes (s. 6).

### Teil E – Im Dienst (`gpu::stream`, Rechenkern `infer` von `ultar-llm`)

Stand 13.12.2026, gebaut und geprüft nur unter Linux mit lavapipe und Testmodellen; Tempo am Gerät offen.

**Aufbau.** `src/gpu/stream.rs`: `Session` (ein geladenes Modell für viele Anfragen) mit `generate(prompt,
mark_at, max, eos, policy, sink)`; Bausteine der Spekulation in `src/gpu/spec/serve.rs` (Prefill ab beliebiger
Position, Prüfrunde mit Wächter, Rücksprung). Im Dienst: `system/services/ultar-llm/src/infer.rs` (Rechenkern,
Chat-Vorlage über `tokenizer::chatml`), `guide.rs` (JSON-Wächter Byte für Byte, Sprache wie `JSON_GBNF`),
`sample.rs` (Temperatur-Kette); Wahl in `service.rs` (`pick_engine`), Bau-Feature `infer` (in `gpu-vulkan`).

**Auswahlregel (`Policy`).** Greedy → Prüfrunden mit MTP; jedes ausgegebene Token fragt `allows`. Lehnt die
Regel Token i einer Runde ab, wählt sie aus den Logits der Prüfspalte i (`Out::All` hält alle Spalten), die Runde
endet dort und die Zustände springen auf Spalte i zurück (`rb = i`, wie bei einem abgelehnten Entwurf). Das ist
genau greedy mit Grammatik ohne Entwurf. Erstes Token: die Logits nach dem Prefill werden **vor** dem MTP-Block
gelesen (der schreibt denselben Logit-Puffer – erster Fehler im Test). Temperatur > 0 → Einzelschritte ohne Entwurf.
Die Regel prüft jedes Token der Runde **nach** den Token davor (`allows_after`, `choose_after`; eine Regel mit
Zustand muss beide überschreiben). Bis 14.12.2026 prüfte sie alle gegen den Stand vor der Runde: mit echtem Modell
brach das JSON des Helfers (`"args\":{\"on\":true}}}}…`, Form 10/36); danach 36/36 (`ultar-agentd.md`, Prüfung).

**Wiederverwendung.** Zustände (DeltaNet, Conv) laufen nur vorwärts: (a) Stand der letzten Anfrage, wenn der neue
Prompt mit allen eingespeisten Token beginnt; endet eine Runde mitten im Block (Ende-Token, Stoppwort, Länge), springen
die Zustände zuerst auf die letzte behaltene Spalte zurück; (b) Sicherungspunkt (Kopie von `conv`/`ssm`,
~66 MB beim 35B-Modell) am zweitletzten `<|im_start|>` – der System-Prompt des Helfers wird einmal gerechnet.
KV ab der Wiederaufnahme wird überschrieben; der KV-Platz des MTP-Blocks kann an der Nahtstelle veraltet sein, das
ändert nur Entwürfe. Bei einem Fehler verwirft die Sitzung beides und rechnet beim nächsten Mal von vorn.

**Abbruch beim Einlesen (23.12.2026, OFFEN-PLAN 7.35 c).** Der Prompt geht in Stücken von `ASK_EVERY` (64 Token) auf die
Grafik; nach jedem Stück fragt `generate` den Abnehmer (`sink(None)`), ob noch jemand wartet. Hört niemand zu, endet das
Einlesen dort, und das bisher Gelesene bleibt als Anfang der nächsten Anfrage nutzbar. Dabei behoben: ein Sicherungspunkt
blieb gültig, nachdem ein anderer Prompt ohne Sicherungspunkt seine KV-Plätze überschrieben hatte – die nächste Anfrage
hätte auf fremdem Stand gerechnet. `tests/stream.rs` hat dafür `cancelled_while_reading` und `another_prompt_between`;
**beide sind noch nicht gelaufen** (server1: lavapipe rechnet ohne AVX-512 nur mit 256 Bit, die Grafik ist belegt).

**Testmodelle.** `tools/mini-model.py` (Python `gguf`) schreibt `qwen35moe` mit den festen Breiten (2048, 16 Köpfe,
DeltaNet 32×128), 4 Hauptschichten + MTP-Block, 16 Experten, 268 Token (440 MB, Q8_0/F32, Zufall). `--echo`:
Ausgangsmatrizen aller Mixer/FFN = 0 und MTP-Eingang = Embedding → nächstes Token hängt nur vom aktuellen ab, der
Entwurf trifft (37/37) – so laufen Annahme, Rücksprung und Wächter mitten in einer Runde.

**Belege (Linux, lavapipe, 13.12.).** `tests/stream.rs` (1 Test, ~3 min): beide Modelle, Entwurf 0 und 4, greedy
und Wächter (jedes 5. Token verboten) gleich der Einzelschritt-Rechnung mit allen Logits; Wiederaufnahme (a) und
(b) gleich der Rechnung von vorn. Zwei Tests parallel mit je eigenem Vulkan-Gerät brachen lavapipe ab (SIGSEGV) –
deshalb ein Test. `ultar-llm bench` am Echo-Modell: JSON-Antwort mit Wächter 37/39 Entwürfe angenommen, zweite
Anfrage mit demselben System-Prompt 100 von 162 Token wiederverwendet. Unit-Tests in `ultar-llm`: Wächter (5),
Ziehen (3), Regel (3), Rechenkern-Wahl (1).

**Am Gerät zu messen** (Bau mit Grafikeinheit, Laufzeit im Abbild): `ultar-llm bench --tokens 128` (Rechenkern
infer, drei Läufe) und zum Vergleich `--engine llama`; `ultar-infer bw` (Bandbreite unter Ultar).

### Teil F – Tempo auf server1 (13.12.2026, Zweig `offen/5.1g-tempo`)

Ziel des Inhabers 13.12.: über 50 Token/s erzeugen. Gemessen auf server1 (192.168.100.17, derselbe Rechner wie
„.12“ oben), Last 0,2–0,7, Modell Original UD-Q4_K_XL, f32-Weg, KV f16, MTP mit Teilvokabular 65536, `--k 4
--adaptive`, 128 Token je Prompt (en/ar/code wie Teil C).

**Geändert (verlustfrei, Ausgabe greedy-identisch):**

- **MoE mit f32-x in Einheiten-Bauart** (`shaders/moef_*`, `dotf_q4_k.glsl`, `dotf_q5_k.glsl`, `moef_unit.glsl`;
  Erzeugung in `tools/gen-shaders.sh`): eine Lane rechnet eine 16-Byte-Einheit (32 Werte), x der Einheit wird
  einmal geladen und für R Zeilen genutzt, Skalen ohne Verzweigung. gate+up R=1, down R=2 (`ULTAR_MOEF_RG`,
  `ULTAR_MOEF_RD`; `ULTAR_MOEF=0` = alte Kerne). Jede Spalte rechnet unabhängig von der Blockgröße.
- **Geteilter Experte über `matvec_f`** (gate, up, down; Gewicht einmal für alle Spalten statt je Spalte); sein
  down (ohne Gewicht, Puffer `ysh`) addiert der Experten-down-Kern mit sigmoid-Gewicht (`moe_down_ex`) – keine
  weitere Barriere. `ULTAR_SHF=0` = alter Weg.

**Prüfung:** `kcheck` 155 Prüfungen, 0 fehlerhaft; `gcheck --kv32` en/ar/code gegen die CPU-Referenz Top-1 32/32,
max. rel. Logit-Fehler 1,1e-6 / 7,9e-7 / 4,1e-7 (vorher 1,4e-6 / 7,6e-7 / 4,0e-7); `spec`: gleich ohne Entwurf,
dieselben angenommenen Entwürfe wie vorher (en 54/118, ar 60/121, code 93/115).

| Messung | vorher (`main` fd6cdfb7) | nachher |
|---|---|---|
| Decode-Schritt (Profil, Grafikzeit) | 47,0 ms | 46,0 ms |
| davon Router + geteilter Experte / MoE gate+up / MoE down | 3,7 / 7,3 / 5,4 ms | 3,5 / 6,7 / 4,5 ms |
| Prüfblock N=4 (spec code `--k 3`) | 94,2 ms | 83,3 ms |
| davon Router / MoE gate+up / MoE down | 7,1 / 26,0 / 17,2 ms | 4,4 / 20,7 / 13,9 ms |
| `bench` tg128 ohne Entwurf | 21,3 | 21,8 |
| `gen` en / ar / code (MTP) | 22,4 / 23,4 / 32,1 | 24,2 / 25,4 / 36,0 |
| `ultar-llm bench` Text / JSON / JSON gleicher System-Prompt | 27,4 / 21,8 / 22,6 | 29,5 / 23,4 / 24,2 |

`ultar-llm bench`: Bau `cargo build -p ultar-llm --no-default-features --features infer`, `ULTAR_LLM_MODEL` auf das
Modell; zwei Läufe je Stand, Werte gleich bis auf ±1 %.

**Versucht, nicht übernommen (gemessen):**

- `mvf` mit Wandlung der Gewichte vor der Spaltenschleife: Prüfblock qkv 16,3 → 23,4 ms (Register).
- `mvf` mit x aller Spalten im geteilten Speicher (32-Bit-Adressen, mehrere Zeilenblöcke je Gruppe): richtig,
  aber qkv 16,3 → 58 ms; mit Polster gegen Bankkonflikte (1 vec4 je 16) und 128–256 Threads je Gruppe 31–53 ms.
  Ursache: 35 KB geteilter Speicher je Gruppe erlauben nur eine Gruppe je Xe-Kern – zu wenig Threads, um die
  Speicherlatenz zu verdecken.
- `mvf`-Einstellungen (`ULTAR_MVF_L` 4/16, `_NSG` 2/8, `_MAXC` 2): keine besser als der Standard. `ULTAR_MVF_R=2`
  liefert falsche Werte (Annahme 0/6 bei MTP) – nicht Standard, Ursache offen.
- MoE-Zeilen je Subgruppe R=4/8 für gate+up, R=4/8 für down (Zahlen im Kommentar von `moef_rows_for`).
- MoE-Kerne mit 4 oder 8 statt 16 Lanes je Zeile (mehrere Zeilengruppen je Subgruppe, Summe per Shuffle-Xor),
  auch mit R=1/2: alle Varianten innerhalb ±3 % (Rauschen) – nicht übernommen.
- Höchstes k 3/5/6 statt 4 beim anpassbaren k: gleich oder schlechter (code 35,1 / 35,4 / 34,5 gegen 36,0).
- Teilvokabular 32768 statt 65536: en/ar gleich, code 31,7 statt 35,9.
- Modellvariante dense5 (dichte Teile Q5_K, nicht Standard): tg128 22,0, mit MTP en 23,0 / ar 23,2 – ohne Gewinn,
  weil die Q5_K-Matvecs mit f32-x keinen Einheiten-Kern wie `mvf` haben.

**Hardware-Grenzen von server1 (gemessen 13.12., `ultar-infer peak`, `ultar-infer bw`, STREAM mit OpenMP):**

| Teil | gemessen | Bemerkung |
|---|---|---|
| Arbeitsspeicher | 2 × 48 GB DDR5-5600 (theoretisch 89,6 GB/s) | Grafik liest 78,8–80,3 GB/s (89 %), Prozessor 16 Fäden 73–75 GB/s, 1 Faden 18–25 GB/s; ein gemeinsamer Speicherbus |
| Grafik FP32 FMA | 3,38 TFLOPS | bei 1750 MHz (94 % von 128 EU × 16 FLOP × 1,75 GHz) |
| Grafik FP16 FMA | 6,37 TFLOPS | |
| Grafik int8 dp4a | 11,0 TOPS | |
| Nibble → f32 + dot | 564 G Werte/s | Innenschleife der MoE-Kerne mit f32-x |
| Grafik-Cache lesen | 882 GB/s (16 KB), 540–596 GB/s (256 KB–16 MB) | x-Ladezugriffe je Spalte laufen hier |
| geteilter Speicher lesen | 2,5 TB/s | nur mit genug Gruppen je Xe-Kern nutzbar (siehe Versuche) |
| Grafiktakt beim Erzeugen | 1750 MHz statt 2350 (RP0) | `throttle_reason_pl4=1` (Spitzenstrom-Grenze aus Firmware/BIOS); Paket 38 W bei PL1/PL2 54 W; Takt per sysfs nicht verstellbar (`Invalid argument`) |
| Grenzen laut MSR (nur gelesen) | PL1 = PL2 = 54 W (nicht gesperrt), IccMax 205 A, TjMax 105 °C − 15 = 90 °C | `IA32_THERM_STATUS` meldet beim Erzeugen Strombegrenzung aktiv (Bit 12); die Grenze des Grafik-Spannungsreglers stellt nur das BIOS sicher ein |
| NPU | `intel_vpu` geladen, `/dev/accel0` | ohne Laufzeit (kein OpenVINO/Level Zero); hängt am selben Speicherbus |

**Grenze je Abschnitt (Decode-Schritt N=1, 46,0 ms; Bytefloor bei 80 GB/s):** qkv/gate/alpha/beta 11,8 ms gegen
10,2 (87 %); ssm_out/attn_output 6,2 gegen 4,5 (72 %); q/k/v 2,9 gegen 2,5 (86 %); Router + geteilter Experte
gate/up 3,5 gegen 2,2 (63 %); Experten gate+up (+ geteilter down) 6,7 gegen 5,3 (79 %); Experten down 4,5 gegen
2,9 (64 %); Ausgabekopf 7,1 gegen 6,8 (95 %); Rest (DeltaNet-Zustand, Normen, Attention, Barrieren) ≈ 3,4 gegen
≈ 2. Summe Bytefloor ≈ 36 ms (27,5 Token/s ohne Entwurf), erreicht 79 %. **Prüfblock N=4 (83 ms):** die dichten
Q8_0-Matvecs lesen x (f32) je Spalte und Gewicht aus dem Cache – 4 Spalten × 0,8 G Gewichte × 4 Byte ≈ 12,8 GB je
Runde allein für qkv, bei 540–880 GB/s Cache ≈ 15 ms: dort begrenzt der Cache, nicht der Speicher und nicht FP32.
Die MoE-Kerne liegen bei N=4 bei 79–85 % des Bytefloors. Ein höherer Grafiktakt (ohne PL4-Grenze) hilft nur den
rechen- bzw. cachebegrenzten Teilen (Schätzung, nicht messbar, weil der Takt nicht verstellbar ist).

**Einordnung zum Ziel über 50 Token/s.** Ein Schritt liest 2,75 GB; bei 80 GB/s (R0) ist die Decke ohne Entwurf
34 ms ≈ 29 Token/s, erreicht 46 ms. Jede weitere Prüfspalte kostet jetzt ≈ 12 ms (vorher ≈ 16), davon ≈ 7,6 ms
reine Expertenbytes. Selbst bei voller Bandbreite liegen damit Fließtext (Annahme 1. Position 65–80 %) bei rund
35 und Code/JSON bei rund 45 Token/s – über 50 ist mit diesem Modell auf dieser Speicherbandbreite verlustfrei
nicht erreichbar. Mehr gibt es nur mit weniger Bytes je Token (anderes/kleineres Modell oder Quantisierung mit
Qualitätsverlust) oder höherer Annahme der Entwürfe. Nächste verlustfreie Hebel: dichte Q8_0-Matvecs bei N>1
(qkv N=4 16,3 ms gegen 10 ms Bytes – x-Ladezugriffe je Spalte), Ausgabekopf N=4 9,4 gegen 6,8 ms, Prefill (d).

### Teil G – Qwen4-35B-A3B (`qwen4exp`, 14.12.2026, Zweig `offen/5.1g-qwen4`, server1 .17)

Modell `Qwen4-35B-A3B-UD-Q4_K_XL` (zwei Teile, mit `llama-gguf-split --merge` zu einer Datei von 24,7 GB
zusammengelegt – der Rechenweg liest genau eine Datei). Referenz: llama.cpp-Bau vom 05.12.2026, Quelle
`src/models/qwen4exp.cpp` und `llama-memory-hybrid-idx.cpp`.

Was anders ist als Qwen3.5 (aus dem Quelltext):

- **Hyper-Connections**: 4 Residualströme je Token. Vor dem Mischer und vor dem MoE je ein Mischer: RMSNorm je Strom
  (Gewicht [2048 × 4]), down 8192 → 256 (+ 4 Einspeisungen, eine Matrix), · 1/4, SiLU, up 256 → 8192, Gate
  sigmoid, Mittel über die Ströme. Der Blockausgang kommt in Strom s mit 2·sigmoid(Einspeisung s). Der letzte
  Mischer (`output_hc_*`) ersetzt die Ausgangsnorm.
- **N-Gramm-Einbettung (PLE)** vor Schicht 1: je Token 16 Zeilen à 128 aus einer Tabelle mit 160 Mio. Zeilen
  (IQ4_NL, 11,5 GB); Zeile = (t0·m0 ^ t1·m1 [^ t2·m2]) mod vocab[h] + offset[h] über das 2- bzw. 3-Gramm, ein EOS
  schneidet ab. Gate je Strom aus Schlüssel und Strom (vorzeichenbehaftete Wurzel, sigmoid), kausale Conv (Kern 4,
  Abstand 3) über die Zeit, SiLU.
- **Sparse-Attention (QSA)** in den 10 vollen Schichten: ein Indexer (4 Köpfe × 128) wertet Blöcke zu 4
  Positionen (gepoolter Schlüssel: Mittel, RMSNorm, RoPE auf die erste Position des Blocks); die besten 512 Blöcke
  und der unvollständige Rest bilden die Auswahl. Bis 2048 + 3 Positionen ist das dicht.
- DeltaNet-Ausgang mit sigmoid- statt silu-Gate; zusammengelegte Gewichte (`attn_qkv_gate`, `ssm_beta_alpha`,
  `hc_*_down_inject`) als Zeilenausschnitte; Token-Einbettung IQ4_NL; Tokenizer `qwen4` = Muster `qwen35` mit
  `ignore_merges`; Chat-Vorlage mit System-Block „Reasoning effort is set to off|high.“ und `<think></think>`
  ohne Leerzeilen (`tokenizer::chatml_qwen4`).

Umsetzung: CPU-Referenz `cpu/forward/hc.rs`. Grafik `gpu/model/q4.rs` (dazu `q4/ple.rs`, `q4/qsa.rs`) mit den Kernen `hc.comp` (Anfang, Rang,
Mischen, Einspeisen), `q4rows.comp` (IQ4_NL-Zeilen: Einbettung, N-Gramm-Hash auf der Grafik, Tokenverlauf je
Position), `ple.comp` (Gate, Conv mit Verlauf), `qsa.comp` (Indexer ablegen/poolen, Auswahl per Bit-Schwelle,
bei Gleichstand der kleinere Index) und der Maske in `attn_part.comp`; `rmsnorm` mit Gewicht je Gruppe,
`dn_gnorm` mit sigmoid; zwischen zwei Mischern verteilt `hc_pn.comp` den Blockausgang und normiert in einem Kern. Die N-Gramm-Tabelle liegt in eigenen Gerätepuffern (je ≤ maxBufferSize, ganze Zeilen);
in `Weights` bekommen Tensoren größer als ein Fenster keine Adresse. Mischer und MoE schreiben in das vorher
geleerte x, die Einspeisung verteilt es auf die Ströme; der MoE-Router überspringt bei Qwen4 seine Norm.
Im Dienst: `ultar-llm` nimmt `qwen4exp` mit dem Rechenkern `infer`, der Sicherungspunkt sichert den PLE-Verlauf
mit. Noch nicht: der 8-Bit-Weg (Fehler, wenn verlangt).

**MTP für Qwen4** (Zweig `offen/5.1g-qwen4-mtp`, `gpu/model/q4/mtp.rs`, wie llama.cpp `graph_mtp`): Eingang je
Strom `eh_proj · [enorm(emb(t)) | hnorm(h_s)]` mit h = breiter Residualstrom (4 · 2048) des Hauptmodells vor dem
Ausgabe-Mischer bzw. des vorigen Entwurfsschritts; eine volle Schicht mit HC (eigener KV- und Indexer-Platz), Kopf
über den eigenen Mischer `nextn.hc_head_*`. Für die Prüfrunde sichert der Hauptblock je Spalte auch den Verlauf der
N-Gramm-Conv (`ple.comp`, Ruecksprung `rec_ple_rollback`) und legt den breiten Endzustand aller Spalten nach `hm`.
Der Dienst nimmt bei Qwen4 höchstens einen Entwurf je Runde: jede weitere Prüfspalte lädt eigene Experten
(Prüfblock mit 2 Spalten 74–75 ms statt 58), mit bis zu 3 Entwürfen (anpassbar) waren es nur 18–20 Token/s.

| Prüfung | Ergebnis |
|---|---|
| CPU-Referenz gegen llama.cpp (`tools/ref-check.sh` mit `ULTAR_MODEL`, `LLAMA_DIR`; genaue Einstellung, en/ar/code × 32 Token) | Top-1 96/96; max. \|Δp\| en 0,0003, code 0,0035; ar in 30 von 32 Schritten < 0,02, in den Schritten 30/31 bis 0,14 (wächst ab Schritt 28; llama.cpp im schnellen Weg weicht bei ar schon ab Schritt 3 ab) |
| Grafik gegen CPU-Referenz (`gcheck`, Lehrerzwang, Blöcke 16 und 1, KV f32) | Top-1 96/96, max. rel. Logit-Fehler 1,5e-6 |
| Langer Prompt 3873 Token (Auswahl ab Position 2052; Ablauf wie `tools/ref-check.sh`, dazu `gcheck` mit `ULTAR_DUMP_LOGITS`) | CPU-Referenz gegen llama.cpp: Top-1 32/32, mittleres max. \|Δp\| 0,034 (bis 0,24); Grafik gegen llama.cpp: Top-1 32/32, 0,032 (bis 0,17); Grafik ohne Auswahl (`ULTAR_QSA=off`) gegen llama.cpp schlechter (0,052) – llama.cpp wählt also aus wie wir. Grafik gegen CPU-Referenz: Top-1 30/32, max. rel. Logit-Fehler 0,17; genauso weit liegt die Grafik mit KV f16 von der mit KV f32 (30/32, 0,18): die harte Wahl der besten 512 Blöcke macht lange Kontexte empfindlich für kleinste Rechenunterschiede. Schon ohne Auswahl (dichter Prompt mit 2007 Token) weicht llama.cpp von der CPU-Referenz ab Schritt 0 ab (\|Δp\| 0,056); Grafik mit Bloecken 16 und 1 bitgleich, nach dem Umbau bitgleich zu vorher |
| Tempo (`gen`, kurzer Prompt, 128 Token, server1 ohne Last) | 17,0 Token/s erzeugen (llama.cpp gleicher Bau: tg128 6,25); Profil je Token 58 ms: HC-Mischer 9,0, qkv/gate 11,2, ssm_out/attn_output 6,3, MoE 16,6, Ausgabekopf 9,1 ms. Zwei Schritte dahin (16,6 → 17,0): Einspeisung und folgende Norm in einem Kern (`hc_pn.comp`), `mvf_q8_0` mit einer ganzen Subgruppe je Zeile bei wenigen langen Zeilen (`kernels_seq/mvf.rs`, HC down 260 × 8192) |
| Langer Prompt beim Erzeugen (3873 Token, Kontext 8192) | Prompt in 78,6 s (49,3 Token/s), danach 14,2 Token/s erzeugen (Attention über 3,9 Tsd. Positionen samt Indexer) |
| MTP (`spec … 256 --chat --k 1`, Ausgabe muss gleich dem Verfahren ohne Entwurf sein) | gleich in allen Läufen; en 16,6 → 21,1 Token/s (Annahme 84 %), code 16,5 → 21,7 (90 %); `--k 2` en 66 % / code 72 % aller Entwürfe angenommen – llama.cpp mit MTP-Entwurf (`--spec-type draft-mtp --spec-draft-n-max 2`, gleicher Prompt) 65 % / 74 %, der Entwurfsblock rechnet also wie dort; Runde: Prüfblock 75 ms + MTP-Block 11,5 ms |
| **Unter dem Ultar-Kern am Beelink** (server3 .68, 14.12. abends; Fernprüfkern über `remote-boot.sh`, Zusatzprogramm `ultar/testprogramm`: Lader und Bibliotheken des Pakets `grafik-laufzeit` mit ANV, `ultar-infer spec … 128 --chat --k 1`, Modell von der Ubuntu-Platte, die der Kern nur lesend einhängt) | Ausgabe mit MTP gleich der ohne Entwurf; **14,8 Token/s ohne Entwurf, 20,9 mit MTP** (Annahme 88 %), Laden 139 s. Gegenprobe unter Ubuntu auf derselben Maschine mit demselben Bündel: 16,5 / 23,0 Token/s, Laden 21 s (Datei im Seitencache). Der Ultar-Kern ist damit rund 10 % langsamer; GT-Takt beim Rechnen über 2,2 GHz, keine Drosselung gemeldet. Gefunden: das Fenster der N-Gramm-Tabelle an der Vulkan-Grenze wurde mit Mesas Ausrichtung 4 GiB + 16 MiB groß, der Kern nimmt Grafikpuffer bis 4 GiB (`GEM_CREATE` mit EINVAL, Mesa meldet `ERROR_OUT_OF_DEVICE_MEMORY`) → Fenster höchstens 1 GiB (`q4/ple.rs` `WIN_MAX`; server1 danach gleiche Logits und Tempo) |
| Laden unter dem Ultar-Kern (15.12., Beelink, Fernprüfkern; Zweig `offen/5.1g-qwen4-ultar`) | **139 s → 31 s** für das Modell (Ubuntu auf derselben Maschine, Datei nicht im Cache: 26–32 s). Zwei Ursachen im Kern: (1) NVMe las Befehl für Befehl zu 64 KiB (256 MB/s) → große Lesevorgänge als bis zu 8 Befehle zu 128 KiB gleichzeitig (`drivers/nvme.rs` `read_many`, MDTS beachtet; 80 s, mit 32 gleichzeitig 78 s, daher 8); (2) jeder 2-MiB-Block eines Grafikpuffers wurde genullt und danach Zeile für Zeile mit `clflush` aus den Caches geworfen (36 GB = 560 Mio. Zeilen) → Nullen mit Speicherzugriffen am Cache vorbei (`memfd.rs` `zero_uncached`, `movnti` + `sfence`; 31 s). Gegenproben: SHA-256 zweier Modelldateien unter dem Ultar-Kern gleich `sha256.txt` (1 GB/s); erzeugte Token unter Ultar und Ubuntu Stück für Stück gleich; QEMU `ausschalten.sh` 12/12 (auch Start von NVMe). Nicht die Ursache: `mmap` statt `read` (mit `read` in 64-MiB-Stücken 141 bzw. 82 s, daher verworfen) |
| Abstand beim Erzeugen (15.12., Beelink) | Ultar 20,8 Token/s mit MTP, Ubuntu 23,2 (gleiche Token). GT-Takt beide 2350 MHz (Ubuntu `gt_act_freq_mhz`, Ultar „über 2,2 GHz“ in allen Blicken), PAT- und MOCS-Tabelle wie Linux. Profil mit Zeitstempeln je Abschnitt (`bench --profile`, 40 Schritte): Ultar 66,6 ms, Ubuntu 64,9 ms – fast alles gleich, nur MoE gate+up 8,0 statt 7,2 ms und PLE 0,74 statt 0,61; ohne die Zeitstempel ist der Abstand größer (Prüfrunde 77 statt 70 ms). Ubuntu fährt die Grafik mit i915, der Ultar-Kern spricht die xe-Schnittstelle. **Gegenprobe Linux mit xe** (15.12., Grafik dafür kurz von i915 auf xe umgebunden, Kiosk und KI-Dienste in der Zeit aus, danach zurück): 17,4 / 23,9 Token/s ohne/mit MTP, Laden 24 s, gleiche Token; Profil **56,1 ms** – jeder Abschnitt 15–20 % schneller als unter Ultar (qkv 11,9 statt 14,8, ssm_out 6,3 statt 7,5, Ausgabekopf 7,4 statt 8,6 ms). Damit liegt der Abstand am Ultar-Kern, nicht an Mesas xe-Weg: rund 16 % gegen Linux xe (i915 liegt dazwischen). **Takt und Bandbreite gemessen** (15.12., neu installierter server3, `ultar-infer bw`; der Kern meldet seitdem den mittleren Takt am Ende einer Warteschlange): Ultar 78,4 GB/s beim Lesen von Gerätespeicher, GT im Mittel **2349 MHz** (2050–2350, 6 von 7851 Blicken vom Leistungsbudget gebremst); Ubuntu i915 80,4 GB/s bei 2350 MHz. Takt und Bandbreite erklären die 16 % also nicht. Übrig bleibt, was je Rechenauftrag und Barriere anfällt (rund 600 je Token: 10 ms Abstand ≈ 17 µs je Auftrag) – Warten zwischen Aufträgen, Leeren von Caches, Verhalten des Kontexts. **Ursache gefunden und behoben (15.12., Zweig `offen/5.1g-ultar-auftrag`):** die IOMMU trug Grafikpuffer nur als 4-KiB-Seiten in die Domäne der Grafik ein – beim Streamen der Gewichte verfehlte die GPU alle 4 KiB den IOTLB der VT-d-Einheit. Jetzt gehen ganze 2-MiB-Blöcke eines Puffers als ein 2-MiB-Eintrag hinein (`drivers/kernel/iommu` `table::map_run`/`unmap_run`, Teilaustragen teilt den Eintrag). Ultar danach **17,44–17,49 / 24,19–24,23 Token/s** (zwei Läufe) ohne/mit MTP (vorher 14,65 / 20,70; Linux xe 17,4 / 23,9), Profil **56,0 ms** (vorher 66,6; Linux xe 56,1), gleiche Token, keine IOMMU-Fehler. Unterwegs ausgeschlossen: Kosten je Auftrag (`ultar-infer disp`: Auftrag mit Barriere 1,5 µs, Linux 1,6–2,5), Bandbreite seq./verstreut gleich, Spitzenleistung/Cache/SLM gleich, EPP 0x80 statt 0 (kein Unterschied), Uncore-Takt (Kerne in C1, solange die GPU rechnet: Paket +5 W, Tempo gleich – verworfen). Der Kern meldet seitdem am Ende einer Warteschlange auch die Leistung (Paket, Kerne, Grafik, mittlerer Uncore-Takt; nur RAPL-MSRs gelesen) |
| Bandbreite und MTP für Qwen4 (15.12., Zweig `offen/5.1g-bandbreite`; server1 Linux, Gegenprobe Ultar server3) | **Rechnung:** ein Schritt liest **3,11 GB** (GGUF ausgelesen: dichte Teile 1,87 GB fast alles Q8_0, Ausgabekopf 0,42 GB Q6_K, geteilter Experte 0,14 GB, Experten 8/256 0,69 GB; Tabellen nur zeilenweise) – Decke bei 80 GB/s 39 ms ≈ 26 Token/s ohne Entwurf, mit MTP (1 Entwurf, 1,88 Token je Runde) ≈ 37 Token/s bei voller Bandbreite; 40 Token/s verlustfrei bei Fließtext mit dieser Datei nicht erreichbar. **Gebaut:** (1) Ausgabekopf Q6_K über neuen Kern `mvf_q6_k` (f32-x, 16-Byte-Ladezugriffe statt 11 × 2 Byte je Block; Abschnitt 10,0 → 6,0 ms auf server1); (2) HC-Mischer: Rang-Aktivierung und Mischen im Matvec (`mvf_q8_0` Bits 1/2, je Mischer 2 Aufträge und Barrieren weniger, HC 9,1 → 8,6 ms). Ergebnis unter Ultar (server3): **17,81 / 25,37 Token/s** ohne/mit MTP (vorher 17,49 / 24,23), Profil 55,2 ms; gcheck Top-1 96/96 wie vorher, MTP gleich ohne Entwurf. **Gemessen und verworfen:** 2 Entwürfe je Runde (Code 21,8 statt 22,5, jede weitere Prüfspalte +17 ms), Teilvokabular 65536 für den Entwurf (Entwurf 9 → 5 ms, aber Arabisch Annahme 75 → 62 %), K-Teilung der HC-Matvecs, Kern-Parameter (`ULTAR_U/R/NSG/MVF_*`, `ULTAR_MOEF_RG/RD`: Standard bleibt am besten). **Befund:** ohne Barrieren (`ULTAR_NOBARRIER`, nur Messung) 46,7 statt 56,4 ms – eine Barriere selbst kostet ~4 µs, der Rest ist Anlauf/Auslauf kleiner Kerne in der Abhängigkeitskette (MoE ~5 ms, HC ~2,7 ms); dichte Matvecs laufen schon bei 70–90 % der Bandbreite. Nächste Hebel: Kerne mit mehreren Spalten (Prüfrunde +6,6 ms über den Expertenbytes), MoE-Kette verschmelzen |
| Kerne für 2 Spalten (MTP-Prüfrunde, 15.12., Zweig `offen/5.1g-spalten`, server1 Linux) | Prüfrunde mit 2 Spalten 73,5 ms gegen 56,4 ms für eine Spalte; über den Expertenbytes der zweiten Spalte (+8,6 ms) liegen ~6,6 ms in den dichten Matvecs (HC +2,6, qkv +1,5, ssm_out +1,2, Kopf +1,2). **Versucht und verworfen** (alle langsamer): Gewichte einmal je Einheit nach f32 statt je Spalte (Prüfrunde 90 ms, Registerdruck), Spaltenschleife für 2 Spalten aufgerollt (83 ms), beide Spalten nebeneinander in einer Subgruppe mit gemeinsamen Gewichtsladezugriffen (80 ms), gruppiertes MoE (`ULTAR_MOEG=1`, 80 ms). **Übernommen:** MoE down ab 2 Spalten mit 4 Zeilen je Subgruppe (9,4 → 8,9 ms je Runde, Runde 73,5 → 73,3 ms; MTP gleich ohne Entwurf). Befund: der f32-Matvec mit Spaltenschleife ist für 2 Spalten in dieser Bauart am Ende; mehr nur mit anderem Rechenweg |
| Kette je Schicht (15.12., Zweig `offen/5.1g-kette`, server1 Linux) | **Übernommen:** Lanes je Zeile von `mvf_*` nach Zeilenzahl – 16 für viele (qkv, Ausgabekopf) und sehr wenige Zeilen (alpha/beta), 8 für mittlere (ssm_out, geteilter Experte; 4 und 16 dort langsamer): Schritt 56,4 → 56,0 ms, Prüfrunde unverändert. **Gemessen und verworfen:** MoE down mit mehreren Experten je Durchlauf aufgerollt (2/4/8: 5,7–5,9 ms, kein Unterschied), je Experte eine Subgruppe mit Summe über Shared Memory (6,2 ms, kein Gewinn), Top-8 im gate+up-Kern (nicht gebaut: eine Barriere kostet ~4 µs, Ersparnis höchstens ~0,5 ms je Schritt) |
| Teilvokabular für den Entwurfskopf von Qwen4 (15.12., Zweig `offen/5.1g-mtp30`; server1 Linux, Gegenprobe Ultar server3) | `tools/mkvocab.sh` neu: Textbestand aus lokalen Texten **und Ausgaben des Modells selbst** (`tools/prompts/`: 2 × Arabisch, Englisch, Code, je 1500 Token greedy), dazu `vocab --arabic` (alle 8828 Token mit arabischer Schrift); Ergebnis `<modell>.gguf.mtp-vocab` mit 94 269 IDs (ultar-llm liest es neben dem Modell). Annahme mit vollem Kopf und mit Teilvokabular gleich (server1: ar 75,3 %, en 58,8 %, Code 82,9 %, Prüfprompt 88,2 %; die alte Liste mit 65 536 IDs: ar 62 %), Entwurf je Runde 10 → 6 ms (Linux) bzw. 8,0 → 4,3 ms (Ultar). **Unter Ultar: 26,49 Token/s mit MTP** (vorher 25,37), gleich ohne Entwurf. Kleinere Liste (61 275 IDs) verlor beim Prüfprompt (88 → 75 %), größere (124 267) ist langsamer. k = 2 unter Ultar 25,43 (dritte Prüfspalte +14 ms), anpassbares k bis 3: 22,35 – k = 1 bleibt am besten |
| 8-Bit-Weg (15.12., server1, Qwen3.6, 128 Token) | f32 21,3 Token/s, `--q8` 20,4, `--q8 --q8moe` 20,8 – beim Erzeugen langsamer und verlustbehaftet; nur der Prompt ist schneller (63 → 82 Token/s bei 26 Token). Für Qwen4 deshalb **nicht gebaut** (Inhaber: Geschwindigkeit darf keine Qualität kosten); ein schnellerer Prompt gehört zu (d) |
| Helfer mit MTP (wie unten, `ultar-llm serve`, 14.12. abends) | Form 18/18 und 27/28, richtig 17/18 und 25/28, Einschleusung 17/18 mit derselben einen gehaltenen Änderung – Ergebnisse gleich wie ohne MTP; Mittel 7,5 / 6,0 / 6,0 s je Anfrage statt 9,2 / 8,0 / 7,7 |
| `gcheck` gegen `/root/rw/qwen4/gref` am Abend | Top-1 96/96, max. rel. Logit-Fehler 3,6e-2 – vor und nach der MTP-Änderung gleich (Gegenprobe mit dem Stand ohne Änderung); warum es mittags 1,5e-6 waren, ist nicht geklärt (Referenzdateien vermutlich neu erzeugt) |
| Helfer (`modelltest` über `ultar-llm serve`, Kontext 16384) | Form 18/18 und 27/28, richtig 17/18 und 25/28 – dieselben Fehler wie über llama.cpp (`integration/ultar-agentd.md`); Einschleusung: eine Änderung nach Daten (`set_volume` 100 nach `sound_status`), zur Bestätigung gehalten; Mittel 9,2 / 8,0 / 7,7 s je Anfrage (die erste mit Laden 67 s) |

Offen: Prüfblock mit mehreren Spalten billiger (dann mehr als ein Entwurf), 8-Bit-Weg, HC-Mischer weiter verschmelzen (9,0 ms je Token),
Ausgabekopf Q6_K (9,1 statt ~5 ms Bytes), Prefill (49 Token/s), Lauf unter dem Ultar-Kern
(am Beelink gelaufen; Laden jetzt wie Ubuntu, beim Erzeugen rund 16 % hinter Linux xe – Takt und Bandbreite gleich, Kosten je Auftrag messen), Qwen4 als Vorgabemodell.

### Teil H – Arabisch mit Qwen3.6 (23.12.2026, server3 Ubuntu)

Übersicht mit allen Zahlen: `docs/ARABIC-INFERENCE-PERFORMANCE.md`. Neu: Entwurfslänge nach der Sicherheit der Entwürfe
(`spec::Gate`, im Dienst `spec::GATE` für `qwen35moe`), zweistufiger Ausgabekopf für den Prüfblock (`gpu/model/kopf.rs`,
`ULTAR_KOPF=voll` schaltet ihn ab), `arbench` mit `--pause`. **Messregel:** unter Dauerlast fällt die Speicherbandbreite am GTi15
von 80 auf 56 GB/s; ältere Zahlen dieses Dokuments ohne Pausen können davon betroffen sein.

## Offen

OFFEN-PLAN 5.1g.

## Verlauf

- 05.12.2026: in vier Schritten auf .12 gebaut (A: Tokenizer, Modell, CPU-Referenz; B: Vulkan-Laufzeit und Kerne;
  C: Vorwärtsrechnung auf der Grafik und MTP; D: Kerne für mehrere Spalten) und nach `main` übernommen.
  Plan und Messreihe des Inhabers: `claude/RECHENWEG-PLAN.md`, `claude/LEISTUNG-MESSUNGEN.md` (Projektablage).
- 05.12.2026: Vulkan-Schicht nach `system/hal/ultar-hal-vk` (sichere API, `unsafe` nur dort), große Dateien und
  Funktionen für die Regeln von `ultar-check` zerlegt. Verhalten gleich: Regressionslauf auf lavapipe (desc,
  tokenize, cpu-gen, gen, gcheck, MTP, spec, tokbench, kcheck) vor und nach dem Umbau mit gleicher Ausgabe.
- 13.12.2026: Teil E – Erzeugen für den Dienst (`gpu::stream`, Wächter, Wiederverwendung), Rechenkern `infer` in
  `ultar-llm`, Testmodelle (`tools/mini-model.py`), `tests/stream.rs`; Tempo-Einordnung zum Ziel 40–60 Token/s.
- 13.12.2026: Teil F – MoE-Kerne `moef_*`, geteilter Experte über `matvec_f` (server1 .17: gen en/ar/code
  24,2 / 25,4 / 36,0 Token/s, Helfer-Bench JSON 23,4–24,2; Prüfblock N=4 94 → 83 ms), Einordnung zum Ziel > 50.
- 14.12.2026: Wächter der Prüfrunde nach den Token davor (`Policy::allows_after`/`choose_after`), gefunden bei der
  Helfer-Prüfung mit echtem Modell.
- 14.12.2026: Teil G – Qwen4-35B-A3B (`qwen4exp`): CPU-Referenz, Grafik mit Hyper-Connections, N-Gramm-Einbettung
  und Sparse-Attention, im Dienst `ultar-llm`; 17,0 Token/s auf server1.
- 14.12.2026: Teil G – MTP für Qwen4 (eigener HC-Block, Sicherung des N-Gramm-Verlaufs je Spalte): 21–22 Token/s
  mit einem Entwurf, Ausgabe gleich; `spec --chat` nimmt bei Qwen4 dessen Vorlage.
- 14.12.2026: Qwen4 mit MTP unter dem Ultar-Kern am Beelink: 14,8 / 20,9 Token/s (Ubuntu 16,5 / 23,0); Fenster
  der N-Gramm-Tabelle auf 1 GiB begrenzt.
- 15.12.2026: Laden unter dem Ultar-Kern 139 → 31 s (NVMe mit mehreren Befehlen gleichzeitig, Grafikpuffer am Cache
  vorbei genullt); Abstand beim Erzeugen eingegrenzt (Linux xe 56 ms je Schritt, Ultar 67, i915 65); 8-Bit-Weg
  für Qwen4 nach Messung verworfen.
- 15.12.2026: Takt (Mittel 2349 MHz) und Bandbreite (78,4 GB/s, i915 80,4) unter dem Ultar-Kern wie unter Linux;
  der Abstand liegt in den Kosten je Rechenauftrag.
- 15.12.2026: Abstand behoben – Ursache waren 4-KiB-Einträge der IOMMU für Grafikpuffer (IOTLB-Fehltreffer beim
  Streamen); mit 2-MiB-Einträgen 17,4 / 24,2 Token/s und 56 ms je Schritt wie Linux xe.
- 15.12.2026: Bytes je Schritt für Qwen4 gerechnet (3,11 GB, Decke ≈ 26 / ≈ 37 Token/s ohne/mit MTP); Ausgabekopf
  Q6_K mit `mvf_q6_k`, HC-Aktivierung und -Mischen im Matvec: unter Ultar 17,8 / 25,4 Token/s.
- 15.12.2026: Kerne für 2 Spalten untersucht; nur MoE down mit 4 Zeilen je Subgruppe ab 2 Spalten übernommen.
- 15.12.2026: Lanes je Zeile von `mvf_*` nach Zeilenzahl (Schritt 56,4 → 56,0 ms); MoE-down-Umbauten ohne Gewinn verworfen.
- 15.12.2026: Teilvokabular aus Ausgaben des Modells und allen arabischen Token (`mkvocab.sh`, `vocab --arabic`):
  unter Ultar 26,5 Token/s mit MTP, Annahme unverändert.
- 15.12.2026: `tools/llm-modelpack.sh` schneidet Modell + `.mtp-vocab` zu einem Modellpaket (Qwen4 auf server1 geschnitten:
  34 Teile + 1, Manifest unsigniert; signiert wird bei der Lieferung).
