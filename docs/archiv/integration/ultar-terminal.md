# ultar-terminal – das Terminal

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 10.12.2026 · geprüft gegen `main` bccfa3bb mit Zweig `claude/project-thread-6cyy4s` · Beleg: Linux (`cargo test -p ultar-terminal`, 30 Tests, 10.12.2026); Kern: Code und Kernbau, `spawntest` Teil 4 (Prozessgruppen) läuft im CI-Job `kernel`, lokal nicht gelaufen

## Zweck

`apps/ultar-terminal` ist die Befehlszeile für Menschen und Helfer: eingebaute Befehle mit
arabischem und englischem Namen (`ls`/`اعرض`, `cd`/`انتقل` …) und jedes Programm des Systems mit
seinem Namen. Das Fenster ist ein Compositor-Client (`UiWindow`) in einer Zelle; es sieht nur die
Orte der Person (`/areas/<ort>`), hat kein Netz und öffnet selbst nichts – Verweise öffnet der
Starter mit der App, die das System dafür wählt.

## Aufbau

| Modul | Aufgabe |
|---|---|
| `shell`, `shell_tests` | Zerlegen der Zeile, eingebaute Befehle, Verlauf (500), Suche des Programms im `PATH` |
| `run` | ein gestartetes Programm: Ausgabe und Fehler zeilenweise (zwei Lese-Threads, Pipes, kein Pseudo-Terminal), Anhalten |
| `app` (`app.rs`, `app/build.rs`, `app/input.rs`, `app/tabs.rs`) | das Fenster: Reiter (je eigene Shell, Ausgabe, Programm), Reiterzeile mit Suchen, Profil, neuem Reiter; Suchzeile; Ausgabe als Bild; Eingabezeile mit Ausführen/Anhalten |
| `find` | Treffer einer Suche in der Ausgabe (Groß/klein egal, höchstens 5000) |
| `links` | Verweise in einer Zeile: `http(s)://`, `files://`, Pfade in den Orten (`/areas/<ort>/…`, `~/…`) |
| `profile` | Profil (wie das System, dunkel, hell, hoher Kontrast) und Schriftgröße (80–200 %), in `app:data/terminal.conf` |
| `bin/ultar-terminal.rs` | Fensterschleife, Zwischenablage (`offer_text`), Öffnen über den Starter (`launcher.resolve`, `launcher.start` v2) |

Manifest `apps/ultar-terminal/ultar-app.toml` (Version 0.9.0): Orte `home`, `documents`, `downloads`, `desktop`,
`removable` mit `rw`; `bus = ["launcher.resolve", "launcher.start"]`; kein Netz; `multi_window`. Bus-Regel
`app.terminal` in `rootfs/etc/ultar/bus-policy.toml`: nur diese beiden Aufrufe.

## Verhalten und Grenzen

| Aktion | Tasten / Maus |
|---|---|
| Verlauf | Pfeil hoch/runter |
| Blättern | Bild auf/ab, Mausrad |
| Programm anhalten | Strg+C oder „Anhalten“ – beendet das Programm **mit allem, was es gestartet hat** |
| Bildschirm leeren | Strg+L |
| Reiter | Strg+Umschalt+T neu, Strg+Umschalt+W schließen, Strg+Tab / Strg+Bild ab/auf wechseln; höchstens 8 je Fenster |
| Suchen | Strg+Umschalt+F, Enter weiter, Esc schließt; „n von m“ |
| Markieren und Kopieren | über die Ausgabe ziehen, dann Strg+Umschalt+C oder „Kopieren“ (Zwischenablage des Systems) |
| Verweis öffnen | Strg+Klick; ein einfacher Klick markiert nur |
| Schriftgröße | Strg+= größer, Strg+- kleiner, Strg+0 zurück auf 100 % |

Entscheidungen (selbst getroffen nach Sicherheit und Leistung, Auftrag des Inhabers vom 10.12.2026):

- **Prozessgruppen statt Baumsuche.** Jedes Programm startet als Führer einer eigenen Prozessgruppe
  (`process_group(0)`); was es startet, wird in diese Gruppe geboren. Anhalten schickt SIGKILL an die
  ganze Gruppe (`kill(-pgid)`), danach an das Programm selbst. Dafür kann der Ultar-Kern seit 10.12.2026
  `setpgid`/`getpgid` wirklich (`kernel/ultar-kern/src/isolation/signals.rs`, `set_group`, `group_of`):
  ein Prozess verschiebt nur sich selbst oder ein eigenes Kind, in eine neue Gruppe mit seiner Nummer
  oder eine bestehende, deren Mitglied er sieht; `setsid` führt eine neue Gruppe. Die Mitgliedschaft
  gibt keine Macht über andere: `kill(-gruppe)` prüft jedes Mitglied einzeln (`verdict`).
- **Verweise öffnet der Starter.** Das Terminal fragt nur `launcher.resolve` und startet die App mit
  `launcher.start`; es liest keine weiteren Dienste. Ein Verweis über 2048 Zeichen gilt nicht als
  Verweis; Satzzeichen am Ende gehören nicht dazu.
- **Ausgabe begrenzt.** Höchstens 10 000 Zeilen je Reiter, `cat` zeigt höchstens 2000 Zeilen.

Grenzen:

- Kein Pseudo-Terminal: Programme sehen Pipes, Vollbildprogramme (Editoren im Terminal) gehen nicht.
- Keine Farben aus der Ausgabe (ANSI-Folgen werden nicht gedeutet).
- Ein Befehl je Zeile: `;`, `|`, `&`, `<` und `>` außerhalb von Anführungszeichen lehnt das Terminal mit einer Meldung ab (vorher führte `uname; id` still nur `uname` aus, G1 18.12.2026; Test `operators_are_refused_not_passed_on`).
- Profile sind Farbschemata und Schriftgröße, keine eigenen Startbefehle oder Umgebungen.
- Das Fenster ist nur für Tablet, Laptop und Rechner (`form.modes = ["desktop"]`).

**Bildschirmleser und Helfer** (seit 24.12.2026): das Fenster sagt die sichtbaren Zeilen des Rasters und die Zeile der
Schreibmarke (`Ui::set_picture_text`, `docs/COMPOSITOR.md` §2a); Test `tests/window.rs`.

## Prüfung

| Datei | Inhalt |
|---|---|
| `src/shell_tests.rs`, `src/*.rs` (Unit, 20) | Befehle arabisch/englisch, Pfade, Verlauf, Verweise, Suche, Profil-Datei; `run`: Ausgabe und Code, Anhalten, ein Kind hält die Ausgabe offen, **Anhalten beendet auch das Kind** (`sh -c 'sleep 30 & echo $!; wait'`) |
| `tests/window.rs` (10) | arabische Befehle und Verlauf, Programm mit Ausgabe, Einfügen, Größenwechsel, Anhalten per Knopf und Strg+C, Strg+L, Reiter mit eigenem Ordner und Programm, Suche mit Treffern und Kopieren, Markieren durch Ziehen, Strg+Klick auf einen Verweis (einfacher Klick öffnet nichts), Profil und Schriftgröße bleiben für das nächste Fenster |
| `kernel/ultar-kern/user/spawntest.c` Teil 4 | auf dem Ultar-Kern: `setpgid(0, 0)`, Kind in der Gruppe des Elternteils, `getpgid` anderer Prozesse, `kill(-gruppe)` beendet auch das Kind des Kindes, fremdes Kind und Elternteil verschieben → `ESRCH`, unbekannte Gruppe abgelehnt, `setsid` |

Lauf am 10.12.2026 (Linux, Container): `cargo test -p ultar-terminal` 30 grün (20 Unit, 10 Fenster),
`clippy -D warnings` sauber; Kern gebaut (`scripts/build-kern.sh`). `spawntest` läuft in `tools/kern-test/ci.sh`
(CI-Job `kernel`); auf dem Ultar-Kern und am Gerät ist das Anhalten einer Gruppe noch nicht gelaufen.

## Offen

- Pseudo-Terminal und ANSI-Farben fehlen (siehe Grenzen); keine eigene Nummer im OFFEN-PLAN, solange niemand sie braucht.
- siehe OFFEN-PLAN 11.18 – Start aller Apps über den Klickweg (Terminal im VMware-Tor über die Suche).

## Verlauf

- 2026-12-10: Reiter, Profile, Suche, Verweise, Kopieren, Gruppen-Anhalten, Kern-`setpgid` (App-Welle 3, Erledigt-Zeile APP-3 im OFFEN-PLAN).
