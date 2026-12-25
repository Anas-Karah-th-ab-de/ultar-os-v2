# Gerätelauf G1: Verbund und Store (Stand 25.12.2026, 04:00 UTC)

`G=/boot/efi/ultar/geraet`. Die Skripte und das Archiv `verbund-proben.tgz` legt `paket.sh`/`vorbereiten.py` dorthin (ab dem
Commit, den ich nenne). Alle laufen als root und räumen hinter sich auf. Reihenfolge: A ohne Handgriff, B und C am Schreibtisch.

## A. 6.1a 6.1b 6.1c 6.5a 6.5b 6.10 – ein Skript, kein Handgriff
Vorbereiten: nichts. Läuft auch in der Phase „geraet“ von selbst mit. Dauer rund 5 min; laufende Apps bleiben unberührt.
Handgriff:   `sh $G/geraet-verbund.sh $G`
Erwartet:    sieben Zeilen „OK …“ (starter-speichern, starter-uebergabe, verbund-dateien, verbund-dateien-ende, starter-aufgaben,
             verbund-starter, verbund-ablage), letzte Zeile `GERAET-VERBUND: ALLES OK`.
             Belegt: 6.1a/6.1b die zwei Zeilen „starter-…“ und „verbund-dateien…“ (auf der Datenplatte, mit Verweisen), 6.1c und 6.5b
             „verbund-starter“ (Programme des Abbilds), 6.5a „starter-aufgaben“ (11 Prüfungen nebeneinander), 6.10 „verbund-ablage“.
             Steht dort „FEHLER“, bitte die Zeilen darüber mitschicken.

## B. 6.3c und 6.10 am laufenden Schreibtisch (ein zweites Gerät spielt das Programm „Pruefhandy“ auf demselben Rechner)
Vorbereiten: Einstellungen › Verbund: Schalter einschalten. Dann `sh $G/geraet-gegenstelle.sh an $G` → „… sieht <Gerätename> OK“.
Handgriff:
1. Bild der Seite „Verbund“ (Karte „Weg über das Internet“): ohne Konto „Kein Konto“, mit Konto „Über Relais verbunden“ oder
   „Nicht verknüpft“ (der Kontoserver ist noch nicht ausgerollt). Unter „Geräte in der Nähe“ steht „Pruefhandy“.
2. „Gerät koppeln“ → sechs Ziffern ablesen → `sh $G/geraet-gegenstelle.sh koppeln 123456` → „gekoppelt … OK“; Bild.
3. „Pruefhandy“ öffnen, „Zwischenablage teilen“ einschalten. `sh $G/geraet-gegenstelle.sh ablage Hallo vom Handy`, dann im
   Texteditor Rechtsklick → „Einfügen von Pruefhandy“ mit Art, Größe und Alter; wählen → der Text steht da. Bilder vom Menü und danach.
   Zwei Minuten später heißt derselbe Eintrag wieder nur „Einfügen“ und fügt nichts vom Handy ein.
4. `sh $G/geraet-gegenstelle.sh datei` → der Systemdialog fragt (1 min), „Annehmen“ → „Gruss.txt“ in Downloads; Bild.
5. `sh $G/geraet-gegenstelle.sh abweisen`, 5 s warten: bei „Pruefhandy“ steht „Abgewiesen: die Kopplung wurde auf dem anderen Gerät
   entfernt oder seine Bescheinigung zurückgezogen …“ mit „Erneut koppeln“; Bild.
6. `sh $G/geraet-gegenstelle.sh aus`, dann „Pruefhandy“ › „Kopplung aufheben“.
Erwartet:    6.3c: Bilder aus 1 und 5. 6.10: Bilder aus 3 (Recht der Brücke über Benutzer 833 am echten Compositor). Nebenbei Dialog der
             Übergabe am echten Schreibtisch (6.1c, 6.12).

## C. 2.13, 2.14, 2.6a, 2.6b – Store
Vorbereiten: Eine kleine App aus dem Store ist eingebaut (`sh $G/geraet-store.sh apps`, Art app.standard) und beendet; `A=<Kennung>`.
Handgriff:
1. `sh $G/geraet-store.sh fassung $A` → „eingebaut X, aufgehoben 0.0.1 OK“. Store › App-Seite: Karte „Versionen“ zeigt „Version 0.0.1 · Auf
   diesem Gerät aufgehoben“ → „Zurück zu 0.0.1“ → „Zurückgehen“ → Systemdialog mit Kennwort. **2.13:** Karte zeigt 0.0.1 als „Installiert“, die
   App startet; Bild. (`sh $G/geraet-store.sh lage` zeigt nichts Aufgehobenes mehr.)
2. Store schließen. `sh $G/geraet-store.sh offen $A`, dann `usettings --socket /run/ultar/bus/system.sock set updates.notify false` und
   gleich wieder `… true` (der Hintergrunddienst sieht sofort nach, frühestens 90 s nach der Anmeldung). **2.14:** Mitteilung
   „App-Updates verfügbar: 1“ mit „Aktualisieren“, „Später“, „Anzeigen“ → „Aktualisieren“ → „Apps aktualisiert: 1“; Bilder.
   (Zwischen 02:00 und 05:00 Ortszeit aktualisiert der Dienst von selbst und meldet nur das.)
3. `sh $G/geraet-store.sh voll` (füllt /data bis auf 48 MiB, rund 600 MiB/s; bei großer Platte entsprechend lange). Store › eine andere App ›
   „Installieren“: noch vor dem Laden „Nicht genug Platz zum Installieren von …“ mit „Nötig … · Frei …“ und „Temporäre Dateien 200 MB“; Bild →
   „Platz freigeben und fortfahren“ → „… freigegeben“, die App wird eingebaut; Bild. **2.6a, 2.6b, 2.14.**
4. **Immer danach:** `sh $G/geraet-store.sh leer` → „leer OK“.
Erwartet:    die genannten Bilder; am Ende `sh $G/geraet-store.sh lage` ohne Füllung.

Nicht am G1 belegbar (Hardware): 6.1d, 6.2, 6.3d, 6.4, 6.7, 6.8 brauchen ein zweites echtes Gerät, 6.13 und 9.11 eine Kamera.
