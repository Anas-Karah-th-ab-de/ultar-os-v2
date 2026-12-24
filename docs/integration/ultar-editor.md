# ultar-editor – der Texteditor

Stand: 24.12.2026 · geprüft gegen `main` 2fa720c9e mit Zweig `offen/w3-datei` · Beleg: Linux (`cargo test -p ultar-editor`, server1, 23.12.2026)

## Zweck

`apps/ultar-editor` (App-Kennung `editor`) öffnet, ändert und speichert Text und Quelltext. Das Fenster hat je ein
Dokument; mehrere Fenster zugleich sind erlaubt.

## Aufbau

| Modul | Aufgabe |
|---|---|
| `doc` | das Dokument: Laden (Zeichensatz, Zeilenenden), Speichern, Änderung von außen (`ultar_office::stamp`) |
| `app`, `app/files`, `app/dialog`, `app/menu`, `app/spell`, `app/recovery` | das Fenster: Leiste, Öffnen/Speichern über die Systemauswahl, Fragen, Kontextmenü, Rechtschreibung, Wiederherstellung |
| `find` | Suchen und Ersetzen, auch mit regulären Ausdrücken |
| `colors` | Hervorhebung nach der Endung des Namens (`ultar_office::code`) |
| `recover` | Kopien ungesicherten Textes |
| `ultar_office::replace` | gemeinsames Ersetzen einer Datei (auch `doc`, `sheet`): neue Datei daneben, `fsync`, dann verschoben |
| `platform/ultar-textview` | die Textfläche (auch für große Dateien) |

Öffnen und Speichern laufen über den Starter: `file-picker.md`.

## Verhalten und Grenzen

- **Hervorhebung:** Farben sind Rollen der Gestaltungswerte und folgen Thema und hohem Kontrast. Keine über 1 MiB Text und
  in Zeilen über 8 KiB.
- **Suchen:** Kästchen „Regulärer Ausdruck“; im Ersatz stehen `$1`, `$2` für Gruppen; ein ungültiger Ausdruck wird genannt.
- **Speichern unter:** Knopf und Strg+Umschalt+S.
- **Wiederherstellung:** solange etwas ungesichert ist, liegt alle 10 Sekunden eine Kopie in den eigenen Daten der App
  (`$XDG_DATA_HOME/ultar-editor/recover`), je Fenster eine. Speichern oder Verwerfen entfernt sie. Beim nächsten Start
  fragt das Fenster: Wiederherstellen, Verwerfen, Abbrechen (die Kopie bleibt). Die Datei selbst ändert erst das Speichern.
- **Speichern:** Rechte der Datei bleiben (ein Skript bleibt ausführbar), eine schreibgeschützte Datei wird nicht überschrieben,
  der Grund steht im Fenster.
- **Speichern in eine übergebene Datei** läuft auf einem eigenen Faden (`app/saving.rs`, `ultar_pick::Saves`): das Fenster bleibt
  bedienbar, was währenddessen getippt wird, bleibt ungespeichert, Schließen wartet auf das Speichern (erst beim zweiten
  Mal kommt die Frage).
- **Änderung von außen:** verglichen werden Zeitmarke, Größe und bis 256 MiB eine Prüfsumme des Inhalts. Grenze: eine
  Datei, die nur zum Schreiben übergeben wurde, lässt sich nicht lesen; dort zählen nur Zeit und Größe.
- **Bildschirmleser und Helfer** (seit 24.12.2026): der Text ist selbst gezeichnet, deshalb sagt das Fenster die
  sichtbaren Zeilen mit Schreibmarke (`Ui::set_picture_text`, `docs/COMPOSITOR.md` §2a); Test
  `tests/said.rs`.
- **Nicht vorhanden:** Reiter und eine Sitzung über mehrere Dateien (keine freigegebene Tafel).

## Prüfung

| Datei | Inhalt |
|---|---|
| `tests/recovery.rs` | Kopie nach einem Absturz, zwei Fenster derselben Datei, Verwerfen, Speichern entfernt die Kopie |
| `tests/find.rs` | Suchen, Ersetzen, Gruppen, ungültiger Ausdruck |
| `tests/slow_save.rs` | Speichern über einen langsamen Starter am echten Vermittler: Weitertippen, Schließen, Fehlschlag |
| `ultar-launcher/tests/handover_apps.rs` | der Bearbeiter über den echten Starter: eigenes Speichern fragt nicht, eine Änderung von außen schon |
| `tests/outside.rs` | Änderung von außen (auch gleiche Größe in derselben Zeitmarke), Schreibschutz, Rechte |
| `tests/window.rs`, `tests/clicks.rs` | Fenster in ar/en, Hervorhebung, jeder Knopf mit dem Zeiger |
| `tests/spell.rs`, `tests/paste_from.rs` | Rechtschreibung, Einfügen von einem anderen Gerät |

Nicht gelaufen: auf dem Ultar-Kern, am Gerät, Speichern über den echten Starter.

## Offen

- siehe OFFEN-PLAN 11.2 – Editor: Reste.
- siehe OFFEN-PLAN 11.1 – Änderung von außen: Reste.
- siehe OFFEN-PLAN 9.2a – `launcher.pick` mit echtem „Dateien“-Fenster.

## Verlauf

- 23.12.2026: Hervorhebung, regulärer Ausdruck, Knopf „Speichern unter“, Wiederherstellung, Schreibschutz; dieses Dokument.
- 17.12.2026: Rechtschreibprüfung. 10.12.2026: Suchen/Ersetzen, Knopf „Öffnen“, Änderung von außen.
