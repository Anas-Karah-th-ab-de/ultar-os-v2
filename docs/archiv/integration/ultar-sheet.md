# ultar-sheet – die Tabellenkalkulation

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Drucken; Zweig `offen/w4-medien`, Linux) / 24.12.2026 (Verluste nennen und Original behalten, gemeinsame Formeln, Farben des Designs, Speichern im Hintergrund; Zweig `offen/w3-datei`, Linux) / 23.12.2026 (Kursiv, Lesen im Hintergrund, LibreOffice; Zweig `offen/prod-apps2`, Linux) / 23.12.2026 (OFFEN-PLAN 5.11: Dienst `--helper` für den Helfer, Zweig `offen/prod-helfer` auf `main` e344c63c, Linux) / 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Basis `main` 93c369e; Beleg der neuen Teile: Linux) / 10.12.2026 · geprüft gegen `main` 1b79a82d · Beleg: Linux (Modul-, Ablauf-, Klick- und Fenstertests, gelaufen am 10.12.2026 im Container)

## Zweck

Die Tabellenkalkulation des Systems (App-Kennung `sheet`): öffnet, bearbeitet und speichert `.xlsx` und `.csv`,
rechnet Formeln und zeigt ein Blatt auch von rechts nach links.

## Aufbau

Crate `apps/ultar-sheet` (lib `ultar_sheet` + bin `ultar-sheet`), Manifest-ID `sheet`. Die Dateiformate
und die Rechenmaschine liegen in `apps/ultar-office` (`sheet.rs`, `calc.rs`, `sheet_edit.rs`,
`sheet_find.rs`, `sheet_refs.rs`, `numfmt.rs`, `xlsx.rs`); die App selbst enthält Oberfläche,
Bearbeitung, Dateien, Wiederherstellung und den Agenten-Zugang.

### Manifest, Bus und „Öffnen mit“

`ultar-app.toml`: `[open] schemes = ["files"]`, `multi_window = true`; Rechte `home/documents/
downloads/desktop/removable` lesen+schreiben, `bus = ["mesh.set_activity", "launcher.pick", "sheet"]`, `[service]` für den Helfer, kein Netz.
Start: `ultar-sheet [URI]`; Optionen `--compositor --bus --areas --recover --lang --light --touch`.
Bus-Regel `app.sheet` (`rootfs/etc/ultar/bus-policy.toml`): `launcher.pick`, `launcher.file_offer`,
`launcher.file_discard`, `launcher.save_begin`, `launcher.save_end` (`pass_fd` für `file_offer`, `file_discard`, `save_begin`); für den Helfer bietet die App `sheet` an.
Der Starter bindet die Dateibereiche unter `/areas/<name>`. Aus „Dateien“ geöffnet wird `.xlsx`/`.csv` über die
System-App des Dateityps (`system_app_of_uri` in `ultar-bus`: → `sheet`), solange die Person für die Art `documents`
keine installierte App gewählt hat.

### Agenten-Aktionen

Im Manifest `[agent]`: `open`, `read_range` ohne Rückfrage; `write_range` und `add_sheet` nur nach
Bestätigung des Nutzers (Dialog mit Bereich/Anzahl bzw. Blattname), jede Änderung ist **ein**
Rückgängig-Schritt. In der Bibliothek als typisierte Schnittstelle (`agent.rs`: `Request`/`Reply`).
`agent.rs` ist die Schnittstelle im Fenster.

**Über den Bus (seit 23.12.2026, OFFEN-PLAN 5.11, `src/helper.rs`):** dasselbe Programm mit `--helper` öffnet kein Fenster,
sondern bietet dem Helfer den Dienst `sheet` an: `sheet.look` (`read_range`; leerer Bereich: Namen der Blätter) und `sheet.change` (`write_range`, `add_sheet`). Vertrag `ultar_bus::messages::doc_actions`,
Dienstschleife `ultar_bus::doc_service`. Der Starter startet es nur auf Anfrage in der Zelle der App (`[service]`,
`start = "on-call"`), nach 120 s Ruhe endet es. Jede Anfrage nennt das Dokument als `files://<bereich>/<pfad>`; das
Programm öffnet es selbst und folgt keinem Verweis. `open` läuft über den Starter (Fenster mit der Adresse).
Geschrieben wird erst, nachdem die Person im **Systemdialog** des Helfers Dokument, Bereich und Werte gesehen und
bestätigt hat; ganz oder gar nicht, nicht über eine Datei, die ein anderes Programm inzwischen schrieb
(`ERROR_BUSY`), und mit einer Kopie `<name>.original.xlsx`, wenn die Mappe Teile enthält, die das Modell nicht hält
(Diagramme, Bilder, Pivot, Makros). Ein offenes Fenster merkt die neue Datei wie jede Änderung von außen.

### Verbund

Die App meldet über `ultar_pick::Continued` (`continued.rs`) die offene Arbeitsmappe, das aktive Blatt und die
aktive Zelle: `files://<bereich>/<pfad>#sheet=<NAME>&cell=<B7>`, für eine Mappe aus der Systemauswahl ohne Ort
`files:///#sheet=…&cell=…`. Gemeldet wird, wenn sich etwas geändert hat und die Person 0,7 s an der Zelle ist. Die
Gegenseite öffnet die Mappe und springt an die Stelle. Ungespeicherte Änderungen gehen nach 1,5 s Ruhe als **Entwurf**
mit (die `.xlsx`, die ein Speichern schriebe; bis zum 25.12.2026 bot die App mit Änderungen gar nichts an); auf dem
anderen Gerät entsteht die Datei erst nach „Annehmen“ (`ultar-mesh.md`, „Unsaved changes travel as a draft“).

### Einbindung

Arbeitsbereich-Mitglied `apps/ultar-sheet`; `tools/release/apps.list`, `tools/vm/make-vmware.sh`
(Eintrag `ultar-sheet`); `system/core/ultar-launcher/tests/app_manifests.rs`
(Liste der Manifeste); in `apps/ultar-office`: `calc.rs`, `sheet_refs.rs`, `sheet_edit.rs`,
`sheet_find.rs`, `numfmt.rs`, `sheet.rs`, `xlsx.rs`.

## Verhalten und Grenzen

- **Bildschirmleser und Helfer** (seit 24.12.2026): das Fenster sagt die sichtbaren Zellen mit Inhalt,
  jede mit ihrer Adresse, und die Schreibmarke in der gewählten (`Ui::set_picture_text`, `docs/COMPOSITOR.md` §2a); Test
  `tests/said.rs`.
- **Dateien**: `.xlsx` und `.csv` (UTF-8 und Windows-1256; Trennzeichen und Zeilenende werden beim
  Öffnen erkannt und beim Speichern beibehalten), Neu, Speichern, Speichern unter, Frage bei
  ungespeicherten Änderungen, atomares Speichern (Temp-Datei + Umbenennen), Grenze 64 MiB
  („zu groß“), beschädigte Datei = klare Meldung statt Absturz. Beim CSV-Speichern wird gewarnt,
  wenn Formate/Formeln verloren gehen (nur Werte) oder die Kodierung wechselt.
- **Wiederherstellung**: alle 20 s eine Sicherungskopie, solange etwas ungespeichert ist
  (`recover.rs`, Kennung = Hash des Pfads); nach einem Absturz fragt die App beim nächsten Öffnen.
- **Gitter**: virtualisiert (nur sichtbare Zeilen/Spalten werden berechnet und gezeichnet; 100 000
  Zeilen), fixierte Kopfzeile/-spalte, Spaltenbreite und Zeilenhöhe per Ziehen, Auswahl mit Maus,
  Touch und Umschalt+Pfeil, Blätter-Leiste (hinzufügen, umbenennen, löschen mit Rückgängig).
- **Bearbeiten**: Formelleiste, Bearbeiten in der Zelle, Enter/Tab, Ausfüllen nach unten/rechts,
  Kopieren/Ausschneiden/Einfügen (TSV aus anderen Programmen), Rückgängig/Wiederholen (100 Schritte),
  Löschen, Zeilen/Spalten einfügen/löschen (Formelbezüge werden angepasst), Sortieren, Suchen/Ersetzen.
- **Formeln**: SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, IF, AND, OR, NOT, ROUND, ABS, CONCAT und `&`,
  LEN, LEFT, RIGHT, MID, UPPER, LOWER, TODAY, NOW, VLOOKUP, IFERROR, SUMIF, COUNTIF; Bezüge und
  Bereiche auch über Blätter (`Blatt2!A1:B3`); Excel-Fehler (`#DIV/0!`, `#REF!`, `#NAME?`,
  `#VALUE!`, `#N/A`, `#NUM!`, Zirkelbezug); Neuberechnung nur der abhängigen Zellen.
- **Formate**: Zahl, Prozent, Währung, Datum, fett, kursiv, Textfarbe, Füllung, Ausrichtung,
  Umbruch; **RTL-Blatt** mit Spalte A rechts (Gitter, Köpfe, Auswahl und Bildlauf gespiegelt;
  Zahlen bleiben links-nach-rechts gesetzt).
- **Größenklassen**: kompakt, mittel, breit (Werkzeuge bei kompakt in einem unteren Blatt), dunkel
  und hell, Zustände leer, lädt, beschädigt, zu groß. Sprachen ar, en, de (`locales/`).
- **Öffnen und Speichern unter**: mit Bus über die Systemauswahl (`launcher.pick`, `platform/ultar-pick`): „Öffnen“
  gibt die gewählte Arbeitsmappe zum Bearbeiten (Strg+S speichert in sie), „Speichern unter“ und das erste Speichern
  einer neuen Mappe eine neue `.xlsx`/`.csv`/`.txt`/`.tsv`. Ohne Bus (Tests) bleibt die Namensfrage im Bereich
  Dokumente. Einzelheiten: `docs/integration/file-picker.md`.
- **Änderung von außen**: Beim Öffnen (vor dem Lesen) und nach jedem eigenen Speichern merkt sich die App
  Änderungszeit und Größe der Datei (`ultar_office::stamp`; bei einer übergebenen Datei auch, ob sie unter ihrem
  Namen ersetzt wurde). Hat ein anderes Programm die Datei vor dem Speichern geschrieben, fragt sie „Überschreiben /
  Als Kopie speichern / Abbrechen“ (`ask::Ask::Outside`, derselbe Frage-Dialog wie bei Schließen/Neu; Esc =
  Abbrechen). Die Kopie heißt `<name> (2).xlsx` (erste freie Nummer) und liegt neben der Datei, die App arbeitet in ihr
  weiter; bei einer über die Auswahl geöffneten Mappe geht die Kopie über die Systemauswahl. Ohne Änderung wird nichts
  gefragt. Grenzen: eine gelöschte Datei fragt nicht; gleiche Größe in derselben Zeitmarke bleibt auf groben
  Dateisystemen unbemerkt.

### Was eine Excel-Datei hat und die App nicht behält

Das Modell hat Zellen mit Inhalt und einfachem Format, Breiten, Höhen, Fixierung und Richtung. Beim Öffnen nennt
`ultar_office::xlsx::lossy_features`, was darüber hinausgeht (22 Schlüssel in `xlsx/lossy.rs`: Diagramme, Bilder, Kommentare,
Makros, Pivot, verbundene Zellen, bedingte Formatierung, Rahmen, Schriften, Namen …), und die App sagt es einmal
(`Ask::Lossy`, Aufbau wie die gleiche Meldung von `doc`). Vor dem ersten Überschreiben bleibt das Original als
`<name>.original.xlsx` daneben; lässt es sich nicht ablegen, wird nicht gespeichert. Eine übergebene Datei hat hier keinen
Ordner: Speichern fragt dann nach einer neuen Datei. `.xlsm` wird gelesen, aber nie überschrieben (vorgeschlagen wird
`.xlsx`). Bis zum 24.12.2026 überschrieb das Fenster solche Dateien ohne Hinweis. Nicht genannt werden Papierformat und
Ränder.

Eine über viele Zellen ausgefüllte Formel steht in einer Excel-Datei nur einmal (`<f t="shared">`); jede Zelle bekommt sie
umgerechnet. Bis zum 24.12.2026 wurden die übrigen Zellen zu festen Zahlen. Farben kommen auch aus dem Design und der alten
Palette (`xlsx/theme.rs`), Excels eingebaute Zahlenformate 5–49 sind vollständig (Zeiten, Monate, Text, Buchhaltung ohne
Währungszeichen).

### Speichern in eine übergebene Datei

Läuft auf einem eigenen Faden (`ultar_pick::Saves`, `file-picker.md`): was währenddessen eingegeben wird, bleibt ungespeichert;
Schließen wartet auf das Speichern. „Nicht speichern“ vor „Öffnen“ gibt die Änderungen erst auf, wenn eine andere Mappe kommt.

### Mehrere Mappen zugleich (OFFEN-PLAN 2.7, seit 24.12.2026)

Eine zweite Mappe öffnet ein zweites Fenster, einen eigenen Prozess in derselben Zelle (`[open] extra_process`). Jeder Prozess
hält seine Wiederherstellungskopie unter eigener Sperre; vorher überschrieb eine zweite unbenannte Mappe die Kopie der ersten.

### Sicherheit (Zelle)

- Die App sieht nur ihre Bereiche unter `/areas/<name>` (`--areas` / `ULTAR_AREAS`); Dateinamen werden
  geprüft (kein `/`, `..`, NUL, Steuerzeichen), Aufruf-URIs (`files://bereich/pfad#sheet=…&cell=…`)
  werden als feindliche Eingabe behandelt (`place.rs`, Tests mit Umgehungsversuchen).
- xlsx wird mit festen Grenzen gelesen (Teil einer Zip-Datei höchstens 256 MiB, höchstens 4 Mio. Zellen); kaputte Dateien
  führen zu `DocError`, nie zu Panik. Kein Netz, kein Hintergrundbetrieb.

### Grenzen

- **Kursiv** wird schräg gezeichnet (die Schriften haben keinen kursiven Schnitt; `Painter::text_slanted`).
- **Rückgängig** deckt Zellen, Formate, Zeilen/Spalten, Sortieren, Blätter sowie Spaltenbreite,
   Zeilenhöhe, Fixierung und RTL-Umschaltung ab; ein ganzes Ziehen an einer Spalten- oder
   Zeilenkante ist ein Schritt.
- Ausschneiden = Kopieren + sofortiges Leeren (nicht „beim Einfügen verschieben“).
- Touch: Bereichsauswahl über den umschaltbaren Knopf „Erweitern“ (Tippen wählt, Ziehen scrollt,
   zweites Tippen bearbeitet).
- Textfarbe und Füllung sind feste Farbfolgen, keine Farbwähler. Blattnamen dürfen kein `'` enthalten.
- xlsx-Prüfdateien: von LibreOffice 24.2 gespeichert (`libreoffice.xlsx`, `libreoffice-rich.xlsx`), von openpyxl und
   xlsxwriter geschrieben, von Hand nach Excels Aufbau (`excel-like.xlsx`, `excel-shared.xlsx`; `gen_fixtures.py`,
   `make_rich.py`). Keine wurde von Excel selbst gespeichert.
- Leistung nur im Debug-Build gemessen (Kopfzeile des Tests), kein Lauf auf echtem Gerät.
- Jede Arbeitsmappe wird in einem eigenen Faden gelesen, auch die aus der Systemauswahl (`take_picked`).
- **Drucken** (Strg+P, „Drucken“; am Handy unter „Werkzeuge“): der benutzte Teil des gezeigten Blatts, auch ungespeichert und mit
  der laufenden Eingabe (`paper.rs`, `print.rs`). Zu breit: quer, dann verkleinert bis 60 %, dann auf weiteren Seiten; fixierte
  Zeilen und Spalten auf jeder Seite; eine Zahl, die nicht passt, als `###`. Dialog und Grenzen: `ultar-print.md`.
- `HEUTE()` und `JETZT()` rechnen in der Zeitzone der Person (`ULTAR_ZONE` vom Starter), gelesen beim Start.

## Prüfung

- `cargo test -p ultar-office`: Formeln (`tests/sheet_formulas.rs`), Bearbeiten (`tests/sheet_edit.rs`),
  xlsx hin und zurück mit eigener Datei und beiden Prüfdateien (`tests/xlsx_fixtures.rs`).
- `cargo test -p ultar-sheet`: Modultests (Auswahl, Gitter, Datei, Wiederherstellung, Orte),
  `tests/flow.rs` (18 Abläufe: Öffnen/Speichern, Bearbeiten, Rückgängig, Blätter, Agent),
  `tests/window.rs` + `tests/window_input.rs` (7 + 10: Fenster ar/en × dunkel/hell × kompakt/breit,
  Maus, Touch, Wiederherstellung, Zustände, 100 000 Zeilen Bildlauf unter 100 ms je Bild im
  Debug-Build, bestes von drei Durchläufen),
  `tests/pick.rs` (3: Öffnen und Bearbeiten in der gewählten Datei, Speichern unter, ohne Auswahl),
  `tests/outside.rs` (7: Änderung von außen – ohne Änderung keine Frage, Überschreiben, Kopie, Abbrechen/Esc,
  Schließen nach Änderung, Mappe aus der Auswahl mit Kopie über die Auswahl; ein Klick auf eine Antwort über dem
  Gitter wählt keine Zelle darunter – `SheetApp::turn`, Zeiger vor den Aktionen wie im Fenster),
  `tests/clicks.rs` (3: jeder der 36 Knöpfe des breiten Fensters und die 6 der Such- und Ersetzen-Leiste,
  über den Widget-Baum geklickt, ändert Mappe, Auswahl, Suche oder öffnet eine Frage; kein Knopf ohne Befehl),
  `tests/locales.rs` (Kataloge ar/en/de vollständig und gleich).
- Bilder: `ULTAR_SHEET_SHOTS=<ordner>` schreibt die Fensterbilder des Tests.
- `cargo test -p ultar-launcher --test app_manifests` prüft das Manifest.
- Lauf am 10.12.2026 (Linux, Container, Debug-Bau): `cargo test -p ultar-sheet` 75 grün (25 Modul, 3 Klick,
  18 Ablauf, 2 Sprachen, 7 außen, 3 Auswahl, 7 + 10 Fenster), `cargo test -p ultar-office` 92 grün. Gegenprobe: ohne
  den Vergleich vor dem Speichern werden 5 der 6 Tests in `tests/outside.rs` rot. Früher am selben Tag (in dieser
  Runde nicht erneut): `cargo test -p ultar-launcher --test app_manifests` 2 und `--test handover_apps` 7 grün.
  Gegenprobe zum Klick: mit der alten Reihenfolge (Aktionen vor dem Zeiger) wählt derselbe Klick Zelle (12, 7).
- Nicht gelaufen: am Gerät oder auf dem Ultar-Kern.
- 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Linux): Esc in der Wiederherstellungsfrage ist keine Antwort – die Frage
  wird wieder gezeigt, nichts wird verworfen (`tests/window_input.rs`
  `unsaved_changes_survive_a_crash_and_are_offered_back`).

Handlungen des Helfers über den Bus (23.12.2026, Linux, server3, grün): Unit-Tests in `src/helper.rs` (lesen schreibt nichts, schreiben, Ablehnung ohne Schreiben, fremde Änderung bleibt stehen, Manifest gleich Vertrag);
`ultar-agentd` `tests/doc_apps.rs` mit dem echten Programm, echtem Broker und den ausgelieferten Bus-Regeln. Nicht unter
dem echten Starter in einer Zelle, nicht in QEMU, nicht am Gerät.

23.12.2026 (Zweig `offen/prod-apps2`, Linux): `tests/window.rs` `italic_cells_are_drawn_slanted`,
`tests/pick.rs` (Lesen im Hintergrund), `ultar-office` `xlsx_fixtures.rs`
`a_file_saved_by_libreoffice_is_read_and_written_again` (eine von LibreOffice 24.2 gespeicherte Mappe). Mit Excel selbst
ist nichts geprüft.

## Offen

- siehe OFFEN-PLAN 9.2a – `launcher.pick` mit echtem „Dateien“-Fenster.
- siehe OFFEN-PLAN 6.4 – „Dort weitermachen“ zwischen zwei Geräten.
- siehe OFFEN-PLAN 5.11 – Handlungen des Helfers: Lauf unter dem echten Starter und am Gerät.
- siehe OFFEN-PLAN 9.14 – Büro-Apps: Reste.
