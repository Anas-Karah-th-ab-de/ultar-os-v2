# Entwicklung

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Entwickler, Menschen wie KI-Agenten

## In zehn Minuten arbeitsfähig

Voraussetzung: Ubuntu 24.04, Git, Rust über `rustup`. Die Version legt `rust-toolchain.toml` fest (1.97.0).

```bash
cargo run -p ultar-check -- all                # Regeln des Repositories
cargo test --workspace --exclude ultar-llm     # alle Tests des Systems
python3 tools/doku-check.py                    # Regeln der Dokumente
```

Für den Kern zusätzlich:

```bash
sudo apt install rustc-1.97 cargo-1.97 rust-1.97-src qemu-system-x86 ovmf mtools dosfstools
tools/kern-test/ci.sh                          # Kern bauen, in QEMU starten, prüfen
rustup component add rust-src                  # einmal, für den nächsten Schritt
tools/ci/kern-clippy.sh                        # Clippy für Kern, Lader und Treiberkisten
```

Ein Abbild für eine virtuelle Maschine baut `tools/vm/make-vmware.sh`.

## Ablauf einer Änderung

1. [OFFEN-PLAN.md](OFFEN-PLAN.md) lesen. Was unter „In Arbeit“ steht, fängt niemand sonst an.
2. Eigene Zeile unter „In Arbeit“ eintragen und als ersten kleinen Commit auf `main` bringen.
3. Zweig anlegen: `offen/<nr>-<stichwort>`, `fix/<stichwort>` oder `doku/<stichwort>`.
4. Ändern, Test dazu schreiben. Ein Test für einen Fehler muss ohne die Behebung rot sein.
5. Passende Dokumente nachziehen (Regeln in [README.md](README.md)).
6. Pull Request öffnen; zusammengeführt wird erst mit grünem „CI result“.
7. Zeile unter „In Arbeit“ entfernen.

Außer der Markierungszeile pusht niemand ohne Auftrag des Inhabers.

## Regeln für Code

| Regel | Geprüft von |
|---|---|
| Abhängigkeiten nur nach unten | `ultar-check layers` |
| Kein Text im Code; Texte über Sprachschlüssel, Arabisch zuerst | `ultar-check text`, i18n-Prüfung |
| Keine Abstürze durch `unwrap` oder `expect` außerhalb von Tests | `ultar-check unwrap` |
| `unsafe` nur mit `// SAFETY:` und Begründung | `ultar-check` |
| Dateien höchstens 600 Zeilen, Warnung ab 400 | `ultar-check size` |
| Kein `left`/`right` in Oberflächen, sondern `Side::Start/End` | `ultar-check logical-layout` |
| Hardwarepfade nur in HAL, Treibern und Kern | `ultar-check paths` |
| Name, Firma und Kontakt nur aus einer Quelle | `ultar-check brand`, [referenz/MARKE.md](referenz/MARKE.md) |
| Bezeichner auf Englisch | Durchsicht |

Altlasten stehen in `tools/check-baseline.toml`. Die Zahlen dürfen nur sinken.

Eigene Regeln für Apps: [referenz/APP-REGELN.md](referenz/APP-REGELN.md).

## Regeln für Texte

Sie gelten für Kataloge, Handbuch, Store-Texte und Ultar Office. Nur die Website sagt „Sie“.

| Sprache | Regel | Geprüft von |
|---|---|---|
| Deutsch | „du“, klein geschrieben. Nie „Sie“ oder „Ihr“, auch nicht als Fürwort am Satzanfang | `ultar-i18n-check`, Tests für Handbuch, Store-Texte und Office |
| Deutsch | „Verwalter“, nie „Administrator“ | ebenso |
| Arabisch | Knöpfe, Schalter und Menüpunkte als Verbalnomen: طباعة، إضافة، اتصال، رفض، إعادة المحاولة | Durchsicht |
| Arabisch | Anweisungen und Suchfelder als Befehl an eine Person: اختر، أدخل، ابحث في … Keine Mehrzahl, kein „يرجى“ | Durchsicht |

Muss ein deutscher Text eines dieser Wörter benutzen (Zitat, Name, fremdes Programm), steht der Grund direkt darüber im Katalog:
`# Wortwahl: Grund`.

## Prüfungen in der CI

`tools/ci/betroffen.py` wählt aus den geänderten Dateien die nötigen Jobs. „CI result“ fasst sie zusammen und ist Pflicht für `main`.

| Job in `.github/workflows/ci.yml` | Prüft |
|---|---|
| `gate` | Format, Regeln, Dokumente, Sperren der Veröffentlichung; läuft immer |
| `test` | Clippy, auch für Kern, Lader und Treiberkisten (`tools/ci/kern-clippy.sh`); Tests, Sprachkataloge |
| `own-crates` | Teile außerhalb des Arbeitsbereichs, mit Clippy (`tools/ci/eigene-kisten.sh`): Konto-Server, Browserkern, Paketbauer; dazu der Dienst der Sprachmodelle |
| `kernel`, `kernel-teile` | Kern in QEMU: Treiber, Rechte, Zellen, Startkette, Angriffe |
| `installer` | grafische Installation von Anfang bis Ende |
| `vmware-input` | Abbild mit nachgebildeter Eingabe bedienen |
| `apps-kern` | jede System-App auf dem Ultar-Kern |
| `design-conformance` | Umsetzung gegen Entwürfe |
| `supply-chain`, `sign-chain-staging` | Lizenzen, Meldungen, SBOM; Signierkette mit Wegwerfschlüsseln |
| `static-aarch64` | statischer Bau für ARM |
| `reproducible`, `reproducible-image` | bitgleiche Bauten |
| `fuzz` | Clippy des Fuzz-Projekts, Zufallseingaben gegen Parser, 19 Ziele (`tools/fuzz`); nachts länger, gefundene Eingaben laufen danach immer mit |

Weitere Workflows: `stabilitaet.yml` (nachts fünf Wiederholungen), `gegenprobe.yml` (sonntags: jedes Tor des Kerns muss auf einen
eingebauten Fehler rot werden), `android-kern.yml` (von Hand: Android-App auf dem Kern in QEMU), `ui-budgets.yml` (Zeiten je Bild: Baukasten, Tabelle),
`vergleich.yml` (gleicher Angriff auf Ultar und Ubuntu), `deliver.yml` und `release.yml` ([LIEFERUNG.md](LIEFERUNG.md)).

Wird die CI rot: zuerst das Protokoll des Jobs lesen, dann den Test lokal mit demselben Skript wiederholen. Scheitert schon „checkout“,
liegen Reste eines abgebrochenen Laufs auf dem eigenen Läufer.

## Belegstufen

| Stufe | Bedeutung |
|---|---|
| Gerät | auf dem Referenzgerät gelaufen, mit Datum und Abbild |
| QEMU | im Emulator oder in der CI gelaufen. „Mit dem Gerätepaket“ heißt: dieselben Dateien wie für das Gerät, aber kein Gerätelauf |
| Linux | als Test unter Linux gelaufen |
| gebaut | Code vorhanden, kein Lauf |
| unbelegt | nicht nachprüfbar |

„Läuft“ steht nie ohne Stufe und Datum. Widerspricht ein Dokument dem Code, gilt der Code, und das Dokument wird berichtigt.

## Häufige Aufgaben

| Aufgabe | Einstieg |
|---|---|
| Neuer Dienst | [technik/dienste-und-bus.md](technik/dienste-und-bus.md) |
| Neue App | [technik/apps.md](technik/apps.md) |
| Neuer Treiber oder neues Gerät | [technik/treiber.md](technik/treiber.md), [HARDWARE.md](HARDWARE.md) |
| Text oder Übersetzung | `apps/<app>/locales/`, `system/core/ultar-i18n/locales/`; Arabisch zuerst |
| Webseite | Quelle `tools/release/site-src/`, Bau mit `sitegen.py` |
