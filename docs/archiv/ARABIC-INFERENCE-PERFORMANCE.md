# Arabische Texterzeugung mit `ultar-infer` – Tempo am GTi15 Ultra

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 23.12.2026 · geprüft gegen `main` 3d00280d · Art: Einleitung · Gilt: teilweise – Abnahme mit fünf Läufen steht aus

Auftrag des Inhabers vom 23.12.2026: über 50 Token/s bei arabischer Erzeugung, gleiches Modell, gleiche Quantisierung,
gleiche Ausgabe. Fachdokument des Rechenwegs: `docs/integration/ultar-infer.md`.

## Ergebnis

**Ziel A (über 50 Token/s) ist nicht erreicht und mit diesem Modell auf diesem Speicher verlustfrei nicht erreichbar.**
Ziel B: gemessen sind **30,0 bis 37,6 Token/s, Median über sieben arabische Texte 32,2** – unter Ubuntu, je Text ein
gewerteter Lauf nach einem Vorlauf, 20 s Pause vor jedem Lauf. Die Ausgabe war in jedem Lauf Token für Token gleich der ohne Entwurf.

Die Abnahme (fünf gewertete Läufe, Vergleich mit dem alten Stand unter gleichen Bedingungen, Dauerlast, Auslastung)
brach ab: server3 antwortete am 23.12.2026 ab etwa 10:55 UTC nicht mehr. Ursache unbekannt.

| Text | höchstens 1 Entwurf | nach Sicherheit (neu) | Token je Runde |
|---|---:|---:|---:|
| 1 Hocharabisch | 28,95 | 30,15 | 1,88 |
| 2 lange Absätze | 29,38 | 30,01 | 1,82 |
| 3 Technik | 30,98 | 33,96 | 2,46 |
| 4 Fragen und Antworten | 31,42 | 37,55 | 2,75 |
| 5 Zahlen und Zeichen | 32,21 | 36,29 | 3,00 |
| 6 Arabisch mit Englisch | 29,59 | 32,16 | 2,28 |
| **Median der sieben** | **29,59** | **32,16** | |

Text 7 (lange Erzählung) ist im Median enthalten; seine Einzelwerte sind nicht gesichert.

| Messung | vorher | nachher |
|---|---:|---:|
| Arabisch erzeugen, Token/s | 24,1 (ein Text, 2 Läufe, ohne Wärmekontrolle) | 32,2 (Median, s. o.) |
| Arabisch einlesen, Token/s | nicht gemessen | 65–78 (Prompts mit 31–52 Token) |
| Zeit bis zum ersten Token | nicht gemessen | 0,40–0,80 s |
| Arbeitsspeicher des Prozesses | nicht gemessen | 21,7 GiB (Spitze, darin die eingeblendete Datei) + 22,8 GB Gewichte auf der Grafik |
| Grafik-Auslastung | nicht gemessen | 99 % der Erzeugungszeit |
| Prozessor-Auslastung | nicht gemessen | unter 1 % eines Kerns |
| Ausgabe | Bezug | gleich, kein U+FFFD |

„Vorher“ und „nachher“ sind **kein sauberer Vergleich**: der alte Wert entstand ohne Pausen (siehe Wärme). Sauber verglichen
sind die einzelnen Änderungen unten.

## Umgebung

- Beelink GTi15 Ultra (server3): Core Ultra 9 285H, 2 × 48 GB DDR5-5600, integrierte Grafik Arrow Lake bei 2350 MHz,
  PL1 = PL2 = 54 W; Ubuntu, Kern 7.3.0-15, i915, Mesa 26.2.4 (ANV).
- Modell `Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf`, 22 853 663 008 Byte; SHA-256 in diesem Lauf nicht mehr ermittelt.
- `ultar-infer` über Vulkan, f32-Aktivierungen, KV f16, 256 Token je Text, greedy.
- NPU: Gerätedatei `/dev/accel0` vorhanden, für diesen Rechenweg nicht benutzt.

## Was gebremst hat

1. **Speicherbandbreite.** Ein Schritt liest 2,14 GB dichte Teile und je Spalte 0,61 GB Experten. Kalt liest die Grafik
   78–81 GB/s.
2. **Wärme – neuer Befund.** Direkt nach Dauerlast waren es **56 GB/s**, nach 150 s Pause wieder 78–81. Grafiktakt (2350 MHz),
   Paketleistung (35–37 W) und die Drosselmeldungen der Grafik blieben dabei unverändert; Prozessor 73 gegen 66 °C. Die
   Prüfrunde dauerte dann 65 statt 54 ms. Vermutet, nicht belegt: der Arbeitsspeicher drosselt; seine Fühler liefert das System nicht.
   Für lange Antworten zählt damit die Kühlung mehr als jede Änderung hier.
3. **Annahme der Entwürfe.** Bei arabischem Fließtext trifft der erste Entwurf in 67–80 % der Runden.

## Änderungen (verlustfrei)

| Änderung | Wirkung, einzeln gemessen | Mehrbedarf |
|---|---|---|
| **Entwurfslänge nach Sicherheit** (`spec.rs` `Gate`, Kerne `conf1/conf2`): entworfen wird, solange das Produkt der Wahrscheinlichkeiten ≥ 0,45 ist, geprüft ab 0,3 | Median 29,59 → 32,16 (+8,7 %) gegen höchstens einen Entwurf | – |
| **Ausgabekopf in zwei Stufen** (`gpu/model/kopf.rs`, Kerne `kopf_*`): obere 4 Bit für alle Zeilen, dann nur die Zeilen exakt, die nach Cauchy-Schwarz noch gewinnen können | Kopf 7,69 → 5,61 ms, 32,03 → 32,92 Token/s (+2,8 %, zwei Entwürfe); 31,06 → 31,44 (ein Entwurf) | 287 MB, Rechnung beim Laden |
| **Teilvokabular für Qwen3.6** (`mkvocab.sh … 32768`, 38 880 IDs mit allen arabischen Token) | Entwurf 5,4 → 4,2 ms je Runde gegen 95 074 IDs (beide warm), gleiche Annahme (103/153) | 85 MB; Datei `.mtp-vocab` muss neben das Modell |

Reicht die Liste der zweiten Stufe nicht (2048 Zeilen), rechnet der volle Kopf nach; in den Läufen kam das höchstens einmal je Text vor.

**Verworfen:** Speicher vor dem Lesen der Datei belegen und verdichten (große Seiten). Der erste Vergleich zeigte +21 %; mit Pausen
gemessen waren alter und neuer Weg gleich (30,01 / 30,02 / 30,03 / 30,05). Der Unterschied war Wärme.

## Warum 50 nicht geht

Rechnung mit 80 GB/s und voller Auslastung, was kein Weg erreicht: eine Runde kostet 26,8 ms für die dichten Teile und 7,6 ms je
Spalte, dazu etwa 2 ms je Entwurf.

| Entwürfe | Zeit je Runde | Token je Runde (Arabisch) | Grenze |
|---:|---:|---:|---:|
| 1 | 44 ms | 1,7–1,8 | 41 |
| 2 | 54 ms | 1,9–2,3 | 43 |

Bei 50 Token/s müssten zwei Entwürfe 2,7 Token je Runde bringen; Fließtext liegt bei 1,9 bis 2,3. Mehr gibt es nur mit weniger
Bytes je Token (Qualitätsverlust oder anderes Modell), schnellerem Speicher oder einem besseren Entwurf.

## Messverfahren

`ultar-infer arbench <modell> system/services/ultar-infer/tools/prompts/arabisch 256 --runs 5 --pause 20 --subset <vokabular> --modes ohne,mittel:4,0.45/0.3:5`
trennt Einlesen und Erzeugen, zählt Modell-Token, macht einen Vorlauf, gibt Median, Minimum, Maximum und Streuung aus und
vergleicht jede Ausgabe mit der ohne Entwurf. **Ohne `--pause` hängt das Ergebnis von der Reihenfolge ab.**

## Offen

- Abnahme mit fünf Läufen auf server3, Dauerlast, Hash des Modells; danach dieses Dokument berichtigen.
- Vergleich mit Ultar OS: nicht gemessen. Der Neustart hätte laufende Arbeiten auf server3 beendet (PROD-1 baut dort), G1 unter
  Ultar braucht eine Freigabe.
- DFlash: der Entwerfer liegt auf server3, die Annahme für Arabisch ist nicht gemessen.
- Prüfung: 11 Unit-Tests `ultar-infer` (darunter `schranke_haelt`) und 23 von `ultar-llm --features infer` grün, `clippy` ohne
  Befund (server1). `gcheck` gegen die CPU-Referenz und der Lauf im Dienst `ultar-llm` stehen aus.
- Ursache des Bandbreiten-Einbruchs: Kühlung der Speichermodule prüfen.
