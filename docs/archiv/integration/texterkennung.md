# Texterkennung (`system/services/ultar-ocr`)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` 023af35f (NPU-Weg: Zweig `offen/4.5c-npu-modelle`) · Beleg: Linux (Tests mit den echten Modellen, 02.12.2026; NPU-Weg server1 .17, 13.12.2026); am Gerät nicht gelaufen

## Zweck

Eigene Texterkennung mit KI-Modellen in reinem Rust, ohne Netz und ohne Tesseract (Entscheidung des Inhabers,
02.12.2026). Sie liest Text aus Bildern: für den Bildbetrachter („Text“ im geöffneten Bild), für den
Bildschirmfoto-Dienst („Bildschirmtext“) und für den Helfer, der damit den Bildschirm auch ohne Bildeingang des
Sprachmodells lesen kann.

## Aufbau

### Bibliothek

* Bibliothek `ultar-ocr`: `Engine::load(dir)`, `Engine::recognize(&Picture) -> Vec<Line>` (Text in Lesereihenfolge, Ort der
  Zeile, Sicherheit). Läuft in `tract` (reines Rust, wie der Gesichtsdienst), ohne Netz.
* `find` – Zeilen finden: Modell malt je Bildpunkt die Wahrscheinlichkeit für Text; zusammenhängende Flächen werden zu
  aufrechten Rechtecken, etwas vergrößert, von oben nach unten sortiert.
* `read` – Zeile lesen: Ausschnitt auf 48 Bildpunkte Höhe, Breitenstufen 160/320/640/1280 (Modell je Stufe beim ersten
  Gebrauch vorbereitet), CTC-Auswertung. Arabische Zeilen werden in Lesereihenfolge gedreht, lateinische Wörter und
  Zahlen darin behalten ihre Richtung. Zeilen ohne arabische Buchstaben liest zusätzlich das lateinische Modell (ß,
  Akzente).

### Dienst und Wege

| Aufruf | Wer bietet | Was |
|---|---|---|
| `ocr.read` (Bild als JPEG/PNG bis 900 kB, Kante bis 4096) | `ultar-ocrd` (Benutzer 845, keine Rechte, kein Netz) | Zeilen von oben nach unten mit Ort und Sicherheit; `NoModels`, `BadPicture`, `TooLarge`, `Busy`. Modelle werden beim ersten Aufruf geladen und bleiben; ein Bild zur Zeit neben der Bus-Schleife. Nichts wird gespeichert oder protokolliert |
| `capture.text` | `ultar-captured` | liest die Bildpunkte eines Bildschirms über die Aufnahme des Helfers (`CaptureMasked`: Systemdialoge, sichere Fenster und Blätter der Hülle schwarz, seit 17.12.2026), schickt sie als JPEG an `ocr.read` und gibt die Zeilen in Bildschirm-Bildpunkten zurück; **nichts wird gespeichert**; `NoReader`, wenn das Gerät nicht lesen kann |
| `capture.region`, `capture.at` | `ultar-captured` | die Texte und Bedienelemente der Fenster aus deren Bedienbaum (`docs/COMPOSITOR.md` §2a, seit 24.12.2026); gelesen wird nur, wo es keinen gibt: ein fremdes Fenster ohne Bedienbaum und höchstens drei Bilder ab 200 × 100 Bildpunkten in einem Fenster, das seinen Baum sagt (Webseite, Foto, Scan). `capture.at` liest nie |
| Werkzeuge `see_screen`, `see_part` des Helfers | `ultar-agentd` | nach der Zustimmung der Person im Systemdialog: rufen `capture.region` und `capture.at` (`docs/integration/ultar-agentd.md`, Abschnitt „Bildschirm sehen“) – ein Sprachmodell ohne Bildeingang arbeitet mit Texten. Ein Bild (`capture.look`, dieselbe geschwärzte Aufnahme als JPEG bis 512 KiB → `llm.see`, nur lokal) holt der Helfer nur, wo Texte fehlen. Kein Bildschirmfoto mehr (seit 17.12.2026). Inkognito sperrt es; „Bildschirm sehen: aus“ sperrt es, außer die Person fragt selbst im Reiter Bildschirm (Super+Umschalt+H) |

Hilfen im Vertrag (`ultar_bus::messages::ocr`): `plain(lines)` – gesamter Text; `table(lines)` – Zeilen gleicher Höhe
als Zellen einer Reihe, mit Tabulator getrennt („Als Tabelle kopieren“).

Bus-Regeln (`rootfs/etc/ultar/bus-policy.toml`): `ocr.read` dürfen der Bildschirmfoto-Dienst (`system.captured`) und
der Bildbetrachter rufen; `capture.text` dürfen Helfer und Hülle, `capture.region`, `capture.at`, `capture.tree`,
`capture.look` und `llm.see` nur der Helfer. Kamera, PDF und Dateien haben keine Regel für
`ocr.read`.

Im Bildbetrachter ist „Text scannen“ gebaut (seit 03.12.2026, Commit 95d34956): `apps/ultar-images/src/text.rs`,
`app_text.rs` – das geöffnete Bild geht an `ocr.read`, die Leiste zeigt die Zahl der gefundenen Zeilen und bietet
„Alles kopieren“.

### Modelle (im Repo unter `ocr/`)

PP-OCRv5 „mobile“ (PaddleOCR), als ONNX aus dem Projekt „GreatV/oar-ocr“ v0.3.0; Herkunft und Lizenzhinweis in
`ocr/README.md`. `tools/vm/make-vmware.sh` kopiert sie nach `/usr/lib/ultar/ocr/`.

**NPU-Weg (13.12.2026):** dieselben Modelle, am Bau-Rechner für die NPU übersetzt (`tools/npu/blobs.py`:
`npu/find.blob`, `npu/read-{ar,la}-{160,320,640,1280}.blob`, `npu/manifest.txt`), laufen über `ultar-hal-npu`
(Level Zero, kein OpenVINO am Gerät; `src/npu.rs`). Fehlen NPU, Laufzeit oder ein Blob, rechnet `tract` wie bisher;
`ULTAR_OCR_NPU=0` schaltet ab. Ins Abbild kommen die Blobs mit `OCR_NPU=<ordner>` von `tools/vm/make-vmware.sh`
(nach `/usr/lib/ultar/ocr/npu`; sie entstehen dort, wo ein NPU-Compiler ist, und liegen nicht in Git); `ocrd.toml` hat
dafür das Recht `compute` (nur der Knoten der NPU). Der statische Dienst des Abbilds übergibt an seinen NPU-Bau
(`scripts/build-npu-dienste.sh`, `/usr/lib/ultar/npu/ultar-ocrd`, wie bei `ultar-voiced`), wenn die Pakete
`grafik-laufzeit` und `npu-laufzeit` da sind. Fachdokument der NPU: `intel-npu.md`, N4b.

## Verhalten und Grenzen

**Nur bei Bedarf** (`docs/architecture/adr-wecken-und-ruhe.md`): `ocrd` läuft nicht dauernd. Ein Aufruf von `ocr` weckt es
(der Vermittler behält den Aufruf, bis der Dienst da ist – die erste Lesung dauert so lange länger), nach 2 min Ruhe
geht es selbst; Wecken steht im Journal des Dienstverwalters.
Dienstdatei `rootfs/etc/ultar/services/ocrd.toml`: `wake = ["call:ocr"]`, `idle_stop = 120`, Speichergrenze 768 MB
(ungemessen).

- Ein Bild zur Zeit; ein zweiter Aufruf während einer Lesung bekommt `Busy`.
- Schwäche des kleinen Lesemodells: Ziffern in arabischen Zeilen werden zu arabisch-indischen Ziffern („2.0“ → „٢“).
- Gedrehte und schräge Zeilen werden nicht ausgerichtet (Zeilen sind aufrechte Rechtecke).
- „Als Tabelle kopieren“ gibt es nur als Hilfe im Vertrag (`table`); „Schwärzen“, das Markieren einzelner Zeilen und
  eine PDF-Ausgabe mit unsichtbarer Textschicht gibt es nicht.
- Der Kern erlaubt einem Prozess 48 Zusatzgruppen (`MAX_GROUPS` in `kernel/ultar-kern/src/cred.rs`); der Vermittler
  `busd` ist je Dienstbenutzer in einer Gruppe.

## Prüfung

`tools/ocr-e2e/tests/models.rs` (läuft nur mit `ULTAR_OCR_MODELS=<Ordner>`): eine Seite, mit dem Textsatz des Systems gezeichnet, hell
und dunkel, 1800×600, fünf Zeilen (Englisch, Deutsch mit Umlauten/ß/€, Arabisch, Arabisch mit Zahl). Ergebnis: alle
Zeilen gefunden; vier von fünf je Seite zeichengenau oder mit einem falschen Zeichen (dunkel: „Os“ statt „OS“); die
gemischte Zeile „الإصدار 2.0 متوفر الآن“ hat die Wörter richtig, die Zahl wird zu „٢“ – Schwäche des kleinen Modells.
Zeit je Seite rund 1,3 s auf einem Kern des Bau-Rechners (Laden 0,1 s).
Auf server1 .17 (13.12.2026): mit `tract` 0,75–0,77 s je Seite, auf der NPU 0,26–0,27 s (Laden 0,14 s); auf der NPU
fehlt in der gemischten Zeile zusätzlich das Leerzeichen vor „٢“ (hell 5 statt 4 falsche Zeichen, der Test erlaubt
dort auf der NPU 5).

Weitere Tests: Unit-Tests in `system/services/ultar-ocr/src` (`find.rs`, `read.rs`, `picture.rs`, `file.rs`,
`service.rs`), `system/services/ultar-ocr/tests/quiet.rs`, im Bildbetrachter `apps/ultar-images/tests/text.rs` (mit
einem Ersatz für den Dienst). Am 05.12.2026 nicht neu ausgeführt.

Nicht geprüft: Fotos von Papier, Handschrift, schräger Text, Tabellen, große Seiten, jedes Gerät (Beelink, Handy),
Speicherbedarf und Tempo am Gerät.

## Offen

- siehe OFFEN-PLAN 5.2b – „Text scannen“ in Kamera, Dateien und PDF; Lauf am Gerät.
- siehe OFFEN-PLAN 1.2b und 9.7a – Texterkennung am Beelink gegen den echten `ultar-ocrd`.
- siehe OFFEN-PLAN 5.7 – Texterkennung, Rest.
