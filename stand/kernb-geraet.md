# kernb – Geräteschritte (Stand 25.12., 03:35 UTC)

Vorher kopieren (ein Ordner für alles): das Bündel `kernb-geraet.tar` nach /data/ultar/entwickler-heim, dann als root
`mkdir -p /data/geraet-kernb && tar -xf /data/ultar/entwickler-heim/kernb-geraet.tar -C /data/geraet-kernb`.
Inhalt: geraet-platte.sh, geraet-dienste.sh, geraet-stick.sh und die statischen Programme fdtest, grossdatei, messtest, dauerlast,
schreibtempo, wechseltest, formatieren. Fundort am Ende dieser Datei (im Gerätepaket liegen geraet-platte.sh, geraet-dienste.sh und
die ersten fünf Programme ohnehin unter /boot/efi/ultar/geraet; es fehlen dort nur geraet-stick.sh, wechseltest und formatieren).
Alle drei Skripte: als root, ohne Handgriff, jede Zeile „OK“, letzte Zeile „… ALLES OK“; sonst bitte die ganze Ausgabe an mich.

## 3.9 und 7.35 a, b, d, f, dazu 11.22 b (Zählung) – Platte, Dateien, Dauerlast
Vorbereiten: das Bündel; auf /data müssen 700 MB frei sein (wird am Ende gelöscht).
Handgriff:   sh /data/geraet-kernb/geraet-platte.sh /data/geraet-kernb 30     (rund 33 Minuten; ohne „30“ 3 Minuten, dann fehlt 7.35 f)
Erwartet:    GERAET-PLATTE: ALLES OK; davon die Zeilen „7.35 b Flushes je neuer Datei: N (hoechstens 2)“ und „7.35 d, f Dauerlast 30 min“

## 3.6 Dienste in Ruhe
Vorbereiten: Gerät mindestens 5 Minuten an, niemand tippt, keine App offen; nicht zwischen 02:00 und 05:00 UTC (dann arbeitet der Updatedienst)
Handgriff:   sh /data/geraet-kernb/geraet-dienste.sh     (4 Minuten)
Erwartet:    GERAET-DIENSTE: ALLES OK; die Zeile „Speicher aller Dienste und der Oberflaeche: … MB“ bitte abschreiben (Messung vom 02.12.: allein
             die sieben Dauerläufer 27,1 MB)

## 9.9d und 9.10d Stick formatieren, wieder einhängen, abziehen
Vorbereiten: am Ende des Laufs: `ls -d /media/*` nennt die Orte des Installationssticks; auf GENAU EINEN davon (am besten die große exFAT-Partition)
             `: > /media/<ort>/ultar-probestick`. Gelöscht wird nur diese Partition, die anderen bleiben.
Handgriff:   sh /data/geraet-kernb/geraet-stick.sh /data/geraet-kernb            (1 Minute)
             Wenn jemand am Gerät steht, mit einem Wort mehr: … /data/geraet-kernb ziehen  – das Skript sagt, wann der Stick abzuziehen ist
Erwartet:    GERAET-STICK: ALLES OK; je Dateisystem „9.9d fat32|exfat|ext4 schnell in N s, wieder eingehaengt, beschrieben“, mit „ziehen“ dazu
             „9.10d abgezogen: ausgehaengt, der Ort nimmt nichts mehr“
             Aus dem Fenster (9.9d, wenn Zeit ist): Datenträger › den Stick wählen › Formatieren › exFAT › Formatieren › Kennwort im Systemdialog;
             erwartet: der Stick steht danach leer unter „Dateien“

## 11.22 Aufgaben: Verlaufskurven
Vorbereiten: angemeldet
Handgriff:   ulaunch start org.ultar.tasks, Reiter „Leistung“, 60 s offen lassen, Bildschirmfoto; dann eine Zeile mit „Kerne“ anklicken, zweites Bild
Erwartet:    Kurven für Prozessor (16 Kerne einzeln), Speicher, Platten (Lesen/Schreiben) und Netz füllen sich von rechts; unter „Programme“ bewegt
             sich keine Zeile, solange der Zeiger darauf steht

## 3.25 Ferntest schreibt sein Protokoll
Vorbereiten: auf dem G1 unter Ubuntu; der Selbsttest-Kern liegt nach meinem Lauf in /root/wk-prod/w4a/kernb/out/remote-test (Kern und bin/). Wegen
             Secure Boot zuerst mit dem Prüfschlüssel signieren (sbsign … --output out/remote-test/kern-signiert.efi)
Handgriff:   cd /root/wk-prod/w4a/kernb
             SIGNED=1 bash tools/kern-test/remote-boot.sh prepare out/remote-test/kern-signiert.efi out/remote-test/bin
             bash tools/kern-test/remote-boot.sh go                 (startet einmal in den Selbsttest, höchstens 15 Minuten, dann Ubuntu)
             bash tools/kern-test/remote-boot.sh collect | tee log-ferntest.txt | python3 -I tools/kern-test/ferntest_lesen.py -
Erwartet:    FERNTEST-PROTOKOLL: ALLES OK (sonst sagt die letzte Zeile, in welchem Schritt er stand – auch das schließt „schreibt kein Protokoll“)

## Fundort des Bündels
PC: C:\Users\anask\Documents\ultar-fern\kernb-geraet.tar (6 369 280 Bytes, sha256 c90bfd80…4ce055ae19d), dasselbe auf dem G1 unter Ubuntu:
/root/wk-prod/w4a/log/kernb-geraet.tar. Gebaut aus 4999dfe5b. `fdtest` darin prüft nur, was der Kern im Paket (91c1bbad3 oder neuer) kann.
