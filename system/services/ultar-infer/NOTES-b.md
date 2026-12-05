# NOTES-b – Vulkan-Laufzeit und Rechenkerne (Agent B, Zweig `b-vk`)

Stand 05.12.2026, Server .12 (Core Ultra 9 285H, Arc 140T „Intel(R) Graphics (ARL)“, Mesa 25.2 ANV, i915,
Kernel 6.8, DDR5-5600 2-kanalig = 89,6 GB/s theoretisch). Alle Zahlen gemessen; auf .12 liefen waehrenddessen
fremde Sitzungen (u. a. ein zweiter `llama-server` mit Qwen4-35B auf derselben Grafik, `ultar-camerad` mit
2×100 % CPU). Messungen wurden mit `quiet.sh` gestartet (wartet, bis fremde llama-server < 5 % CPU haben);
trotzdem schwanken Kernzeiten zwischen Laeufen um bis zu ±20 % (Grafiktakt teilt sich das Leistungsbudget
mit der CPU-Last). Last je Messung steht dabei (`uptime`).

## 1. Ergebnis in Kuerze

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

## 2. Laufzeit-API (`src/vk/`)

```rust
use ultar_infer::{gguf::Gguf, vk::{Ctx, Weights, Kernels, MemKind, EltOp, QAct, Push}};
let ctx = Ctx::new()?;                          // Geraet, eine Compute-Queue (ULTAR_VK_DEVICE=<i> erzwingt)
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

### Kerne (`Kernels`)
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

## 3. Gewichte ohne Kopie – was gemessen wurde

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

## 4. R0 Bandbreite (`ultar-infer bw <modell>`)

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

## 5. Kerne: Mikro-Bench (`ultar-infer kbench <modell> 1 4`)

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

### Genauigkeit (`ultar-infer kcheck <modell>`, `cargo test --release`)
Fehlermass: max |gpu − ref| / max |ref| (normweise) gegen `quant::dequant_row` mit f64-Summen, echte Tensoren,
x gleichverteilt in [−1, 1]. f32-Weg: alle Matvec-Formate, N = 1/3/16, MoE gate+up/down (Q4_K, Q5_K, Q6_K),
Router F32/BF16 (IDs identisch), Normen, Elementweise, Embedding, Argmax: **max. 9,6e-7** (Grenze 1e-3).
8-Bit-x-Weg (Q8_0/Q4_K/Q5_K, N = 1/5/16): **3,3e-3 … 5,1e-3** (Grenze 1e-2; Rundung der Aktivierungen auf 8 Bit
je 32er-Block, wie llama.cpp sie auf dem Prozessor ebenfalls macht). Fuer die Pruefung gegen die CPU-Referenz
(Logits < 1e-2, Top-1 gleich) muss Agent C das am echten Modell bestaetigen; sonst f32-Weg nehmen.

## 6. Geruest-Token (`ultar-infer tokbench <modell> 1,2,4,8 [Token]`)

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

## 7. Was nicht geholfen hat / gescheitert ist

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

## 8. Offene Punkte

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

## 9. Dateien

- `src/vk/{ctx,buffer,pipeline,cmd,weights,kernels,bench,check,tokbench}.rs`, `build.rs` (glslc → SPIR-V, eingebettet)
- `shaders/*.glsl` (Teile), `shaders/*.comp` (Kerne; `mv_*`, `mvq_*`, `moe_*` erzeugt `gen.sh`)
- `tests/vk_kernels.rs` (ueberspringt ohne Grafik/Modell)
