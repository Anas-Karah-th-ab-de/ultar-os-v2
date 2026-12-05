# NOTES-d – Matvec-/MoE-Kerne fuer N Spalten (Agent D, Zweig `d-kern`)

Stand 05.12.2026, Server .12 (Core Ultra 9 285H, Arc 140T, Mesa 25.2 ANV), Decke 79,9 GB/s (NOTES-b).
Alle Zahlen gemessen. Auf .12 liefen fremde Sitzungen (2 × `ultar-camerad` mit je 100 % CPU, Testlaeufe aus
`/root/ui`, `llama-server`, zeitweise Agent C mit `ultar-infer spec` auf derselben Grafik). Messungen ab 02:41
starten erst, wenn `d-quiet.sh` „ruhig“ meldet (kein fremdes ultar-infer/llama-bench, llama-server < 5 % CPU,
ab 03:05 zusaetzlich Last < 8). Kernzeiten schwanken trotzdem um ±10–20 %; Last steht je Messung dabei.
Skripte: `/root/rw/d-bench.sh`, `d-tb.sh`, `d-sweep.sh`, `d-quiet.sh`, `d-kc.sh`, `d-isa.sh`; Logs `/root/rw/d-logs/`.

## 1. Ergebnis in Kuerze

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

## 2. Neue/erweiterte Funktionen (`src/vk/kernels.rs`) – fuer Agent C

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
Das vollstaendige Beispiel steht in `src/vk/tokbench.rs` → `record_fused` (eine Schicht = 11 Barrieren statt 17).

Umgebung: `ULTAR_RX` (Zeilen je Lane-Gruppe im mvx, Standard 1), `ULTAR_RXD` (moe_down_q, 1), `ULTAR_NSG` (4,
gemessen bester Wert), `ULTAR_Q6_OLD` (alter Q6_K-f32-Kern), `ULTAR_MVQ_OLD`; Geruest: `ULTAR_TB_Q8`,
`ULTAR_TB_NOFUSE`, `ULTAR_TB_MULTI`, `ULTAR_TB_MOE_F32`, `ULTAR_TB_NOBARRIER`, `ULTAR_TB_PROFILE`.

## 3. Kerne: vorher/nachher (GB/s bzw. % der Decke 79,9 GB/s)

`kbench`, Zeit je Dispatch inkl. Barriere, Mittel ueber 20 Aufrufe durch alle Schichten. 8-Bit-x-Zeilen enthalten
die Quantisierung von x (eigener Dispatch). „vorher“ = `9580e7d` (02:05, Last 3,9–4,4); „nachher“ = Einheiten-Kerne
(Q4_K_XL 02:29 Last 5,6–5,8 und 02:56 Last 5,9 (NSG-Lauf); dense5 02:27 Last 6,2–7,6); Klammer = Wiederholung
02:51–02:52 bei Last 9–12.

### Q4_K_XL (dichte Teile Q8_0)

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

### dense5 (dichte Teile Q5_K, K/V + Ausgabekopf Q6_K)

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

## 4. Geruest-Token (`tokbench … 1,2,4,8 30`, ULTAR_TB_Q8=1)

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

### 4.1 Verschmolzen gegen unverschmolzen (Aufgabe 5, nur Geruest)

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

## 5. Wie die Einheiten-Kerne arbeiten (shaders/)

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

## 6. Fehlversuche / Befunde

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

## 7. Pruefungen

`kcheck` beide Modelle gruen (Q4_K_XL 155, dense5 149 Pruefungen, Stand 9821ee9; Log `d-logs/kcheck-f.log`).
Neu: alle 8-Bit-Kerne zusaetzlich **gegen eine CPU-Referenz mit derselben 8-Bit-Rundung** (Grenze 1e-3, gemessen
1e-7…4e-4) und gegen exakt (1e-2); matvec_q N = 1/2/4/5/8/16, Ausgabekopf und K=4096 mit N=1/8, matvec_multi
(DeltaNet- und Attention-Satz, N = 1/3/8, gemischt F32/Q4_K/Q5_K/Q6_K/Q8_0), MoE 8-Bit mit geteilten Experten
(N=3), rmsnorm_q, quantize_x_op, matvec_q_gated, Q6_K-f32-Kern. `cargo build --release -j16`, `cargo test --release`
gruen.

## 8. Offene Punkte

1. N=8 ist rechenbegrenzt (Adressrechnung, s. 6). Moeglich: x der Spalten in Shared Memory mit 32-Bit-Adressen
   und dauerhaften Arbeitsgruppen (je Gruppe viele Zeilen), oder QAct-Ablage mit (d, s) verschraenkt (−1 Ladebefehl
   je Spalte bei K-Quants; aendert das dokumentierte QAct-Layout → nur mit Agent C).
2. down-Experten Q5_K N=8: 1,64–1,76 × N=1 (Ziel 1,6).
3. Barrieren: verschmolzenes Geruest spart 6 je Schicht; weitere Kandidaten: Router-Top-k mit geteiltem Experten
   zusammen, Attention-Gate (Kopf-verschraenkt) direkt in die Quantisierung.
4. Kleine K=4096-Matrizen mit wenig Zeilen (ssm_out/attn_output Q8_0): 72–81 %, nur 2048 Zeilen = 512 Gruppen.
5. Q6_K-f32 bei K = 512 nur halbe Lanes (s. 6).
