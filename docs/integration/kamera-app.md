# Kamera-App (`apps/ultar-camera`)

Stand 02.12.2026 · gebaut und mit einer nachgestellten Kamera geprüft. **Am Gerät (server3, Logitech C920) belegt:** der
Kern liefert über den neuen Knoten `/dev/ultar/kamera-voll` 1280×720 mit 14,5 Bildern je Sekunde ohne verlorenes Bild,
ein gespeichertes Bild ist scharf; die App startet, verbindet sich mit dem Compositor und hält den Strom (23 MB
Speicher). **Am Bildschirm noch von niemandem angesehen** (Livebild, Knöpfe, Scan, Video, QR am Gerät).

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

## Kern (02.12.)

* Neuer Knoten `/dev/ultar/kamera-voll`: dieselbe Kamera mit dem vollen Bild (genau 1280×720, sonst das größte kleinere);
  `/dev/ultar/kamera` bleibt bei 320×240 für Anrufe. Beide teilen sich den einen Öffner. Der Starter nennt der App den
  vollen Knoten, wo es ihn gibt.
* Behoben: **Nach dem ersten Schließen lieferte die Kamera kein Bild mehr.** Die Steuerübertragung nahm ein noch
  ausstehendes Ereignis des gerade beendeten isochronen Endpunkts als ihre Antwort; die Aushandlung las dann ihre eigene
  Anfrage zurück (Nutzlast 0). Jetzt zählen nur Ereignisse des Steuerendpunkts. Am Gerät: je zweimal hintereinander
  klein und voll geöffnet, jedes Mal 114–116 Bilder in 8 s.

## Rechte

Die Kamera hat einen einzigen Zugang: den Kameradienst `ultar-camerad`, der als Einziger das Kernrecht `camera` hält.
Das Manifest erklärt `kernel = ["camera"]`; der Starter behält das Recht aber nie für die Zelle, sondern bindet das
Verzeichnis des Dienst-Sockets (`apps_camera`, `/run/ultar/camera/app.system`) nach `/.ultar-camera` und nennt den
Socket in `ULTAR_CAMERA`. Die App weckt den Dienst (`camera.prepare`, Bus) und liest die vollen Bilder über
`ultar-camstream` (ein Lesefaden behält das neueste Bild, keine weitere Kopie). Der Dienst entscheidet zentral (Profil
`app.system`, Benutzerkennung laut Kern) und meldet `sensor.camera` – der grüne Punkt erscheint automatisch.
Videoanrufe (`ultar-calld`, `--allow-service 829:phone`) und Android-Apps gehen denselben Weg. Eine Größe zur Zeit:
liest jemand das kleine Bild (Anruf), meldet die App „belegt“.
Dateien: `media:pictures:rw`, `documents:rw`. Kein Netz; Bus nur `camera.prepare`.

Durchsatz (Messung auf dem Bauserver, `cargo test -p ultar-camerad --test throughput -- --nocapture`): siehe
Abschlussbericht des Zweigs `ui-umbau/sicher2`.

Seit 02.12. gibt es `ultar-camerad` für Android-Apps (`docs/integration/ultar-foreign.md` § Camera). Diese App liest
weiter selbst. Regel zum einen Öffner: wer zuerst kommt, hat die Kamera – sieht eine Android-App zu, meldet diese App
„belegt“; hält diese App die Kamera, bekommt die Android-App „belegt“. Niemand wird unterbrochen.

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
