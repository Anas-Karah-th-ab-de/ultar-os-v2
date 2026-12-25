# ultar-codewerk – die Code-Werkstatt des Helfers

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` 2c01804 (Zweig `claude/project-thread-3zg0mr`) · Beleg: Linux (13.12.2026: `cargo test -p ultar-codewerk --features bus` 18 grün, davon `tests/toolchain.rs` mit der echten Werkzeugkette und `tests/agent.rs` am echten Bus; `ultar-agentd` 91 grün; Regeltest `ultar-busd`); nicht am Ultar-Kern und nicht am Gerät gelaufen

## Zweck

Die App `km-code-craft.codewerk` gibt dem Helfer (`ultar-agentd`, lokales Modell wie Qwen 35B-A3B) die
Werkzeuge der Werkstatt-Stufen W3 und W5 (`docs/WERKSTATT-PLAN.md`):

- **W3 programmierte Apps:** ein Rust-Projekt anlegen, Dateien lesen, schreiben, ändern und durchsuchen, die Logik
  testen und die App offline bauen – mit einer Rust-Werkzeugkette im Paket, ohne Netz und ohne C-Compiler.
  Verpacken, Signieren und Installieren bleiben beim App-Builder (`app_*`, `build_package`, `install_package`).
- **W5 Nachbau einer Windows-App (statischer Teil):** ein Windows-Programm lesen, ohne es zu starten (Imports,
  Dialoge, Menüs, Zeichenketten, Version, .NET, Packer), daraus einen Auftrag mit Beschreibung, Bauplan für
  `ultar-appkit` und Testliste anlegen, Erkenntnisse festhalten und Ausgaben von Original und Nachbau vergleichen.
- **Reverse Engineering (`win_analyze`):** dasselbe Programm für die Analyse aufschlüsseln – Abschnitte mit ihren
  Rechten (r/w/x) und der Entropie (nahe 8,0 heißt gepackt/verschlüsselt), importierte Bibliotheken und Funktionen
  sowie die Exporte einer DLL, die lesbaren Zeichenketten in den Bytes und eine schlichte Einordnung dessen, was die
  Importe erlauben (fremder Prozessspeicher, Debugger-Abwehr, Verschlüsselung, Netz, Selbststart). Nur lesend: nichts
  wird entpackt, entschlüsselt, verändert oder ausgeführt; eine gepackte Datei wird als gepackt gemeldet.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Nachricht `codewerk.act` | `system/core/ultar-bus/src/messages/codewerk.rs` | ein Aufruf `Act{tool,args}` → `Done{ok,text}`; 13 Werkzeuge, höchstens 8 Argumente zu je 64 KiB, Antwort höchstens 12 KiB, Wartezeit 20 min |
| Dienstprogramm | `apps/ultar-codewerk/src/bin/ultar-codewerk-agent.rs` | `[service]` der App, wird vom Helfer geweckt, endet nach 120 s ohne Anfrage |
| Orte | `src/place.rs` | nur `files://documents/...`, ohne Verweise; Projekte unter `Dokumente/Apps/<name>`, Aufträge unter `Dokumente/Werkstatt/<name>` |
| Projekt | `src/project.rs`, `vorlage/` | Vorlage aus Logik (`src/lib.rs` mit zwei Tests) und Fenster (`src/main.rs`, `ultar-ui`); `Cargo.toml` und `ultar-app.toml` schreibt der Dienst |
| Richter | `src/rules.rs` | welche Dateien und welche Wörter erlaubt sind (siehe unten) |
| Dateien | `src/files.rs` | `code_files`, `code_read` (200 Zeilen, nummeriert), `code_write`, `code_edit` (genau eine Stelle), `code_search` (40 Treffer) |
| Bau | `src/bau.rs`, `src/run.rs` | `cargo --offline --release --jobs 4`, Fehler als `datei:zeile: error[...]` (höchstens 12), Bau 15 min, Tests je 60 s |
| Windows-Programm | `src/pe.rs`, `src/pe_res.rs` | PE32/PE32+ ohne Ausführen: Sektionen (mit Rechten und Entropie), Imports, Exporte, Einsprung, Signatur-Hinweis, Ressourcen (Dialoge, Menüs, Zeichenketten, Version), .NET, Packer-Hinweise |
| Reverse Engineering | `src/analyze.rs`, `src/strings.rs` | `win_analyze`: Übersicht oder `imports`/`exports`/`sections`/`strings`; Import-Triage, Zeichenketten (ASCII und UTF-16); nur beschreibend |
| Nachbau | `src/rebuild.rs`, `src/compare.rs` | Auftrag: `karte.json`, `beschreibung.md`, `bauplan.json` (Schritte für `ultar-appkit`), `tests.md`, `stand.json`; Vergleich mit Zahl-/Datumsnormalisierung |
| Werkzeugkette | `tools/werkstatt/make-rust-toolchain.sh`, `sdk-crates.py` | rustc/cargo 1.97.0 (Host musl), rust-std musl, rust-lld, musl-Lader und libgcc_s aus Alpine (alles SHA-256-gepinnt; mit `ULTAR_DL_CACHE` nur einmal geladen, abgebrochene Downloads werden fortgesetzt), SDK-Crates und ihre Abhängigkeiten vendored; 731 MB, 5677 Einträge |
| Paket | `apps/ultar-codewerk/prepare-payload.sh`, `tools/release/apps.list`, `tools/release/catalog/km-code-craft.codewerk.toml` | Werkzeugkette nach `/app/rust`; ohne Werkzeugkette wird der Store ohne dieses Paket gebaut (Ausgang 77) |
| Helfer | `system/services/ultar-agentd/src/{tools,workshop,toolbox_codewerk,untrusted}.rs` | Werkzeug `workshop` öffnet den Werkstatt-Modus; Anbindung, Regeln nach Daten von außen |

Werkzeuge: `code_start`, `code_files`, `code_read`, `code_write`, `code_edit`, `code_search`, `code_test`,
`code_build`, `win_inspect`, `rebuild_start`, `rebuild_note`, `rebuild_compare`.

## Verhalten und Grenzen

**Werkstatt-Modus im Helfer.** Die 12 Werkzeuge stehen nicht im normalen Prompt. Das Modell ruft `workshop` auf;
danach sieht es sie samt Apps- und Bildschirm-Werkzeugen und den Werkstatt-Regeln (zuerst Vorlagen, Logik mit Tests
in `src/lib.rs`, nach jeder Änderung `code_test`). Im Modus gelten 60 Schritte je Anfrage statt 6, 4096 Token je
Antwort und 450 s Wartezeit; der Prompt bleibt unter 28 000 Bytes, ältere Ergebnisse fallen ganz heraus.
`ultar-llm-bus` gibt einer Antwort `max(110 s, 0,1 s je Token)`.

**Richter.** Eine Datei wird vor dem Schreiben geprüft; was abgelehnt wird, ist nicht geschrieben. Der Richter liest
den Quelltext als Wörter (Kommentare und Inhalte von Zeichenketten zählen nicht):

- überall verboten: `unsafe`, `extern`, `asm`, `include*`, `env!`/`option_env`, `#[path]`, `#[link]`, `cfg_attr`,
  `feature`, `Command`, `net`, `os`, `libc`, `rustix`, `nix` und Verwandte;
- **Logik** (`src/lib.rs`, übrige `src/*`, `tests/`): zusätzlich kein `fs`, `env`, `process`, kein SDK, kein Fenster –
  sie läuft bei `code_test` in der Zelle der Werkstatt;
- **Fenster** (`src/main.rs`, `src/fenster/`): darf Dateien und `process::exit`; es läuft nur in der Zelle der App.

`Cargo.toml` schreibt der Dienst (`unsafe_code = "forbid"`, `build = false`, eigener `[workspace]`, nur SDK-Crates,
`serde`, `serde_json`); höchstens 64 Dateien, 64 KiB je Datei, 1 MiB je Projekt.

**Bau und Tests.** `cargo` läuft mit leerer Umgebung (nur `PATH`, `LD_LIBRARY_PATH`, `HOME`/`CARGO_HOME`/Zielordner/
`TMPDIR` im Datenbereich), `--offline`, Quellen nur aus `sdk/vendor`, Linken mit rust-lld und den Startdateien von
musl. Ergebnis ist ein static-pie-Programm in `payload/app`; die Version steigt bei jedem Bau. Tests: nur die Logik,
jedes Testprogramm direkt gestartet, leere Umgebung, leerer Ordner, 60 s.

**Apps der Werkstatt** bekommen kein Netz und keinen Bus, Dokumente nur, wenn es bei `code_start` gewählt wurde.
Verpacken und Installieren bestätigt die Person (App-Builder).

**Nach Daten von außen** (P6.7) bleiben `code_write`, `code_edit`, `code_test`, `code_build`, `rebuild_note` und
`rebuild_compare` ohne Rückfrage, weil sie nur im Projekt bzw. Auftrag wirken; `code_start` und `rebuild_start`
fragen dann nach.

**Windows-Nachbau.** `win_inspect` liest, startet nie. Gepackte oder geschützte Programme werden erkannt
(Sektionsnamen, nur Lader-Importe) und nicht nachgebaut (`stand.json`: `stopped-packed`). Der Bauplan nutzt nur
Bausteine von `ultar-appkit`; Logik, die kein Baustein hat, baut der Helfer in Rust nach. Übernommen werden nur
kurze Oberflächentexte (Feld- und Menünamen), nie Code oder Bilder.

**Speicher.** Ein erster Bau des SDK braucht mit vier Compilern 1,5 GiB (gemessen Linux 13.12.2026). Darum ist
das Paket als System-App signiert (`app.system`, Grenze 3072 MiB, 512 Prozesse); `app.standard` erlaubt 1 GiB.

**Grenzen.**

- rustc und cargo sind nie auf dem Ultar-Kern gelaufen (dynamisch gegen musl, viele Fäden, große Dateien).
- Der dynamische Teil von W5 fehlt: kein Start des Originals unter Wine, kein Spiegel, keine Zellen-Spur, keine
  Werkzeuge `aw_*`; verglichen werden Ausgaben, die die Person oder der Helfer bereitlegt.
- Der Richter ist eine Wortsperre, kein Beweis; Tests der Logik laufen in der Zelle der Werkstatt, die Dokumente
  lesen und schreiben darf. Eine eigene Bau-Zelle ohne Dokumente wäre enger.
- Die App hat kein Fenster; ihr Eintrag im App-Raster öffnet nichts.
- Paket: 731 MB entpackt.

## Prüfung

- `cargo test -p ultar-codewerk --features bus`: Richter, Orte, Vergleich, Lauf mit Zeitgrenze (12); Windows-Lesen
  an einem byteweise gebauten PE32+ samt 3000 Mutationen und allen Kürzungen, Auftrag, Bauplan gegen
  `ultar-appkit`, Vergleich (`tests/windows.rs`, 4); echter Bus: nur `system.agentd` darf rufen, unbekanntes
  Werkzeug und zu lange Argumente werden abgelehnt (`tests/agent.rs`).
- `ULTAR_TEST_RUST=<werkzeugkette> cargo test -p ultar-codewerk --test toolchain`: Projekt aus der Vorlage →
  Tests „2 passed“ → Bau (ELF) → App-Builder prüft das Projekt → fehlschlagender Test mit Namen → Compilerfehler
  mit `src/lib.rs:` → Richter lehnt `fs` ab. Linux 13.12.2026 grün (126 s); CI: Job `test`, eigener Schritt.
- `cargo test -p ultar-agentd`: Werkzeugliste, Werkstatt-Modus (12 Schritte, lange Antwort), Anbindung,
  Regeln nach Daten von außen; `cargo test -p ultar-busd policy_agent`: nur der Helfer ruft `codewerk.act`.

## Offen

`OFFEN-PLAN.md` 11.13 (Lauf am Gerät), 11.21 (W3/W5 am Gerät, Werkzeugkette am Kern, Bau-Zelle), 3.8, Abschnitt C
(W5 dynamisch), B25–B27.

## Verlauf

- 13.12.2026: angelegt (W3 und statischer Teil von W5), Zweig `claude/project-thread-3zg0mr`.
