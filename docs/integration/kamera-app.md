# Kamera-App (`apps/ultar-camera`)

Stand 02.12.2026 · gebaut und mit einer nachgestellten Kamera geprüft, **an keinem Gerät gelaufen**.

## Was sie kann

| Bereich | Stand |
|---|---|
| Livebild | Bild der Kamera im Fenster, eingepasst; etwa 30 Bilder je Sekunde abgefragt, aufgestaute Bilder werden übersprungen |
| Foto | „Foto aufnehmen“ (auch Leertaste/Eingabe) speichert das JPEG der Kamera unverändert nach Bilder › `Kamera/Foto_JJJJ-MM-TT_hh-mm-ss.jpg` |
| Dokument scannen | Blatt wird im Bild gesucht und umrandet; „Seite scannen“ entzerrt es zu einer geraden Seite, hellt das Papier auf (Farbe / Grau / Schwarzweiß) und legt die Seite ins Dokument; „Als PDF speichern“ schreibt alle Seiten nach Dokumente › `Scans/Scan_….pdf` (A4, hoch oder quer je Seite); „Seiten verwerfen“ |
| Ohne Bild | eigener Text für: keine Kamera, belegt (z. B. Videoanruf), nicht erlaubt, antwortet nicht – je mit „Erneut versuchen“ |
| Sprachen | ar, en, de |

## Aufbau

* `source` – Kamera-Knoten lesen (ein JPEG je Lesen, ohne Warten); `ultar-mjpeg` (neu, `system/core`) setzt die
  Huffman-Tabellen ein, die USB-Kameras weglassen (vorher nur im Anrufdienst, jetzt gemeinsam).
* `scan::detect` – Blatt finden: Bild verkleinern, Schwelle nach Otsu, größte helle zusammenhängende Fläche, deren vier
  Ecken. `scan::warp` – projektive Entzerrung (8 Unbekannte aus den vier Eckpaaren), bilinear. `scan::enhance` –
  Tonwerte strecken bzw. Schwarzweiß gegen den örtlichen Mittelwert (Schatten werden nicht schwarz).
* `pdf` – kleiner eigener PDF-Schreiber (je Seite ein JPEG, `DCTDecode`). `store` – Ordner, Namen, vollständiges Schreiben.

## Rechte

Die App liest die Kamera selbst: Manifest `kernel = ["camera"]`, Profil „System“ darf dieses Kernrecht behalten. Der
Starter hält `camera` nur, um es an die Zelle dieser App weiterzugeben (jede andere Zelle legt es ab), bindet den Knoten
in die Zelle und nennt ihn in `ULTAR_CAMERA`. Der Knoten hat einen Öffner: läuft ein Videoanruf, meldet die App „belegt“.
Dateien: `media:pictures:rw`, `documents:rw`. Kein Netz, kein Bus.

Das ist eine Zwischenlösung wie beim Ton: ein Kameradienst mit „Kamera läuft“-Anzeige und Nachfrage je App soll das
übernehmen; dann fällt das Kernrecht der App weg.

## Grenzen (bekannt)

* Das Blatt muss heller sein als der Untergrund und ganz im Bild liegen; sonst wird das ganze Bild zur Seite. Ecken von
  Hand nachziehen geht noch nicht.
* Nur die erste Kamera, Auflösung wie der Kern sie einstellt; kein Wechsel der Kamera, kein Zoom, kein Selbstauslöser.
* Keine Videoaufnahme (kein Ton in der App), kein QR-Code, keine Texterkennung (OCR).
* Dateinamen in Weltzeit (UTC), nicht in der Zeitzone des Geräts.
* Handy-Layout nicht eigens entworfen (die Leisten sind dieselben).

## Am Gerät zu prüfen

1. App erscheint im Startmenü und startet in ihrer Zelle; Knoten ist dort lesbar (Starter gibt `camera` weiter).
2. Livebild der Logitech C920 flüssig; Foto landet unter Bilder › Kamera und öffnet sich in Dateien.
3. Dokument: Blatt auf dunklem Tisch wird umrandet, Seite gerade und lesbar, PDF öffnet sich im PDF-Leser.
4. Während eines Videoanrufs: „Die Kamera ist belegt“; nach dem Auflegen „Erneut versuchen“.
