# NOTES-c – Grafik-Vorwaertsrechnung, Bench, MTP-Spekulation (Agent C, Zweig `c-gpu`)

Stand 05.12.2026, Server .12 (Core Ultra 9 285H, Arc 140T, Mesa ANV). Alle Zahlen gemessen; Last steht dabei
(`uptime`, 1-min-Mittel). Auf .12 liefen fremde Sitzungen (`/root/ui`-Bauten/-Tests, zwei `ultar-camerad` mit je
100 % CPU, zeitweise Agent D, ein ruhender `llama-server`). Messlaeufe starten ueber `c-tools/quiet.sh` (wartet auf
Last < 7 und keine fremden Grafik-Laeufe); Schwankungen ±10 % bleiben.

**Vorgabe des Inhabers (05.12., verbindlich):** Geschwindigkeit darf keine Qualitaet kosten. Massstab und Zielmodell
ist das **Original** `Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf`; dense5 (Hebel 1) nur Nebenmessung. 8-Bit-Aktivierungen nur
als Standard, wenn verlustfrei (Top-1 identisch, KL < 1e-4 im Mittel, PPL gleich) – **das ist nicht der Fall
(Abschnitt 3), Standard ist deshalb der f32-Weg**, 8-Bit nur als Schalter (`--q8`, `--q8moe`).
MTP-Spekulation ist greedy-identisch geprueft (Abschnitt 6) und der Hauptweg zu mehr Token/s.

## 1. Was gebaut ist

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
| | `src/gpu/model.rs` | `GpuModel`: Puffer, Aufzeichnung eines Blocks (n = 1…16 Spalten) ueber 40 Schichten + Ausgabekopf + Argmax + Zaehler, Prefill, Decode, Logits |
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

### Decode-Schritt = ein vorab aufgezeichneter Befehlspuffer
Embedding liest tok[0] (Geraetespeicher) → 40 Schichten → output_norm → Ausgabekopf → Argmax schreibt tok[0] →
`seq_advance` zaehlt st[0] (Position = KV-Laenge) hoch und haengt den Token an `out_ids`. Kein Wert je Token kommt
aus Push-Konstanten; derselbe Befehlspuffer laeuft ohne Prozessor-Eingriff beliebig oft, auch K Schritte je Submit
(`--reps K`). Je Token nur `submit` + Fence-Wait. Residuen direkt per `accumulate` (ssm_out/attn_output, beide
MoE-down), sigmoid(Gate) des geteilten Experten im Abschnitt von Top-8 → 11 Abschnitte je Schicht.
`--reps 4` bringt +2 % (18,14 → 18,51 t/s, Original f32).

### Prefill
Prompt in Bloecken zu 16 Spalten (`--bs`), dichte Teile/MoE ueber die n-Spalten-Kerne, Conv/DeltaNet/Attention je
Block in einem Dispatch Token fuer Token. Nur der letzte Block rechnet den Ausgabekopf. Block 16 und 1 liefern
bitgleiche Logits (gcheck `--bs 16,1`, identische Fehlerzahlen).

## 2. Richtigkeit (Lehrerzwang gegen `cpu-gen --dump-logits`, 3 Prompts en/ar/code × 32 Token)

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

## 3. 8-Bit gegen f32: Perplexitaet und KL (`ppl`, Original, 1023 Positionen, KV f16)

| Text | Weg | PPL f32 | PPL 8-Bit | ΔNLL ± SE | KL Mittel | KL max | Top-1 gleich |
|---|---|---|---|---|---|---|---|
| llama.cpp README (en/Markdown) | `--q8` | 3,2089 | 3,1875 | −0,0067 ± 0,0062 | **1,19e-2** | 0,74 | 995/1023 |
| | `--q8moe` | 3,2089 | 3,2208 | +0,0037 ± 0,0067 | **1,50e-2** | 1,21 | 988/1023 |
| NOTES-a.md (de) | `--q8` | 14,82 | 14,74 | −0,0057 ± 0,0049 | **9,6e-3** | 0,76 | 988/1023 |
| | `--q8moe` | 14,82 | 14,73 | −0,0061 ± 0,0048 | **8,9e-3** | 0,28 | 981/1023 |

PPL innerhalb der Streuung gleich, aber **KL ≈ 1e-2 (Ziel < 1e-4) und 2,7–4,1 % andere Argmax** → 8-Bit ist nicht
verlustfrei. **Standard bleibt f32.**

## 4. Bench (Format wie llama-bench, je 2 Laeufe nach Vorlauf, `bench` gegen `llama-bench -p 64,512 -n 128 -r 2`)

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

## 5. Wo die Zeit hingeht (Decode, Original, f32, Profil-Marken, 04:22, Last 6,3)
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

## 6. MTP-Spekulation (`spec`, Original, f32, greedy-identisch)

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

### 6b. Anpassbares k (`--adaptive`, k ≤ kmax, Start 2; Teilvokabular 65536; 04:55–05:05, Last 2,7–4,4, 2 Laeufe)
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

## 7. Gescheitertes / Befunde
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

## 8. Offene Punkte
1. **Verlustfreie Geschwindigkeit:** MoE f32 (Kerne von Agent B, 60–77 % der Decke) und Router F32 sind beim
   Erzeugen ~33 % der Zeit und bestimmen die Pruefkosten je Spalte (≈ 17 ms). Ein f32-x-MoE-Kern in Einheiten-Bauart
   (wie mvx/mvf) ist der naechste Hebel; die 8-Bit-Kerne von Agent D sind schneller, aber nicht verlustfrei.
2. Pruefblock N=4 liegt bei 94–107 ms (Geruest 8-Bit: ~60 ms) – Abstand fast ganz MoE f32 + f32-Kopf.
3. Teilvokabular: arabischer Textbestand vergroessern; Rueckfall auf den vollen Kopf bei unsicherem Teil-Argmax.
4. Baum-Entwurf erst, wenn eine Pruefspalte deutlich billiger ist (Abschnitt 6).
5. Prefill (pp512 51 t/s) braucht Matmul-/gruppierte Kerne fuer viele Spalten.
6. `--q8moe` auf dem Original langsamer als f32 – an Agent D/Hauptsitzung (Profil fehlt).
7. Gruppierte MoE (`ULTAR_MOEG=1`): Ursache des Logit-Fehlers 3,5e-2 ungeklaert (abgeschaltet).
