# NOTES-a – Agent A (Zweig `a-cpu`): Tokenizer, ModelDesc, CPU-Referenz

## Stand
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

## Aenderungen ausserhalb der eigenen Dateien (begruendet)
- `Cargo.toml`: Abhaengigkeit `unicode-properties = "0.1"` (reines Rust) fuer Unicode-Kategorien L/M/N der
  Vor-Tokenisierung. Keine C-Abhaengigkeit.
- `src/lib.rs`: nur Moduldeklarationen `cpu`, `model`, `tokenizer` ergaenzt.
- `src/gguf.rs`, `src/quant.rs`: unveraendert.

## Mathematik (geprueft am llama.cpp-Quelltext und durch Messung)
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

## Abgleich mit llama.cpp (Abnahme)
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

## Messwerte (05.12.2026, .12, Last ~12–15 durch fremde Laeufe)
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

## Offene Punkte
- Prompt wird Token fuer Token gerechnet (kein Chunk-Verfahren der DeltaNet); fuer die Referenz ausreichend.
- MTP-Block (blk.40) nur beschrieben, nicht gerechnet.
- `chatml` bildet nur Nachrichten + Antwortbeginn nach (keine Werkzeug-/Systemlogik der Jinja-Vorlage).
- Unicode-Tabellen kommen aus `unicode-properties`; bei seltenen Zeichen kann die Unicode-Version von llama.cpp abweichen.
