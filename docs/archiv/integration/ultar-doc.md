# ultar-doc – die Textverarbeitung

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Drucken, „Mehr“ am Handy; Zweig `offen/w4-medien`, Linux) · 24.12.2026 (Speichern im Hintergrund, Zweig `offen/w3-datei`, Linux) · 23.12.2026 (Zeilenumbruch, Speichern, LibreOffice; Zweig `offen/prod-apps2`, Linux) · 23.12.2026 („Öffnen…“ über die Systemauswahl, Zweig `offen/prod-datei`, Linux) · 23.12.2026 (OFFEN-PLAN 5.11: Dienst `--helper` für den Helfer, Zweig `offen/prod-helfer` auf `main` e344c63c, Linux) / 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Basis `main` 93c369e; Beleg der neuen Teile: Linux) / 10.12.2026 · geprüft gegen `main` 1b79a82d · Beleg: Linux (Modul-, Ablauf-, Klick-, Fenster- und Zeittests, gelaufen am 10.12.2026 im Container)

## Zweck

`apps/ultar-doc` ist die Textverarbeitung von Ultar OS v2. Sie öffnet und speichert `.docx`,
öffnet `.txt` (und `.md`), zeigt das Dokument als Seiten (A4 oder Letter mit Rändern) oder
als fließende Spalte (auf dem Handy), bearbeitet gemischten arabischen und lateinischen Text
mit der Schreibrichtung je Absatz und exportiert nach PDF.

## Aufbau

Crate `apps/ultar-doc` (Bibliothek plus Binärdatei `ultar-doc`, App-Kennung `doc`):

| Modul | Aufgabe |
| --- | --- |
| `state` | `Doc`: Dokument, Cursor, Auswahl, Dateipfad, Verlauf, Laden und Speichern |
| `edit`, `format` | Tippen, Löschen, Bewegen; Zeichen- und Absatzformat, Listen, Bilder, eigene Zwischenablage |
| `history` | Rückgängig/Wiederholen auf Basis von Unterschieden (eine Eingabe = ein Schritt) |
| `tables` | Tabellen: Zeilen und Spalten einfügen und entfernen |
| `layout` | Zeilenumbruch, Bidi je Absatz, Seitenumbruch, Tabellen, Bilder; Absatz-Cache nach Inhalt |
| `paint` | Zeichnen: weißes Papier, Text, Auswahl, Fundstellen, Cursor, Tabellenraster, Bilder |
| `commands`, `keys`, `pointer` | Werkzeugleiste (Layoutklassen), Tastatur, Maus und Touch |
| `dialogs`, `files`, `place` | Fragen (Speichern, Wiederherstellen, Warnung, Suchen, Farbe), Dateinamen |
| `search` | Suchen und Ersetzen mit arabischer Faltung |
| `recovery` | Kopie für den Absturz (Autospeichern) |
| `export` | PDF-Export über `ultar_office::pdfout` (gesetzter Text über `ultar_printing::ink`: auch der zweite Buchstabe einer Ligatur lässt sich kopieren und suchen) |
| `print` | Drucken (Strg+P, „Drucken“): dieselben Seiten wie der Export, auch ungespeichert; Dialog und Grenzen: `ultar-print.md` |
| `more` | „Mehr“: die Befehle, die die Leiste nicht zeigt; am Handy rollen sie, „Schließen“ bleibt sichtbar |
| `action` | Aktionen für den Assistenten |
| `place`, `continued` | die Stelle im Dokument (`#b12`: der Block) und was der Verbund für „Auf anderem Gerät weitermachen“ erfährt |

Das Dokumentmodell, der docx-Leser und -Schreiber und der PDF-Schreiber liegen in
`apps/ultar-office/src` (`doc.rs`, `doc/edit.rs`, `docx.rs`, `docx/write.rs`, `docx/lossy.rs`,
`pdfout.rs`).

Bus-Regel `app.doc` (`rootfs/etc/ultar/bus-policy.toml`): `launcher.pick`, `launcher.file_offer`,
`launcher.file_discard`, `launcher.save_begin`, `launcher.save_end` (`pass_fd` für `file_offer`, `file_discard`,
`save_begin`); dazu wie jede App `mesh.set_activity`. In `tools/release/apps.list` (`ultar-doc`, Profil `system`).

### Verbund

Das Fenster meldet über `ultar_pick::Continued` Titel, Datei und den Block, in dem die Schreibmarke steht
(`files://<ort>/<pfad>#b12`; eine Datei aus der Systemauswahl ohne Ort: `files:///#b12`). Eine Stelle zählt, wenn die
Person 0,7 s dort ist. Ist etwas nicht gespeichert, geht nach 1,5 s Ruhe ein **Entwurf** mit: die `.docx`, die ein
Speichern schriebe; auf dem anderen Gerät entsteht sie erst nach „Annehmen“ (`ultar-mesh.md`, „Unsaved changes
travel as a draft“). Ein neues, nie gespeichertes Dokument reist so unter dem Namen, den „Speichern unter“
vorschlägt. Beim Öffnen mit einer Stelle rollt das Fenster dorthin. Bis zum 25.12.2026 zählte `#b12` zum Dateinamen:
Ein übergebenes Dokument öffnete sich gar nicht. Test: `tests/continue_at.rs`.

### Eigener Renderer

Die App benutzt `platform/ultar-textview` nicht. Textview zeichnet nur einfache Zeilen; für
Absätze mit gemischter Richtung, Läufe, Auswahl über Seiten und Tabellen reicht das nicht.
`layout` und `paint` setzen deshalb direkt auf `ultar-ui::text` (`TextEngine`) und
`unicode-bidi` auf. Es gab keine Änderung an `platform/ultar-textview`.

Weitere Abhängigkeiten über den Arbeitsbereich hinaus: `unicode-bidi` (Reihenfolge),
`png` (Bilder lesen), `miniz_oxide` (Flate für PDF und Bilder).

### PDF-Export

`ultar_office::pdfout` ist ein kleiner PDF-Schreiber ohne fremde PDF-Bibliothek (nur
`miniz_oxide` für Flate): ganze TrueType-Schriften als CID Type0/Identity-H mit ToUnicode,
Glyphen einzeln positioniert (so bleibt die Bidi-Reihenfolge des Layouts erhalten), PNG als
RGB-Bild, JPEG über DCTDecode, klassische xref-Tabelle. Kursiv wird als Scherung der Glyphen
geschrieben, weil es keine Kursivschrift gibt.

## Verhalten und Grenzen

### Tastatur

| Taste | Wirkung |
| --- | --- |
| Strg+S / Strg+N | Speichern / neues Dokument |
| Strg+Z / Strg+Y | Rückgängig / Wiederholen |
| Strg+X / C / V | Ausschneiden / Kopieren / Einfügen |
| Strg+A | Alles auswählen |
| Strg+B / I / U | Fett / Kursiv / Unterstrichen |
| Strg+F | Suchen und Ersetzen |
| Strg+E / Strg+J | Zentrieren / Blocksatz |
| Strg++ / Strg+- | Zoom |
| Strg+Enter | Seitenumbruch |
| Pfeile | physisch: in einer RTL-Zeile bewegt der linke Pfeil den Cursor nach links |
| Strg+Pfeil | Wortweise |
| Pos1 / Ende | Zum Anfang / Ende der sichtbaren Zeile |
| Bild auf/ab | Seitenweise |
| Tab in einer Liste | Einrücken |

### Maus und Touch

- Klick setzt den Cursor, Ziehen wählt aus, Doppelklick wählt ein Wort, Dreifachklick den Absatz.
- Mausrad scrollt, Umschalt+Rad scrollt seitwärts, Strg+Rad zoomt.
- Touch: Tippen setzt den Cursor, Doppeltippen wählt ein Wort, Ziehen scrollt, langes Halten
  (450 ms) wählt ein Wort und beginnt eine Auswahl.

- **Bildschirmleser und Helfer** (seit 24.12.2026): das Fenster sagt die sichtbaren Zeilen der Seite mit
  Schreibmarke (`Ui::set_picture_text`, `docs/COMPOSITOR.md` §2a); Test
  `tests/said.rs`.

### Layoutklassen

`compact` (unter 480 px, Handy), `medium` (unter 800 px), `wide`. Auf `compact` zeigt die
Leiste nur die wichtigsten Befehle und einen Knopf "Mehr"; die Ansicht wird automatisch zur
fließenden Spalte, solange der Nutzer nichts anderes gewählt hat. Die Leiste spiegelt sich im
Arabischen (der erste Knopf sitzt rechts). Das Papier bleibt in beiden Themen weiß (es ist
eine Dokumentkonstante, keine Themenfarbe).

### Formate und Verluste

- `.docx` lesen und schreiben (Eigener Round Trip und ein Fixture in
  `apps/ultar-office/tests/fixtures`). Geschrieben wird atomar über eine `.part`-Datei.
- `.txt`, `.md`: öffnen. Speichern geschieht immer als `.docx` unter neuem Namen.
- `.odt`: nicht unterstützt. Die App sagt das beim Öffnen ("wird nicht unterstützt"), statt
  zu raten. Eine `.docx`, deren Inhalt sich nicht lesen lässt (abgeschnitten, kein Zip), heißt
  „beschädigt“ (`DocError::Damaged`); die App zeigt dann ein leeres neues Dokument.

Das Modell kennt Absätze mit Läufen (fett, kursiv, unterstrichen, durchgestrichen, Größe,
Farbe, Hervorhebung), Überschriften 1 bis 3, Ausrichtung, Richtung je Absatz, Zeilenabstand,
Einzug, Listen, Seitenumbruch, einfache Tabellen (Text je Zelle) und Bilder (PNG, JPEG).

Alles andere geht beim Speichern verloren. Beim Öffnen prüft `lossy_features` die Datei und
nennt die Merkmale in einer Warnung (Kopf- und Fußzeilen, Fußnoten, Kommentare, verfolgte
Änderungen, Textfelder, Felder, Links, verbundene Zellen, verschachtelte Tabellen,
Tabellenformat, schwebende Objekte, Diagramme, eingebettete Objekte, mehrere Abschnitte,
Spalten, Listenebenen). Vor dem ersten Überschreiben legt die App eine Kopie
`<name>.original.docx` neben die Datei.

Das Fixture `word-style.docx` ist von Hand zusammengesetzt
(`apps/ultar-office/tests/fixtures/make_word_style.py`) und enthält Word-typische Elemente.
Es wurde nicht von Word exportiert. `libreoffice.docx` und `libreoffice-rich.docx` hat LibreOffice 24.2 gespeichert
(Kopfzeile, verbundene Zelle, Liste; `make_rich.py`). Ein Austausch mit Word ist nicht belegt.

### Speichern über die Systemauswahl

„Öffnen…“ (Leiste und Strg+O, seit 23.12.2026) fragt nach ungespeicherten Änderungen und dann die Systemauswahl; Strg+S
geht in die gewählte `.docx`. Ist die Datei keine `.docx`, nur lesbar oder enthält sie Teile, die die App nicht behält,
führt Speichern über „Speichern unter“ in eine neue Datei. Ohne Bus sagt die Statuszeile, dass es nicht geht.

Mit Bus fragen „Speichern unter“ und das erste Speichern eines neuen Dokuments, „Als PDF exportieren“ und „Bild
einfügen“ die Systemauswahl (`launcher.pick` über `platform/ultar-pick`): eine neue `.docx` (spätere Strg+S gehen in
sie), eine neue `.pdf`, das Bild nur lesbar. Ein Name mit anderer Endung wird abgelehnt und die leere Datei wieder
entfernt. Neben einer übergebenen
Datei kann die App keine `<name>.original.docx` ablegen (sie hat dort keinen Ordner). Ohne Bus (Tests) bleibt die
Namensfrage im Bereich Dokumente. Einzelheiten: `docs/integration/file-picker.md`.

Gespeichert (und das PDF geschrieben) wird auf einem eigenen Faden (`ultar_pick::Saves`, `file-picker.md`); was währenddessen
getippt wird, bleibt ungespeichert, Schließen wartet auf beides. „Nicht speichern“ vor „Öffnen“ gibt die Änderungen erst
auf, wenn ein anderes Dokument kommt – vorher war der Text nach einem Abbruch der Auswahl still als gespeichert markiert.

### Autospeichern und Wiederherstellung

Alle 20 Sekunden schreibt die App bei Änderungen eine versteckte Kopie
`.<name>.autosave.docx` neben die Datei (bei einem unbenannten Dokument nach
`documents/.untitled.autosave.docx`). Beim nächsten Start bietet sie die Kopie an, wenn sie
neuer ist als die Datei. Beim Schließen mit ungespeicherten Änderungen fragt die App (Speichern,
Verwerfen, Abbrechen), ebenso bei „Neu“; nach „Speichern“ (auch nach der Namensfrage oder der
Systemauswahl) folgt, was gewählt war (`dialogs::Then`: schließen oder neues Dokument). Nach dem
Speichern verschwindet die Kopie.

**Mehrere Dokumente zugleich** (OFFEN-PLAN 2.7, seit 24.12.2026): ein zweites Dokument aus „Dateien“, aus der Suche oder von
einem anderen Gerät öffnet ein zweites Fenster, einen eigenen Prozess in derselben Zelle (`[open] extra_process`). Jeder
Prozess hält seine Wiederherstellungskopie unter eigener Sperre; vorher überschrieb ein zweites unbenanntes Dokument die Kopie des
ersten.

### Änderung von außen

Beim Öffnen (vor dem Lesen) und nach jedem eigenen Speichern merkt sich die App Änderungszeit, Größe und – bei einer
übergebenen Datei – ob die Datei unter ihrem Namen ersetzt wurde (`ultar_office::stamp`). Vor dem Speichern
vergleicht sie; hat ein anderes Programm die Datei inzwischen geschrieben, fragt sie „Überschreiben / Als Kopie
speichern / Abbrechen“ (`dialogs::Ask::Outside`, derselbe Frage-Dialog wie bei Schließen/Neu; Esc = Abbrechen).
„Überschreiben“ speichert wie bisher; „Als Kopie speichern“ schreibt `<name> (2).docx` (erste freie Nummer bis 999)
neben die Datei und arbeitet in der Kopie weiter; bei einer übergebenen Datei ohne Ordner geht die Kopie über die
Systemauswahl. „Abbrechen“ speichert nichts, die Änderungen bleiben. Was nach dem Speichern folgen sollte
(schließen, neues Dokument), folgt nach Überschreiben oder Kopie. Ohne Änderung von außen wird nichts gefragt.
Grenzen: eine gelöschte Datei löst keine Frage aus (Speichern legt sie neu an); ein Schreiben gleicher Größe in
derselben Zeitmarke auf einem Dateisystem mit grober Zeit bleibt unbemerkt; das Speichern über den Starter mit
echtem Bus (Kopie wird über die Datei geschoben) ist für die Frage nicht eigens geprüft.

### Aktionen für den Assistenten

Das Manifest `ultar-app.toml` nennt `open` und `read_text` (frei) sowie `insert_text` und
`replace` (mit Bestätigung). Die Aktionen sind in `action.rs` umgesetzt:

- `open`: öffnet eine `files://`-Adresse; wird abgelehnt, solange es ungespeicherte
  Änderungen gibt.
- `read_text`: liefert den Text (mit Obergrenze).
- `insert_text`, `replace`: öffnen zuerst eine Frage "Der Assistent möchte ..."; erst nach
  "Ja" ändert sich das Dokument, als genau ein Rückgängig-Schritt. Bei "Nein" bleibt alles
  unverändert und der Assistent bekommt "declined".

Im Fenster laufen sie im Prozess (`App::agent`, `App::take_agent_results`, Tests in `tests/flow.rs`).

**Über den Bus (seit 23.12.2026, OFFEN-PLAN 5.11, `src/helper.rs`):** dasselbe Programm mit `--helper` öffnet kein Fenster,
sondern bietet dem Helfer den Dienst `doc` an: `doc.look` (`read_text`) und `doc.change` (`insert_text`: neue Absätze am Ende, `replace`: genaue Worte überall). Vertrag `ultar_bus::messages::doc_actions`,
Dienstschleife `ultar_bus::doc_service`. Der Starter startet es nur auf Anfrage in der Zelle der App (`[service]`,
`start = "on-call"`), nach 120 s Ruhe endet es. Jede Anfrage nennt das Dokument als `files://<bereich>/<pfad>`; das
Programm öffnet es selbst und folgt keinem Verweis. `open` läuft über den Starter (Fenster mit der Adresse).
Geschrieben wird nur in `.docx`, erst nachdem die Person im **Systemdialog** des Helfers Dokument und Worte gesehen
und bestätigt hat, wie beim Speichern im Fenster (ganz oder gar nicht, Kopie `<name>.original.docx` bei Teilen, die
das Modell nicht hält) und nicht über eine Datei, die ein anderes Programm inzwischen schrieb (`ERROR_BUSY`).

### Verbund

`Mesh::report(APP_ID, Titel, Adresse, None)` meldet das offene Dokument. Die Adresse hat die
Form `files://<bereich>/<pfad>#b<block>`; `b<block>` ist die Nummer des Blocks am Cursor
("B4": vierter Block). Gemeldet wird nur bei Änderung der Adresse.

### Grenzen

- PDF: Schriften werden ganz eingebettet (keine Teilmenge), die Datei ist größer als nötig.
- PDF: Die Reihenfolge des extrahierten Textes folgt bei RTL der Anzeigereihenfolge.
- Die Schriftbytes liegen doppelt im Programm (`include_bytes!` in `export.rs`), weil
  `FontId::bytes()` nicht öffentlich ist.
- Keine Kopf- und Fußzeilen, keine Links, keine Lesezeichen.
- Bilder auf dem Bildschirm: PNG und JPEG (seit 23.12.2026; breitere als 2400 Punkte verkleinert, die Datei behält sie
  ganz). Andere Formate (GIF, WMF) erscheinen als Rahmen mit ihrem Namen und bleiben in der Datei.
- Die Pfeiltasten folgen der Richtung des Absatzes, nicht jedem Lauf einer gemischten Zeile
  (kein "visuelles" Wandern über Richtungswechsel innerhalb einer Zeile).
- ODT wird nicht gelesen.

## Prüfung

| Datei | Inhalt |
| --- | --- |
| `ultar-office` Bibliothek | Modell, docx (Round Trip), Markdown, PDF-Schreiber |
| `ultar-office/tests/docx_fixture.rs` | Fixture im Word-Dialekt (von Hand), Seitenumbruch, Listen, Tabelle |
| `ultar-doc` Bibliothek | Bearbeiten, Verlauf, Layout (gemischt arabisch/lateinisch), Suchen, Wiederherstellung, Befehle, PDF |
| `tests/flow.rs` | Tippen, Formatieren, Speichern unter, Schließen mit Frage, Zwischenablage, Suchen/Ersetzen, Autospeichern, Assistent, txt/odt/pdf |
| `tests/input.rs` | Tastatur (RTL-Pfeile, Wörter, Auf/Ab), Maus, Touch, Tabelle und Bild |
| `tests/window.rs` | Fenster ohne Bildschirm: ar/en, dunkel/hell, compact/medium/wide, alle Zustände |
| `tests/latency.rs` | Tippen in 112 Seiten gegen das Budget |
| `tests/outside.rs` | Änderung von außen: ohne Änderung keine Frage, Überschreiben, Kopie (Weiterarbeit in der Kopie), Abbrechen/Esc, Schließen nach Änderung, Datei aus der Auswahl (Kopie über die Auswahl) |
| `tests/pick.rs` | Speichern unter, spätere Speicherungen, Schließen nach dem Speichern, PDF, Bild, falsche Endung, fremde Antwort, ohne Auswahl |
| `tests/clicks.rs` | jeder der 44 Knöpfe der breiten Leiste, über den Widget-Baum geklickt, hat eine Wirkung; „Neu“ → Speichern/Nicht speichern/Abbrechen; beschädigte `.docx` |

Mit `ULTAR_DOC_SHOTS=<ordner>` schreibt `tests/window.rs` die Bilder als PNG.

PDF-Export: `ultar-office` (`pdfout::tests`) und `ultar-doc`
(`export::tests`): Der eigene Leser (hayro) öffnet die Datei, zählt die Seiten, rendert sie
und extrahiert Text, auch arabische Buchstaben; ein Bild wird gerendert.

    cargo test -p ultar-doc -p ultar-office
    cargo test --release -p ultar-doc --test latency -- --nocapture

Lauf am 10.12.2026 (Linux, Container, Debug-Bau): `cargo test -p ultar-doc` 88 grün (51 Modul, 3 Klick,
10 Ablauf, 8 Eingabe, 2 Zeit, 6 außen, 4 Auswahl, 4 Fenster), `cargo test -p ultar-office` 92 grün. Gegenprobe:
ohne den Vergleich vor dem Speichern werden 5 der 6 Tests in `tests/outside.rs` rot. Früher am selben Tag:
`cargo test -p ultar-launcher --test handover_apps` 7 grün (Speichern über den Starter; in dieser Runde nicht
erneut gelaufen). Der Release-Lauf von `latency` lief nicht.

### Antwortzeit

Das Budget (`docs/APP-RULES.md` Abschnitt 8) liegt bei 50 ms (Handy) und 30 ms (PC) pro
Tastendruck. Gemessen mit einem Dokument von 112 Seiten (gemischt, mit Überschriften), im
Release-Build, Taste für Taste (Bearbeiten, Layout des geänderten Absatzes, Neuzeichnen):

- Tippen am Anfang, in der Mitte, am Ende: Median 3,3 bis 7,5 ms, schlechtester Wert 6,0 bis
  10,8 ms (zwei Läufe; der zweite lief nach Umbauten und etwas langsamer).
- Erstes Layout und Zeichnen von 112 Seiten: etwa 6 ms; Enter/Rückschritt: 3,7 bis 8,2 ms;
  Bild auf/ab: 3,2 bis 5,2 ms.

Im Debug-Build ist es rund 20-mal langsamer (Median etwa 125 ms); dort prüft der Test nur eine
lose Obergrenze von 3 s. Die echte Prüfung des Budgets läuft nur im Release-Build. Die
Messung stammt vom Entwicklungsrechner (WSL), nicht vom Handy.

Nicht gelaufen: auf einem echten Gerät (Handy, Compositor). Alle Prüfungen laufen ohne Bildschirm; die
Bilder von `tests/window.rs` hat noch niemand angesehen; die
  Tests prüfen nur Inhalt, weißes Papier, Spiegelung und Zustände.
- 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Linux): Esc schließt die Verlust-Meldung (nur „OK“) wie „OK“, die App
  behält keine Frage, die niemand sieht (`tests/input.rs`
  `a_file_with_parts_the_model_cannot_keep_warns_and_keeps_the_original`).

Handlungen des Helfers über den Bus (23.12.2026, Linux, server3, grün): Unit-Tests in `src/helper.rs` (lesen, ersetzen, anfügen, `.txt` bleibt unverändert, Manifest gleich Vertrag);
`ultar-agentd` `tests/doc_apps.rs` mit dem echten Programm, echtem Broker und den ausgelieferten Bus-Regeln. Nicht unter
dem echten Starter in einer Zelle, nicht in QEMU, nicht am Gerät.

Austausch mit LibreOffice (23.12.2026, Linux): eine von LibreOffice 24.2 gespeicherte `.docx`
(`apps/ultar-office/tests/fixtures/libreoffice.docx`) wird gelesen und geschrieben
(`docx_fixture.rs` `a_file_saved_by_libreoffice_is_read_and_written_again`). Mit Word selbst ist nichts geprüft.
Zeilenumbruch nach UAX #14, auch über Formatwechsel im Wort: `layout` `lines_end_where_uax_14_allows_it`. Eine
schreibgeschützte Datei wird nicht überschrieben, eine ausführbare bleibt es (`tests/outside.rs`, OFFEN-PLAN 11.1).

## Offen

- siehe OFFEN-PLAN 6.4 – „Dort weitermachen“ zwischen zwei Geräten.
- siehe OFFEN-PLAN 5.11 – Handlungen des Helfers: Lauf unter dem echten Starter und am Gerät.
- siehe OFFEN-PLAN 9.14 – Büro-Apps: Reste.
