# ober – Gerätelauf G1 (25.12.2026, etwa 05:30–07:00 UTC)

Ein Skript für alle sechs Nummern: `/home/claude/prod/w4/stand/geraet-ober.sh` (im Zweig: tools/geraet-oberflaeche/geraet-ober.sh). Es legt
vorher eine Probeseite (nur 127.0.0.1:8096) und Dateien hin, schaut nebenher zu und urteilt am Ende. Dazwischen liegen rund 10 Minuten Klicks.
Geprobt am 25.12. im Container mit nachgebautem Baum, nur mit busybox: ohne Klicks 18 FEHLER, mit allen Schritten „ALLES OK“.
„pruefer“ = Kontoname der angemeldeten Person, unten einsetzen. Reihenfolge einhalten. Kennwörter unten sind nur Probewerte.

## 0 Vorbereiten
Vorbereiten: angemeldet; Skript nach /data/ultar/entwickler-heim
Handgriff:   als root: sh /data/ultar/entwickler-heim/geraet-ober.sh vorher pruefer
Erwartet:    OBER vorher: ALLES OK

## 2.10b Fragen der Seite, Dateien, Rechtsklick, Zeilen beim Einfügen, Schriften
Handgriff:   Browser öffnen, Strg+L, `127.0.0.1:8096`, Eingabe. Dann auf der Seite von oben nach unten, Zeile 6 zuletzt:
             1 Auswahl anklicken, „Birne“ · 2 „Fragen“: OK, OK, `hallo`, OK · 3 Dateiknopf: Dokumente › probe-eins.txt, dann „Weitere Datei“,
             probe-zwei.txt, „Fertig“ · 4 Rechtsklick auf „Link“ › „Linkadresse kopieren“, ins Feld daneben, Strg+V · 5 Rechtsklick aufs Bild ›
             „Bild speichern unter …“ › Downloads, sichern · 7 oberes Feld: Strg+A, Strg+C; unteres Feld: Strg+V · 8 Feld: Strg+V ·
             6 Feld: Strg+A, Rechtsklick › „Ausschneiden“ (bleibt für 11.1 in der Zwischenablage)
Erwartet:    Überschrift und Tab „Probe fertig: 8 von 8“ (Bildschirmfoto; Zeile 9 zeigt Chinesisch, Japanisch, Koreanisch, Thai und Arabisch
             ohne Kästchen, sie prüft sich selbst); das Bild prüft das Skript

## 11.1 Änderung von außen
Handgriff:   Dateien › Dokumente › ober-text.txt doppelklicken, im Editor Strg+V („Ausschnitt 6“ steht da) → als root:
             sh …/geraet-ober.sh aussen pruefer → im Editor Strg+S → „Als Kopie speichern“ › Dokumente, sichern.
             Dann ober-fest.txt öffnen, `x` tippen, Strg+S → er fragt nach einem neuen Namen → Abbrechen, Fenster schließen, verwerfen
Erwartet:    Frage „„ober-text.txt“ wurde inzwischen geändert“ (Foto); danach beide Fassungen da, ober-fest.txt unverändert (prüft das Skript)

## 11.8 Lesezeichen, Verlauf, Kennwörter
Handgriff:   a) Browser, Probeseite vorn: F10 › „Diese Seite als Lesezeichen speichern“; F10 › „Lesezeichen verwalten …“; an der Zeile ⋯ ›
                „Umbenennen …“ › `Meine Probe` › „Sichern“; 5 s warten; ⋯ › „Lesezeichen entfernen“
             b) dieselbe Seite „Bibliothek“ › Verlauf: Zeitraum „Letzte Stunde“ › „Löschen“
             c) Strg+L `https://example.com`; F10 › „Kennwörter“ › „Neuen Tresor anlegen …“ › zweimal `Probe-Tresor-2026` › „Anlegen“ › „Anmeldung
                für diese Seite sichern …“ › Benutzername `probe` › „Kennwort erzeugen“ › „Sichern“ (Foto) › „Sperren“, wieder entsperren (Foto)
Erwartet:    „Die Anmeldung ist im Tresor.“; nach dem Entsperren steht „probe“ für example.com da; Datei und Reihenfolge prüft das Skript

## 7.6a Entwicklerzugang: Schlüsselliste
Handgriff:   ober-schluessel.txt im Editor öffnen, Strg+A, Strg+C; Einstellungen › Freigaben › Entwicklerzugang „Schlüssel verwalten“ ›
             „Schlüssel erlauben…“ › Strg+V › „Erlauben“ › Kennwort im Systemdialog → Zeile „ober-probe“ mit Fingerabdruck (Foto) → 5 s warten →
             daran „Entfernen“ › Systemdialog
Erwartet:    „Der Schlüssel ist erlaubt.“, dann „Der Schlüssel ist entfernt.“; das Skript sieht beides in authorized_keys. Die laufende
             Fernsitzung bleibt offen (andere Schlüssel werden nicht angefasst)

## 7.10a „Immer“ für die Kamera zurücknehmen (geht ohne Kamera)
Handgriff:   Kamera öffnen › Systemdialog „Immer“ (kommt er nicht, war sie schon erlaubt) → 5 s → Einstellungen › Apps › Kamera, Schalter „Kamera
             verwenden“ aus → Kamera schließen, wieder öffnen → „Nicht erlauben“
Erwartet:    beim zweiten Öffnen fragt der Systemdialog wieder (Foto); das Skript sieht die Zeile „camera“ kommen und gehen

## 1.9 Leiste, große Schrift, hoher Kontrast, Bildschirmleser
Handgriff:   a) Startmenü › Alle Apps › Rechtsklick auf „Rechner“ › „Zur Leiste hinzufügen“ (Foto)
             b) als root: usettings set accessibility.large_text true; usettings set accessibility.high_contrast true → Foto von Schreibtisch und
                Einstellungen; dann beide mit `usettings reset …` zurück
             c) als root: usettings set accessibility.screen_reader true; sleep 3; ulog query --service reader | tail -3; usettings reset
                accessibility.screen_reader
             d) nach dem nächsten Neustart im Lauf (egal wofür): Foto der Leiste
Erwartet:    a, d) „Rechner“ steht in der Leiste, auch nach dem Neustart · b) Schrift größer, Ränder und Text deutlich kräftiger · c) Zeile
             „reader.switched“ mit on=true (zu hören ist noch nichts: die Sprachausgabe gehört zu 1.5)

## Ende
Handgriff:   als root: sh …/geraet-ober.sh nachher pruefer      (Ausgabe bitte ganz aufheben)
             danach:   sh …/geraet-ober.sh weg pruefer          (Lesezeichen, Tresor und Leiste der Person bleiben, wie sie sind)
Erwartet:    OBER nachher: ALLES OK; sonst nennt jede Zeile FEHLER ihre Nummer – ein nicht gemachter Schritt heißt „nicht gemacht“ oder „kam nicht“
