# Texterkennung (`system/services/ultar-ocr`)

Stand 02.12.2026 · **Kern der Erkennung gebaut und mit den echten Modellen geprüft; Dienst und Oberfläche fehlen noch.**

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

## Modelle (nicht im Repo)

PP-OCRv5 „mobile“ von PaddleOCR (Apache-2.0), als ONNX aus den Release-Dateien von `GreatV/oar-ocr` v0.3.0 (GitHub):

| Datei im Abbild (`/usr/lib/ultar/ocr/`) | Quelle | Größe |
|---|---|---|
| `find.onnx` | `pp-ocrv5_mobile_det.onnx` | 4,8 MB |
| `read-ar.onnx`, `read-ar.txt` | `arabic_pp-ocrv5_mobile_rec.onnx`, `ppocrv5_arabic_dict.txt` | 8,0 MB |
| `read-la.onnx`, `read-la.txt` (freiwillig) | `latin_pp-ocrv5_mobile_rec.onnx`, `ppocrv5_latin_dict.txt` | 8,1 MB |

Beim Laden werden die im Modell eingetragenen Zwischengrößen übergangen (sie gelten nur für dessen freie Eingabegröße).

## Geprüft

`tools/ocr-e2e/tests/models.rs` (läuft nur mit `ULTAR_OCR_MODELS=<Ordner>`): eine Seite, mit dem Textsatz des Systems gezeichnet, hell
und dunkel, 1800×600, fünf Zeilen (Englisch, Deutsch mit Umlauten/ß/€, Arabisch, Arabisch mit Zahl). Ergebnis: alle
Zeilen gefunden; vier von fünf je Seite zeichengenau oder mit einem falschen Zeichen (dunkel: „Os“ statt „OS“); die
gemischte Zeile „الإصدار 2.0 متوفر الآن“ hat die Wörter richtig, die Zahl wird zu „٢“ – Schwäche des kleinen Modells.
Zeit je Seite rund 1,3 s auf einem Kern des Bau-Rechners (Laden 0,1 s).

Nicht geprüft: Fotos von Papier, Handschrift, schräger Text, Tabellen, große Seiten, Geräte (Beelink, Handy).

## Fehlt bis „Text scannen“ wie bei Windows

1. Dienst `ultar-ocrd` hinter dem Bus (`ocr.read`: Bild als JPEG/PNG bis 1 MB, Antwort Zeilen mit Ort), eigener Benutzer,
   keine Rechte außer Lesen der Modelle; Modelle ins Abbild.
2. Oberfläche: im Bildschirmfoto-Werkzeug und im Scanner der Kamera „Text scannen“ – Zeilen markierbar, „Gesamten Text
   kopieren“, „Als Tabelle kopieren“ (Zeilen zu Spalten nach ihrem Ort), „Schwärzen“; Markieren von Text auf dem
   Bildschirm wie bei Android (Taste lang drücken) über den Helfer.
3. PDF aus dem Scanner mit unsichtbarer Textschicht (durchsuchbar).
4. Güte: gedrehte/schräge Zeilen (gedrehte Rechtecke statt aufrechter), größeres Lesemodell als Wahl, Ziffern in
   arabischen Zeilen.
