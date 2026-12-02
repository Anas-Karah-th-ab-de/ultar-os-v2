# Kamera-App (`apps/ultar-camera`)

Stand 02.12.2026 · gebaut und mit einer nachgestellten Kamera geprüft, **an keinem Gerät gelaufen**.

## Was sie kann

| Bereich | Stand |
|---|---|
| Livebild | Bild der Kamera im Fenster, eingepasst; etwa 30 Bilder je Sekunde abgefragt, aufgestaute Bilder werden übersprungen |
| Foto | „Foto aufnehmen“ (auch Leertaste/Eingabe) speichert das JPEG der Kamera unverändert nach Bilder › `Kamera/Foto_JJJJ-MM-TT_hh-mm-ss.jpg` |
| Dokument scannen | Blatt wird im Bild gesucht und umrandet; „Seite scannen“ entzerrt es zu einer geraden Seite, hellt das Papier auf (Farbe / Grau / Schwarzweiß) und legt die Seite ins Dokument; „Als PDF speichern“ schreibt alle Seiten nach Dokumente › `Scans/Scan_….pdf` (A4, hoch oder quer je Seite); „Seiten verwerfen“ |
| Ecken von Hand | Im Reiter „Dokument“ lässt sich jede Ecke des Umrisses mit dem Zeiger greifen und ziehen (auch wenn kein Blatt gefunden wurde: Umriss mit Rand als Ausgang); die Suche lässt den Umriss dann in Ruhe, „Blatt neu suchen“ gibt ihn zurück. Ein Umriss, der kein Blatt mehr wäre (gekreuzt, Seite zusammengefallen), wird nicht angenommen |
| Video | Reiter „Video“: „Aufnahme starten/Stopp“ (auch Leertaste/Eingabe) schreibt die JPEG-Bilder der Kamera unverändert in eine AVI-Datei (Motion-JPEG) nach Videos › `Kamera/Video_….avi`; laufende Sekunden in der Zeile; Reiterwechsel und Schließen beenden die Aufnahme sauber; Ende von selbst bei 3 GiB. **Ohne Ton** |
| QR-Code | Reiter „QR-Code“: Code im Bild wird gelesen (`rqrr`), umrandet, sein Text angezeigt; „Text kopieren“ legt ihn in die Zwischenablage |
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
* Video ohne Ton: die App hat noch keinen Weg zum Mikrofon (Tondienst: Aufnahme-Strom für die App, Recht „Mikrofon“).
  Motion-JPEG ist groß (grob 1 MB je Sekunde bei 720p); ein Videoplayer im System fehlt.
* QR-Code: nur kopieren – „Öffnen“ einer Adresse und WLAN-Codes („mit diesem Netz verbinden“) fehlen; nur QR, keine
  Strichcodes.
* Keine Texterkennung (OCR) – eigener Baustein, siehe unten.
* Neue Abhängigkeit `rqrr` 0.11 (reines Rust, MIT/Apache-2.0), nur in dieser App.
* Dateinamen in Weltzeit (UTC), nicht in der Zeitzone des Geräts.
* Handy-Layout nicht eigens entworfen (die Leisten sind dieselben).

## Texterkennung (offen, Entscheidung nötig)

Gewünscht ist „Text scannen“ wie im Windows-Ausschneidewerkzeug (gesamten Text kopieren, als Tabelle kopieren, schwärzen)
bzw. Text auf dem Bildschirm markieren wie bei Android – also ein Baustein des Systems, den Kamera, Bildschirmfoto,
PDF-Leser und Helfer gemeinsam nutzen (`ultar-ocrd` hinter dem Bus), nicht eine Funktion dieser App. Arabisch ist
Pflicht. Wege: (A) Tesseract mit ara/eng/deu als abgeschottetes Fremdprogramm – schnell da, bei Fotos schwächer;
(B) eigene Erkennung mit ONNX-Modellen (Finden + Lesen, z. B. PP-OCR) über `tract`, das der Gesichtsdienst schon nutzt –
reines Rust, beste Aussicht auf Windows-Niveau, deutlich mehr Arbeit, Modelle (einige 10 MB) müssen ins Abbild.

## Am Gerät zu prüfen

1. App erscheint im Startmenü und startet in ihrer Zelle; Knoten ist dort lesbar (Starter gibt `camera` weiter).
2. Livebild der Logitech C920 flüssig; Foto landet unter Bilder › Kamera und öffnet sich in Dateien.
3. Dokument: Blatt auf dunklem Tisch wird umrandet, Seite gerade und lesbar, PDF öffnet sich im PDF-Leser.
4. Ecke ziehen mit Maus und Finger; Video 1 Minute aufnehmen, Datei am PC abspielen (Länge = Aufnahmezeit); QR-Code vom
   Handy-Bildschirm lesen und in den Editor einfügen.
5. Während eines Videoanrufs: „Die Kamera ist belegt“; nach dem Auflegen „Erneut versuchen“.
