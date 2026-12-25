# ultar-editor – der Texteditor

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 · geprüft gegen `main` b0221cf06 mit Zweig `offen/w4-medien` · Beleg: Linux (`cargo test -p ultar-editor`, 24.12.2026)

## Zweck

`apps/ultar-editor` (App-Kennung `editor`) öffnet, ändert und speichert Text und Quelltext. Jedes Dokument hat einen
Reiter; mehrere Fenster zugleich sind erlaubt.

## Aufbau

| Modul | Aufgabe |
|---|---|
| `doc` | das Dokument: Laden (Zeichensatz, Zeilenenden), Speichern, Änderung von außen (`ultar_office::stamp`) |
| `app`, `app/files`, `app/dialog`, `app/menu`, `app/spell`, `app/recovery` | das Fenster: Leiste, Öffnen/Speichern über die Systemauswahl, Fragen, Kontextmenü, Rechtschreibung, was beim Start zurückkommt |
| `app/tabs`, `app/strip` | die Dokumente des Fensters: das gezeigte lebt im Fenster, die anderen ruhen mit Text, Rückgängig-Schritten, Stelle, laufendem Speichern und Kopie (`Tab`); die Reiterleiste |
| `app/print` | Drucken (Strg+P, „Drucken“): der Text wie im Fenster als A4-Seiten; Dialog und Grenzen: `ultar-print.md` |
| `find` | Suchen und Ersetzen, auch mit regulären Ausdrücken |
| `colors` | Hervorhebung nach der Endung des Namens (`ultar_office::code`) |
| `recover`, `session` | Kopien ungesicherten Textes; welche Dateien offen waren und wo die Schreibmarke stand; ein Platz je laufendem Fenster (Dateisperre, `ultar_office::slots`, gemeinsam mit Dokument und Tabelle) |
| `ultar_place::locate` | findet den Ort einer übergebenen Datei in den eigenen Bereichen der App (Gerät und Inode), damit der nächste Start sie wieder öffnen kann |
| `ultar_office::replace` | gemeinsames Ersetzen einer Datei (auch `doc`, `sheet`): neue Datei daneben, `fsync`, dann verschoben |
| `platform/ultar-textview` | die Textfläche (auch für große Dateien) |
| `place`, `ultar_pick::Continued` | die Zeile (`#line=N`) und was der Verbund für „Auf anderem Gerät weitermachen“ erfährt: Datei oder – bei ungespeichertem Text nach 1,5 s Ruhe – ein Entwurf (`ultar-mesh.md`) |

Öffnen und Speichern laufen über den Starter: `file-picker.md`.

## Verhalten und Grenzen

- **Reiter** (Tafel `EditorTabs`, Entwurf Welle 4, Freigabe des Inhabers steht aus): „Neu“ (Strg+N, Strg+T, „+“) und „Öffnen“ nehmen einen eigenen
  Reiter und fragen deshalb nichts mehr; ein leerer, unberührter Reiter wird dafür benutzt. Strg+Tab und Strg+Bild ab/auf wechseln, Strg+W
  und der Knopf am Reiter schließen, der letzte schließt das Fenster. Eine schon offene Datei wird gezeigt statt zweimal geöffnet.
  Reicht der Platz nicht, steht der gezeigte Reiter immer in der Leiste, und „Alle Reiter“ (Pfeil) listet jeden. Höchstens 32 je Fenster.
- **Ungespeichertes:** Punkt vor dem Namen. Gefragt wird beim Schließen des Reiters und des Fensters, bei mehreren Dokumenten einmal für
  alle: „Alle speichern“ speichert der Reihe nach (ein neues Dokument fragt nach seinem Namen), Abbrechen hält an und das Fenster bleibt.
  Ein Speichern läuft weiter, wenn ein anderer Reiter gezeigt wird; Schließen wartet darauf.
- **Sitzung:** `$XDG_DATA_HOME/ultar-editor/session`, eine Datei je laufendem Fenster (nur Orte, Namen und Stellen, nie Text), höchstens
  alle 5 Sekunden geschrieben. Der nächste Start bringt die Reiter aller Fenster zurück, die zuletzt offen waren, auch wenn er mit einer
  Datei beginnt; ein ordentlich geschlossenes Fenster hinterlässt seine Reiter nur, wenn es das letzte war. Die Datei eines Reiters wird erst
  gelesen, wenn er gezeigt wird. Was nicht mehr da ist, nennt die Statuszeile. Grenze: eine über die Systemauswahl geöffnete Datei
  außerhalb der Bereiche der App (Bilder, Musik, Videos) kennt die App nur offen, ohne Ort; sie muss neu gewählt werden.
- **Hervorhebung:** Farben sind Rollen der Gestaltungswerte und folgen Thema und hohem Kontrast. Keine über 1 MiB Text und
  in Zeilen über 8 KiB.
- **Suchen:** Kästchen „Regulärer Ausdruck“; im Ersatz stehen `$1`, `$2` für Gruppen; ein ungültiger Ausdruck wird genannt.
- **Speichern unter:** Knopf und Strg+Umschalt+S.
- **Wiederherstellung:** solange etwas ungesichert ist, liegt alle 10 Sekunden eine Kopie in den eigenen Daten der App
  (`$XDG_DATA_HOME/ultar-editor/recover`), je Dokument eine. Speichern oder Verwerfen entfernt sie. Beim nächsten Start steht der
  Text ungespeichert in seinem Reiter; eine Kopie, die keine Sitzung kennt, wird angeboten (Wiederherstellen, Verwerfen, Abbrechen – die
  Kopie bleibt). Die Datei selbst ändert erst das Speichern. Wer den Strom zieht, verliert höchstens die letzten 10 Sekunden.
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

## Prüfung

| Datei | Inhalt |
|---|---|
| `tests/recovery.rs` | Kopie nach einem Absturz, zwei Fenster derselben Datei, Verwerfen, Speichern entfernt die Kopie |
| `tests/tabs.rs` | Reiter: Text, Rückgängig und Stelle je Reiter; keine Datei doppelt; Leiste mit wenig Platz; eine Frage für alle; Sitzung nach Schließen, Absturz, gelöschter Datei und mit zwei Fenstern; Bilder in ar/de/en und schmal |
| `tests/find.rs` | Suchen, Ersetzen, Gruppen, ungültiger Ausdruck |
| `tests/slow_save.rs` | Speichern über einen langsamen Starter am echten Vermittler: Weitertippen, Schließen, Fehlschlag, Speichern hinter einem anderen Reiter |
| `ultar-launcher/tests/handover_apps.rs` | der Bearbeiter über den echten Starter: eigenes Speichern fragt nicht, eine Änderung von außen schon |
| `tests/outside.rs` | Änderung von außen (auch gleiche Größe in derselben Zeitmarke), Schreibschutz, Rechte |
| `tests/window.rs`, `tests/clicks.rs` | Fenster in ar/en, Hervorhebung, jeder Knopf mit dem Zeiger |
| `tests/spell.rs`, `tests/paste_from.rs` | Rechtschreibung, Einfügen von einem anderen Gerät |
| `tests/continue_at.rs` | Weitermachen auf einem anderen Gerät: an der Zeile öffnen, melden, ungespeicherter Text als Entwurf |

Nicht gelaufen: auf dem Ultar-Kern, am Gerät, Speichern über den echten Starter.

## Offen

- siehe OFFEN-PLAN 11.2 – Editor: Reste.
- siehe OFFEN-PLAN 11.1 – Änderung von außen: Reste.
- siehe OFFEN-PLAN 9.2a – `launcher.pick` mit echtem „Dateien“-Fenster.

## Verlauf

- 24.12.2026: Reiter und Sitzung (OFFEN-PLAN 11.2).
- 23.12.2026: Hervorhebung, regulärer Ausdruck, Knopf „Speichern unter“, Wiederherstellung, Schreibschutz; dieses Dokument.
- 17.12.2026: Rechtschreibprüfung. 10.12.2026: Suchen/Ersetzen, Knopf „Öffnen“, Änderung von außen.
