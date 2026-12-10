# CI – Jobauswahl nach der Änderung

Stand: 10.12.2026 · geprüft gegen `main` b9e718fd5 (Zweig `claude/project-thread-sda9en`) · Beleg: Linux (Selbsttest von `tools/ci/betroffen.py`, 30 zusammengeführte Pull Requests nachgerechnet, `actionlint` 1.7.12; PR #73: `gate` mit Selbsttest und Auswahl-Job auf GitHub grün, Lauf 48580919063)

## Zweck

Die CI (`.github/workflows/ci.yml`) startet nur die Jobs, die eine Änderung erreichen kann. Vorher lief jeder Pull
Request mit allen Jobs (zehn, seit `apps-kern` elf), auch ein reiner Webseiten- oder Doku-Stand (#66): rund 80 Minuten
und so viele belegte Runner-Plätze, dass andere Läufe warteten. Was übersprungen wird, läuft spätestens auf `main` und
in der Nacht.

## Aufbau

| Teil | Ort |
|---|---|
| Regeln (Bereich → Jobs), Auswertung, Selbsttest | `tools/ci/betroffen.py` |
| Job `changes` („Choose the jobs from the change“): ruft das Skript, gibt je Job `true`/`false` aus | `ci.yml` |
| Bedingung je Job: `needs: changes`, `if: needs.changes.outputs.<job> != 'false'` | `ci.yml` |
| Sammel-Job `result` („CI result“): rot, wenn ein gelaufener Job nicht bestanden hat | `ci.yml` |

Jede geänderte Datei fällt in den ersten passenden Bereich; der Bereich nennt die Jobs, die eine Änderung dort sehen
können. `gate` (Format, `ultar-check all`, `doku-check`, Veröffentlichungssperre) läuft immer und steht nicht in der Tabelle.

| Bereich | Pfade | Jobs |
|---|---|---|
| Workflow | `ci.yml`, `tools/ci/betroffen.py` | alle |
| Cargo | `Cargo.toml`, `Cargo.lock` (Wurzel), `rust-toolchain.toml`, `.cargo/`, `.gitattributes`, `tools/release/VERSION` | alle |
| Abbild-Dateien | `rootfs/` (auch README-Dateien: sie kommen ins Abbild) | alle |
| UI-Listen | `docs/ui/` (`CLICKS.md`, `ICONS.md`) | test, design, kernel (`ui-regress.sh`) |
| Tafel-Listen | `design/conformance/` | design, test |
| Design | übriges `design/` (Tokens, Tafeln) | alle |
| Doku | `docs/`, jede `*.md`, `tools/release/site/`, `tools/release/site-src/`, `tools/doku-check.py`, `.gitignore`, `.github/dependabot.yml`, andere Workflows | keiner |
| Regeln | `tools/ultar-check/`, `tools/check-baseline.toml`, `tools/check-layers.toml`, `tools/budgets.toml` | test, static |
| Lieferkette | `deny.toml`, `tools/ci/lieferkette.py` | supply-chain |
| Reproduzierbar | `tools/ci/reproduzierbar.sh` | reproducible |
| Design-Werkzeug | `tools/design-conformance/` | design |
| Signierdienst | `server/ultar-signd/` | sign-chain-staging |
| Crate | Ordner eines Workspace-Mitglieds (`Cargo.toml` `members`) | test, design, static, sign-chain-staging, reproducible, QEMU-Gruppe; dazu supply-chain, wenn dessen `Cargo.toml` geändert ist |
| Kern | `kernel/`, `drivers/`, `scripts/build-kern.sh`, `scripts/build-loader.sh` | QEMU-Gruppe, test, reproducible |
| Kern-Test | `tools/kern-test/` (ohne `ab-agent`, das ist ein Crate) | QEMU-Gruppe, sign-chain-staging |
| VM | `tools/vm/` | QEMU-Gruppe, test, sign-chain-staging |
| unbekannt | alles andere (z. B. `assets/`, `tools/release/`, `scripts/` sonst, `server/` sonst) | alle |

QEMU-Gruppe = `kernel`, `installer`, `vmware-input`, `apps-kern`. Wer welche Datei liest, ist am Code geprüft
(10.12.2026): `ultar-init` liest in Tests `kernel/ultar-kern/src` und `tools/vm/make-vmware.sh`, `ultar-mobile`
`tools/vm/system-apps.sh`, `ultar-driverpkg` `drivers/manifests`, `ultar-desktop` `docs/ui/CLICKS.md`,
`static_checks.py` `docs/ui/ICONS.md`; `sign-chain-staging.sh` ruft `tools/kern-test/gptimg.py` und
`tools/vm/vmware-vm.py`, baut aber keinen Kern; `reproduzierbar.sh` nutzt `tools/vm` nur im Teil `abbild` (nicht in der CI).

## Verhalten und Grenzen

- **Pull Request:** bewertet wird der ganze Pull Request gegen `main` – der Merge-Commit gegen seinen ersten Elternteil
  (`--basis HEAD^1`). Ein späterer reiner Doku-Push in einen Pull Request mit Code ändert daran nichts.
- **Push auf `main`:** grob – nur Doku geändert → nur `gate`; sonst alle Jobs (Vergleich mit `github.event.before`).
  Jeder Code-Stand von `main` wird also vollständig geprüft; was im Pull Request übersprungen wurde, läuft hier.
- **Nacht (02:17 UTC) und „Run workflow“:** alle Jobs, ohne Vergleich – fängt Änderungen außerhalb des Repos
  (Sicherheitsmeldungen zu Crates, Paketspiegel).
- **Fail-open:** unbekannter Pfad, nicht lesbare Basis (neuer Zweig, `000…`), fehlende Ausgabe oder ein Fehler im
  Skript → der Job läuft. Scheitert `changes` selbst, werden die Jobs übersprungen und `CI result` ist rot.
- **Übersprungen = bestanden:** GitHub wertet einen per `if` übersprungenen Job als erfolgreich. `CI result` läuft
  mit `always()` und ist rot bei `failure` oder `cancelled` irgendeines Jobs. Seit 10.12.2026
  verlangt der Branch-Schutz von `main` genau diesen einen Check (Quelle GitHub Actions, „up to date“ aus, Admins
  dürfen vorbei; setzt nur der Inhaber).
- **Grenze – Code-PRs:** die QEMU-Gruppe ist nicht teilbar (`ci.sh` prüft das ganze System vom Kern bis zu den Apps),
  darum braucht jede Änderung an Kern, Treibern, Diensten oder Apps weiter die Dauer des längsten Jobs. Gemessen im
  Lauf 48555312641 (10.12.2026, `main`): kernel 78 min (davon AB-TEST 17, PANIK-TEST 7), vmware-input 75 min (Bau rund
  35, dann vier Durchgänge je rund 10), test 30, installer 14, design 12, reproducible 5, die übrigen je 1–2 min.
  Gewinn heute: Doku- und Webseitenstände (rund 2 statt 80 Minuten), Werkzeug-Änderungen, und je Kern-PR drei bis fünf
  Jobs weniger auf den gemeinsamen Runner-Plätzen. Nächster Hebel: OFFEN-PLAN 1.11.
- **Grenze – Vertrauen:** die Auswahl trifft das Skript aus dem Pull Request selbst; ein Pull Request kann seine
  eigene CI ändern (wie vorher auch `ci.yml`). Schutz ist die Durchsicht und der volle Lauf auf `main`.
- **Grenze – neue Lesewege:** liest Code künftig Dateien eines anderen Bereichs (z. B. ein Test unter `apps/` eine
  Datei unter `tools/kern-test/`), muss die Tabelle nachgezogen werden; sonst fällt es erst auf `main` auf.

## Prüfung

- `python3 tools/ci/betroffen.py --selbsttest` (Schritt im Job `gate`) – 22 Fälle (darunter #66, #71, #56, #49, #68) und jeder
  Workspace-Ordner fällt in den Bereich „Crate“: `BETROFFEN-SELBSTTEST: ALLES OK` (10.12.2026).
- `python3 tools/ci/betroffen.py --dateien <pfad>…` zeigt die Auswahl für beliebige Pfade.
- Nachgerechnet an den Merge-Commits von #40–#69 (10.12.2026): nur `gate` bei #40, #65, #66, #69; sieben von zehn
  Jobs bei #54, #56 (Kern); fünf bei #68 (Doku + `apps-e2e.sh`); alle bei Lockdatei-Updates (#48–#63).
- `actionlint` 1.7.12 mit shellcheck: keine neuen Befunde (die vier Hinweise SC2086 stehen unverändert in `test`
  und `static-aarch64`).

## Offen

OFFEN-PLAN 1.11.

## Verlauf

- 10.12.2026: Jobauswahl nach Bereichen, Sammel-Job `CI result`, Nacht- und Handlauf (CI-1); `CI result` als
  erforderlicher Check für `main` gesetzt.
