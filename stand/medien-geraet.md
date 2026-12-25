# Gerätelauf medien (25.12.2026): 9.7a, 9.12, 11.4, 11.20

Alles liegt in `/home/claude/prod/w4/stand/medien-geraet/`: `geraet-medien.sh`, der Ordner `proben` (Bild, Film, Text, docx, xlsx) und
`ersatzdrucker.py` (nicht aufs Gerät, sondern auf den anderen Rechner). Kleinster Weg:

    tar czf medien-geraet.tgz -C /home/claude/prod/w4/stand medien-geraet      # → /data/ultar/entwickler-heim
    cd /data/ultar/entwickler-heim && tar xzf medien-geraet.tgz && sh medien-geraet/geraet-medien.sh vor     # letzte Zeile „bereit“
    G="sh /data/ultar/entwickler-heim/medien-geraet/geraet-medien.sh"          # als root, „Pruefer“ ist angemeldet

`$G auf …` öffnet die Prüfdatei in der App (`ulaunch start <app> <adresse>`, ab Commit 74ad8d11d; sagt ein älteres Abbild „Ungültige Angaben“,
die Datei in „Dateien“ doppelt anklicken: Bilder › Ultar-Textprobe.png, Videos › Ultar-Filmprobe.mp4, Dokumente › der Rest). Nach jedem Öffnen
**einmal ins Fenster klicken**, sonst geht die Tastatur ins alte. Am Ende liest `$G nach` alles ab, je Nummer eine Zeile; `$G weg` räumt auf.

## 9.7a Text im Bild lesen, Film mit Ton
Vorbereiten: `$G vor` (oben)
Handgriff:   `$G auf text`, ins Bild klicken, Taste `T`, bis 20 s warten, Bildschirmfoto; `$G auf film`, 13 s laufen lassen, Bildschirmfoto bei etwa 5 s.
Erwartet:    unter der Leiste „Erkannte Textzeilen: 4 …“ und Rahmen um die vier Zeilen („Rechnung Nr. 4711“ …); der Film zählt sichtbar hoch.
             `$G nach`: „OK 9.7a Text im Bild gelesen: 4 Zeilen“, „OK 9.7a Film bis zum Ende: 12 s, … Bilder, 12 s Ton vom Tondienst angenommen“.
             Die zwei Protokollzeilen schreiben Bilder und Medien erst ab dem nächsten Commit von medien; mit einem älteren Abbild zählt das Foto.
             Ob der Ton zu hören ist, weiß nur ein Ohr oder das USB-Mikrofon (je Sekunde ein anderer Ton, 330–660 Hz).

## 9.12 Bilder: Zuschneiden, Speichern, Hintergrund, Diaschau (nur wenn 7b836ea88 oder neuer im Zug ist)
Vorbereiten: `$G vor`
Handgriff:   1. `$G auf text`, ins Bild klicken, Taste `C`, die untere rechte Ecke des Rahmens zur Bildmitte ziehen, `Eingabe`; `Strg+S`, im Dialog den
             vorgeschlagenen Namen lassen, „Speichern“. 2. „Mehr“ › „Als Hintergrund“, Fenster klein machen, Bildschirmfoto. 3. Taste `F5`, 12 s warten,
             Bildschirmfoto, `Esc`. Zurück: Einstellungen › Aussehen › „Art des Hintergrunds“ › „Bild des Systems“.
Erwartet:    Schreibtisch zeigt das zugeschnittene Bild, Namen der Symbole bleiben lesbar; Diaschau im ganzen Bildschirm (ab zwei Bildern im Ordner).
             `$G nach`: „OK 9.12 Zuschnitt als neue Datei: Ultar-Textprobe (bearbeitet).png …, das Original bleibt 1200x800“, „OK 9.12 eigenes Bild als Hintergrund“.

## 11.4 Ultar Office: öffnen, ändern, speichern; Ablehnung
Vorbereiten: `$G vor`
Handgriff:   1. `$G auf word`, in den Text klicken, `Strg+Ende`, `Ultar war hier` tippen, `Strg+S`. 2. `$G auf excel`, Zelle B2 (700) anklicken, `4711`,
             `Eingabe`, `Strg+S`. 3. `$G auf ablehnen`, Bildschirmfoto der Mitteilung.
Erwartet:    B4 rechnet auf 4796 um. Mitteilung „Ultar Office kann diese Datei nicht öffnen“. `$G nach`: „OK 11.4 Word-Datei geändert und gespeichert“,
             „OK 11.4 Excel-Datei geändert und gespeichert“, „OK 11.4 Ablehnung gemeldet“. (Öffnen von docx, xlsx, pptx und eine Änderung hat die
             Hauptsitzung am 24.12. schon gesehen; neu sind hier Speichern und Ablehnung.)

## 11.20 Drucken auf den Ersatzdrucker
Ja, das geht: `ersatzdrucker.py` ist ein IPP-Everywhere-Drucker als Programm (nur Python 3; mit openssl auch verschlüsselt), meldet sich im Netz, legt
jeden Auftrag ab und beschreibt ihn in einer Zeile. Er ersetzt keinen echten Drucker, belegt aber Dienst, Netz, Suche, Verschlüsselung und Dialog.
Vorbereiten: auf einem Rechner im selben Netz (server1 oder PC mit Python): `python3 ersatzdrucker.py --ordner druck --auftraege 2`
             → „ERSATZDRUCKER: bereit, Adresse <IP>:8631 (offen und verschlüsselt) …“. Eingehend TCP 8631 und UDP 5353 müssen offen sein.
Handgriff:   `$G auf drucken` (Texteditor), ins Fenster klicken, `Strg+P`. Ohne Drucker sucht der Dialog von selbst: „Ersatzdrucker Ultar“ › „Hinzufügen“
             (kommt er nicht: Adresse `<IP>:8631` eintippen), Systemdialog „Hinzufügen“. Dann Exemplare 2, Seiten „Auswahl“ `1-2`, Beidseitig „An der
             langen Kante wenden“, Farbe „Schwarzweiß“, „Drucken“, Systemdialog „Drucken“. Zweiter Auftrag: `$G auf text`, `Strg+P`, „Drucken“, „Drucken“.
Erwartet:    beim Drucker: „ERSATZDRUCKER: von <G1> gesucht (_ipps)“ und „ERSATZDRUCKER: Auftrag 1 OK – „Ultar-Druckprobe.txt“, application/pdf, … Byte;
             verschlüsselt, 2 Exemplare, Seiten 1-2, two-sided-long-edge, monochrome, iso_a4_210x297mm → …“, danach „Auftrag 2 OK …“ und „ENDE, 2 Aufträge,
             0 FEHLER“; die PDFs im Ordner zeigen Text und Bild. `$G nach`: „OK 11.20 Drucker verschlüsselt eingerichtet“.
Wenn Zeit ist: `python3 ersatzdrucker.py --ordner druck --anderer-schluessel --auftraege 1`, noch einmal drucken → Systemdialog „… weist sich anders
             aus als bisher“; „Abbrechen“ → beim Drucker kommt nichts an, im Editor „Nicht gedruckt: Der Drucker weist sich anders aus als bisher“.

## Alles auf einmal
Letzte Zeile von `$G nach`: „GERAET-MEDIEN: ALLES OK“ belegt 9.7a, 9.12, 11.4 und (mit den Zeilen des Ersatzdruckers) 11.20. „FEHLT“ heißt: dieser Handgriff fehlt noch.
