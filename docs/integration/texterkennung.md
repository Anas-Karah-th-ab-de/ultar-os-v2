# Texterkennung (`system/services/ultar-ocr`)

Stand 02.12.2026 · **Erkennung, Dienst `ultar-ocrd`, „Bildschirmtext“ über den Bildschirmfoto-Dienst und der Weg des
Helfers sind gebaut und mit den echten Modellen geprüft; an keinem Gerät gelaufen. Die Oberfläche „Text scannen“ fehlt.**

Entscheidung des Inhabers (02.12.): eigene Erkennung mit KI-Modellen in reinem Rust, kein Tesseract.

## Was steht

* Bibliothek `ultar-ocr`: `Engine::load(dir)`, `Engine::recognize(&Picture) -> Vec<Line>` (Text in Lesereihenfolge, Ort der
  Zeile, Sicherheit). Läuft in `tract` (reines Rust, wie der Gesichtsdienst), ohne Netz.
* `find` – Zeilen finden: Modell malt je Bildpunkt die Wahrscheinlichkeit für Text; zusammenhängende Flächen werden zu
  aufrechten Rechtecken, etwas vergrößert, von oben nach unten sortiert.
* `read` – Zeile lesen: Ausschnitt auf 48 Bildpunkte Höhe, Breitenstufen 160/320/640/1280 (Modell je Stufe beim ersten
  Gebrauch vorbereitet), CTC-Auswertung. Arabische Zeilen werden in Lesereihenfolge gedreht, lateinische Wörter und
  Zahlen darin behalten ihre Richtung. Zeilen ohne arabische Buchstaben liest zusätzlich das lateinische Modell (ß,
  Akzente).

## Dienst und Wege (02.12.)

| Aufruf | Wer bietet | Was |
|---|---|---|
| `ocr.read` (Bild als JPEG/PNG bis 900 kB, Kante bis 4096) | `ultar-ocrd` (Benutzer 845, keine Rechte, kein Netz) | Zeilen von oben nach unten mit Ort und Sicherheit; `NoModels`, `BadPicture`, `TooLarge`, `Busy`. Modelle werden beim ersten Aufruf geladen und bleiben; ein Bild zur Zeit neben der Bus-Schleife. Nichts wird gespeichert oder protokolliert |
| `capture.text` | `ultar-captured` | liest die Bildpunkte eines Bildschirms (wie beim Bildschirmfoto), schickt sie als JPEG an `ocr.read` und gibt die Zeilen in Bildschirm-Bildpunkten zurück; **nichts wird gespeichert**; `NoReader`, wenn das Gerät nicht lesen kann |
| Werkzeug `see_screen` des Helfers | `ultar-agentd` | nach der Zustimmung der Person im Systemdialog: ruft `capture.text` und bekommt **den Text des Bildschirms** (bis 4000 Zeichen) – damit kann auch ein Sprachmodell ohne Bildeingang mit dem Bildschirm arbeiten. Ohne Lesedienst wie bisher: Bildschirmfoto speichern. Inkognito und „Bildschirm sehen: aus“ sperren es wie bisher |

Hilfen im Vertrag (`ultar_bus::messages::ocr`): `plain(lines)` – gesamter Text; `table(lines)` – Zeilen gleicher Höhe
als Zellen einer Reihe, mit Tabulator getrennt („Als Tabelle kopieren“).

Bus-Regeln: `ocr.read` darf nur `system.captured` rufen; `capture.text` dürfen Helfer und Hülle. Apps (Kamera, PDF)
bekommen `ocr.read` mit ihrer Oberfläche.

**Nur bei Bedarf** (`docs/architecture/adr-wecken-und-ruhe.md`): `ocrd` läuft nicht dauernd. Ein Aufruf von `ocr` weckt es
(der Vermittler behält den Aufruf, bis der Dienst da ist – die erste Lesung dauert so lange länger), nach 2 min Ruhe
geht es selbst; Wecken steht im Journal des Dienstverwalters.

Hinweis: `busd` ist mit dem neuen Dienst in 32 Gruppen – die Grenze des Kerns. Der nächste eigene Dienstbenutzer braucht
eine höhere Grenze oder teilt sich einen Prozess.

## Modelle (im Repo unter `ocr/`)

PP-OCRv5 „mobile“ (PaddleOCR), als ONNX aus `GreatV/oar-ocr` v0.3.0; Herkunft und Lizenzhinweis in `ocr/README.md`.
`tools/vm/make-vmware.sh` kopiert sie nach `/usr/lib/ultar/ocr/` (und jetzt auch die Themenpakete nach
`/usr/share/ultar/themes`, die im VMware-Abbild bisher fehlten).

## Geprüft

`tools/ocr-e2e/tests/models.rs` (läuft nur mit `ULTAR_OCR_MODELS=<Ordner>`): eine Seite, mit dem Textsatz des Systems gezeichnet, hell
und dunkel, 1800×600, fünf Zeilen (Englisch, Deutsch mit Umlauten/ß/€, Arabisch, Arabisch mit Zahl). Ergebnis: alle
Zeilen gefunden; vier von fünf je Seite zeichengenau oder mit einem falschen Zeichen (dunkel: „Os“ statt „OS“); die
gemischte Zeile „الإصدار 2.0 متوفر الآن“ hat die Wörter richtig, die Zahl wird zu „٢“ – Schwäche des kleinen Modells.
Zeit je Seite rund 1,3 s auf einem Kern des Bau-Rechners (Laden 0,1 s).

Nicht geprüft: Fotos von Papier, Handschrift, schräger Text, Tabellen, große Seiten, Geräte (Beelink, Handy).

## Fehlt bis „Text scannen“ wie bei Windows

1. Oberfläche: im Bildschirmfoto-Werkzeug und im Scanner der Kamera „Text scannen“ – Zeilen markierbar, „Gesamten Text
   kopieren“, „Als Tabelle kopieren“, „Schwärzen“; Markieren von Text auf dem Bildschirm wie bei Android (Taste lang
   drücken) als Geste der Hülle.
2. `ocr.read` für Apps (Kamera, PDF, Dateien) mit Bus-Regel je App.
3. PDF aus dem Scanner mit unsichtbarer Textschicht (durchsuchbar).
4. Güte: gedrehte/schräge Zeilen, Ziffern in arabischen Zeilen, wahlweise das größere Lesemodell; Tempo am Gerät messen
   (Beelink, Handy), ggf. kleinere Eingabe für den Bildschirm.
5. Am Gerät: Dienst startet, Speicherbedarf (Grenze 768 MB gesetzt, ungemessen), Helfer liest den Bildschirm.
