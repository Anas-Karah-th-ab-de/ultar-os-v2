# Installation, Update und Wiederherstellung

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Anwender, Verwalter, Support

> **Vor der Installation Daten sichern.** Bei der Wahl „ganzer Datenträger“ wird die Zielplatte vollständig überschrieben.
> Bewahre den 48-stelligen Wiederherstellungsschlüssel getrennt vom Gerät auf. Ohne PIN oder Passphrase und ohne diesen Schlüssel
> sind die Daten nicht wiederherstellbar.

## Vorbereiten

1. Voraussetzungen in [HARDWARE.md](HARDWARE.md) prüfen.
2. Abbild von `https://ultar.code-craft.tech` laden.
3. Echtheit prüfen, bevor der Stick beschrieben wird:

   ```bash
   ssh-keygen -Y verify -f ultar-allowed-signers -I release@ultar.code-craft.tech \
     -n ultar-release -s <datei>.sig < <datei>
   ```

   Erwartet wird `Good "ultar-release" signature`. Den Fingerabdruck des Schlüssels auf einem zweiten Weg vergleichen, etwa per Telefon.
4. Abbild auf einen USB-Stick ab 8 GB schreiben, zum Beispiel mit Ultar Flash (`tools/ultar-flash`).

## Installieren

1. Vom Stick starten. „Ultar OS testen“ ändert nichts, „Ultar OS installieren“ führt weiter.
2. Sprache, Tastatur und Netz wählen; das Netz ist nicht nötig.
3. Treiberprüfung abwarten. Fehlt ein Treiber, geht es trotzdem weiter.
4. Komponenten wählen; sie lassen sich später im Store ändern. Liegt auf dem Stick ein Modellpaket für den Helfer, schlägt der Assistent die
   passende Größe vor (QEMU, 21.12.2026; am Gerät offen, OFFEN-PLAN 5.14c).
5. Datenträger wählen. Ist Ultar OS schon darauf, schlägt der Assistent die Reparatur vor ([Reparieren](#reparieren)).
6. Verschlüsselung einrichten: mit TPM eine PIN, sonst eine Passphrase. Wiederherstellungsschlüssel notieren.
7. Konto anlegen und Zusammenfassung prüfen. **Erst nach dieser Bestätigung wird geschrieben.**
8. Stick entfernen und neu starten. Kommt das Modell des Helfers vom Stick, ihn nach dem Start noch einmal anstecken: Es wird dann von
   selbst eingebaut (die letzte Seite der Installation erinnert daran).

## Nach der Installation

| Wunsch | Weg |
|---|---|
| Weitere Person | Einstellungen › Benutzer › „Benutzer hinzufügen“; ein Verwalter bestätigt. Jede Person hat eigene Dateien, App-Daten und Einstellungen |
| Person wechseln | Schnelleinstellungen › „Ein/Aus“ › „Benutzer wechseln“. Offene Apps werden beendet, vorher fragt das System |
| Eigene Dateien sichern | App „Datensicherung“ › Laufwerk wählen, Passphrase festlegen, Zeitplan einschalten. Gesichert werden die Dateien der Person, nicht App-Daten und Einstellungen. Die Passphrase aufbewahren: Nur mit ihr öffnet ein anderes Gerät die Sicherung |
| Stick mit Kennwort | App „Datenträger“ › Formatieren › „Mit Kennwort verschlüsseln“. Der Stick öffnet sich auch unter Linux, nicht unter Windows und macOS |

Einen Stick oder eine Platte zu löschen lässt sich nicht rückgängig machen. Platten ändert nur ein Verwalter; die Platte, von der Ultar OS
läuft, bietet die App nicht an.

## Aktualisieren

Einstellungen › Aktualisierungen, über das Netz oder vom Stick. Das Update landet im zweiten Systembereich, der laufende bleibt
unberührt. Startet die neue Fassung dreimal nicht, kehrt das Gerät von selbst zur vorigen zurück.

Ab Werk lädt und installiert das Gerät Updates auch von selbst, zwischen 02:00 und 05:00 Uhr Ortszeit (Zeitzone unter Einstellungen › Datum und
Uhrzeit). Zeitfenster ändern oder abschalten: Einstellungen › Aktualisierungen. Neu starten musst du selbst. **Die Version 0.9.9 tut das nicht:**
Dort jedes Update von Hand suchen und installieren.

Geräte mit Version 0.9.9 oder älter haben noch die alte Vertrauenswurzel und müssen für die nächste Lieferung neu installiert werden.

## Wenn etwas nicht geht

| Beobachtung | Was tun |
|---|---|
| „Secure Boot Violation“ | Das Abbild ist nicht mit einem Schlüssel des Geräts signiert. Signatur prüfen; eigene Schlüssel eintragen ([technik/start-und-update.md](technik/start-und-update.md)) |
| PIN wird nicht angenommen | Wiederherstellungsschlüssel eingeben. Nach einer Änderung an Firmware oder Startmenü ist das normal |
| Neue Version startet nicht | Dreimal starten lassen; danach läuft die vorige |
| Rettungssystem erscheint | Beide Systembereiche sind unbrauchbar. Vom Stick starten und reparieren (nächster Abschnitt) |
| Kein Bild nach dem Einschalten | Kabel und Eingang des Bildschirms prüfen. Das System läuft auch ohne Bildschirm und übernimmt einen später angesteckten (QEMU, 23.12.2026; am Gerät offen) |
| Gerät ohne Netz | Einstellungen › Treiber und Hardware öffnen; Kabel statt WLAN versuchen |
| Kern hält an | Das Gerät startet nach 10 Sekunden neu. Grund: `/proc/ultar/absturz`, nur für Verwalter |

## Reparieren

Die Reparatur schreibt das System vom Stick neu und lässt die Daten stehen. Der Stick darf nicht älter sein als das installierte System.

1. Vom Stick starten und bis „Datenträger“ weitergehen. Auf einer Platte mit Ultar OS ist „Ultar OS reparieren“ schon gewählt.
2. Den Namen der Platte eintippen, wie er dort steht. Verschlüsselung, Konto und Zeitzone fragt der Assistent nicht; sie bleiben, wie sie sind.
3. In der Zusammenfassung „Reparieren“ drücken. **Erst dann wird geschrieben.**

| Wird neu geschrieben | Bleibt Byte für Byte |
|---|---|
| Startpartition, System A und B, Kerne, Startsteuerung | Datenpartition (sie wird auch nicht gelesen), beide Partitionstabellen, alles dazwischen |

Bricht die Reparatur ab, etwa durch Stromausfall, sind die Daten unberührt: noch einmal vom Stick starten und reparieren. Öffnet der
Sicherheitsbaustein die Daten danach nicht, hilft der Wiederherstellungsschlüssel. Wer dagegen „Ganzen Datenträger verwenden“ wählt, löscht auch
die Daten; der Assistent sagt es dort und fragt danach wie bei jeder Installation. Beleg: Linux, am Abbild, 26.12.2026
(`ultar-installer-ui/tests/repair_ui.rs`, `repair.rs`); die Reparatur ohne Bildschirm lief am Gerät (24.12.2026), der Assistent dort noch nicht.

## Entfernen

Eine Funktion zum Entfernen gibt es nicht. Ein anderes System installieren und die Platte dabei neu beschreiben; vorher eigene Daten
sichern. Danach in der Firmware die Werksschlüssel für Secure Boot wiederherstellen, falls eigene eingetragen wurden.

## Bedienung

Die vollständige Anleitung liegt im System in der App „Handbuch“ und im Repository unter
[`rootfs/usr/share/ultar/handbuch/`](../rootfs/usr/share/ultar/handbuch/) auf Deutsch, Englisch und Arabisch.
