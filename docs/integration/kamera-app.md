# Kamera-App (`apps/ultar-camera`)

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Gerät (02.12.2026, server3 mit Logitech C920: Kern-Knoten und Start der App; die Oberfläche am Bildschirm hat noch niemand angesehen)

## Zweck

Die Kamera-App des Systems (App-Kennung `camera`): Livebild, Foto, Dokument scannen und als PDF speichern, Video
aufnehmen, QR-Code lesen. Sie liest die Kamera selbst über einen Knoten des Kerns und schreibt nur in die Orte Bilder,
Videos und Dokumente.

## Aufbau

* `source` – Kamera-Knoten lesen (ein JPEG je Lesen, ohne Warten); `system/core/ultar-mjpeg` setzt die
  Huffman-Tabellen ein, die USB-Kameras weglassen (gemeinsam mit dem Anrufdienst).
* `scan::detect` – Blatt finden: Bild verkleinern, Schwelle nach Otsu, größte helle zusammenhängende Fläche, deren vier
  Ecken. `scan::warp` – projektive Entzerrung (8 Unbekannte aus den vier Eckpaaren), bilinear. `scan::enhance` –
  Tonwerte strecken bzw. Schwarzweiß gegen den örtlichen Mittelwert (Schatten werden nicht schwarz).
* `pdf` – kleiner eigener PDF-Schreiber (je Seite ein JPEG, `DCTDecode`). `store` – Ordner, Namen, vollständiges Schreiben.
* `corners` – Ecken des Umrisses von Hand ziehen. `code` – QR-Code lesen (`rqrr` 0.11, reines Rust, MIT/Apache-2.0, nur
  in dieser App). `video` – AVI-Schreiber (Motion-JPEG). `frame` – Bild ins Fenster einpassen. `app`, `app_work` – Fenster
  und Arbeit im Hintergrund.
* In `tools/release/apps.list` (`ultar-camera`, Profil `system`); Manifest `apps/ultar-camera/ultar-app.toml`.

### Kern

* Knoten `/dev/ultar/kamera-voll` (`kernel/ultar-kern/src/svcdev/kamera.rs`): dieselbe Kamera mit dem vollen Bild (genau 1280×720, sonst das größte kleinere);
  `/dev/ultar/kamera` bleibt bei 320×240 für Anrufe. Beide teilen sich den einen Öffner. Der Starter nennt der App den
  vollen Knoten, wo es ihn gibt.

### Rechte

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

Für Android-Apps gibt es `ultar-camerad` (`docs/integration/ultar-foreign.md`, Abschnitt Camera). Diese App liest
weiter selbst. Regel zum einen Öffner: wer zuerst kommt, hat die Kamera – sieht eine Android-App zu, meldet diese App
„belegt“; hält diese App die Kamera, bekommt die Android-App „belegt“. Niemand wird unterbrochen.

## Verhalten und Grenzen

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

Bekannte Grenzen:

* Das Blatt muss heller sein als der Untergrund und ganz im Bild liegen; sonst wird das ganze Bild zur Seite (die Ecken
  lassen sich dann von Hand ziehen).
* Nur die erste Kamera, Auflösung wie der Kern sie einstellt; kein Wechsel der Kamera, kein Zoom, kein Selbstauslöser.
* Video ohne Ton: die App hat noch keinen Weg zum Mikrofon (Tondienst: Aufnahme-Strom für die App, Recht „Mikrofon“).
  Motion-JPEG ist groß (grob 1 MB je Sekunde bei 720p). Ob die Medien-App (`ultar-media`) diese AVI-Dateien abspielt:
  ungeprüft (ihr Spieler dekodiert Video nur als H.264 in MP4).
* QR-Code: nur kopieren – „Öffnen“ einer Adresse und WLAN-Codes („mit diesem Netz verbinden“) fehlen; nur QR, keine
  Strichcodes.
* Keine Texterkennung in dieser App. Die Texterkennung ist ein Baustein des Systems (`ultar-ocrd` hinter dem Bus,
  `docs/integration/texterkennung.md`); der Bildbetrachter nutzt sie (`ocr.read`), die Kamera-App nicht.
* Dateinamen in Weltzeit (UTC), nicht in der Zeitzone des Geräts.
* Handy-Layout nicht eigens entworfen (die Leisten sind dieselben).

## Prüfung

* `cargo test -p ultar-camera`: 28 `#[test]`-Funktionen an 4eee87dd (21 in den Modulen, 7 in `tests/window.rs`), mit
  einer nachgestellten Kamera. Wo zuletzt gelaufen: nicht festgehalten.
* Gerät (server3, Logitech C920, 02.12.2026): der Kern liefert über `/dev/ultar/kamera-voll` 1280×720 mit 14,5 Bildern
  je Sekunde ohne verlorenes Bild, ein gespeichertes Bild ist scharf; die App startet, verbindet sich mit dem Compositor
  und hält den Strom (23 MB Speicher). Je zweimal hintereinander klein und voll geöffnet, jedes Mal 114–116 Bilder in 8 s.
* Nicht gelaufen: die Oberfläche am Bildschirm (Livebild, Knöpfe, Scan, Video, QR am Gerät). Prüfschritte dafür:

1. App erscheint im Startmenü und startet in ihrer Zelle; Knoten ist dort lesbar (Starter gibt `camera` weiter).
2. Livebild der Logitech C920 flüssig; Foto landet unter Bilder › Kamera und öffnet sich in Dateien.
3. Dokument: Blatt auf dunklem Tisch wird umrandet, Seite gerade und lesbar, PDF öffnet sich im PDF-Leser.
4. Ecke ziehen mit Maus und Finger; Video 1 Minute aufnehmen, Datei am PC abspielen (Länge = Aufnahmezeit); QR-Code vom
   Handy-Bildschirm lesen und in den Editor einfügen.
5. Während eines Videoanrufs: „Die Kamera ist belegt“; nach dem Auflegen „Erneut versuchen“.

## Offen

* siehe OFFEN-PLAN 1.2b – Kamera-App am Gerät ansehen (Prüfschritte oben).
* siehe OFFEN-PLAN 4.1c – Ton im Kamera-Video.
* siehe OFFEN-PLAN 7.10 – Kameradienst statt Kernrecht `camera` der Kamera-App.
* siehe OFFEN-PLAN 9.11 – Kamera-App: Reste.

## Verlauf

* 02.12.2026: voller Knoten `kamera-voll` neben `kamera` (320×240 für Anrufe). Behoben: nach dem ersten Schließen
  lieferte die Kamera kein Bild mehr – die Steuerübertragung nahm ein ausstehendes Ereignis des gerade beendeten
  isochronen Endpunkts als ihre Antwort; jetzt zählen nur Ereignisse des Steuerendpunkts.
* Texterkennung: entschieden als eigener Dienst des Systems (`ultar-ocrd`), nicht als Funktion dieser App.
