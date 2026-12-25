# Bericht personen – Welle 4 (OFFEN-PLAN 1.6: echter Benutzerwechsel, eine Person zur Zeit)

Zweig `offen/w4-personen`, Basis f875087bb, Sammelzweig zuletzt adda43015 eingemischt. Entscheidung und Regeln: `docs/architecture/adr-personen.md` („Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar“).

## Stand je Teil
| Teil | Stand | Kern der Sache |
|---|---|---|
| 1 Trennung im Starter | fertig (Linux, QEMU) | `/data/ultar/areas`, `/data/ultar/appdata` gehören der Person vorn, die der anderen liegen in `/data/ultar/people/<uid>` (0700); Tausch durch `rename` mit Vermerk, erst wenn keine Zelle mehr läuft; Rechte und Freigaben je Person |
| 1b ohne Person kein Start (Befund G1 25.12.) | fertig (Linux) | `launcher.start` lehnt ab, bis jemand angemeldet ist, wer immer fragt; vorher war ein frisch installiertes Gerät bis zur ersten Anmeldung offen. Ausnahme nur ein Gerät ganz ohne Konto (`launcher.person_none`, sagt der Sitzungsdienst) |
| 2 Sitzungsdienst, Sperrschirm | fertig (Linux) | neue Person erst nach „bereitgestellt“; misslingt es, bleibt der Schirm mit Grund; die Sperre hebt sich nie über dem Schreibtisch einer anderen Person; nicht gelistete Konten melden sich mit getipptem Namen an |
| 3 Hüllen, Dienste | fertig (Linux) | je Person eine neue Hülle (Rechner, Handy); je Person: Einstellungen, Kamera-/Mikrofon-„Immer“, Mitteilungen, Medien, Anrufliste/gesperrte Nummern/Klingeln, Empfangsordner, Ordnerwacht, Helfer, Stimme, Cloud-Schlüssel, Kontakte, Kalender, Unterschrift, Prüfmodus, fremde Programme; verschlüsselte Laufwerke schließen beim Gehen (Kern `zu <name>`) |
| 4 Konto entfernen, Handy | fertig (Linux) | „Löschen“ / „Dateien behalten“ (Dokumente › „Dateien von <Name>“); `account.removed` weckt ruhende Dienste; Name und Nummer werden nie wieder vergeben |
Nicht Teil: gleichzeitige Sitzungen, eigene Verschlüsselung je Person (ADR). Gast: nicht gebaut.
