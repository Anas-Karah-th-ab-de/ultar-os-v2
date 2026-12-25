# CI – Jobauswahl nach der Änderung

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Welle 4, Zweig `offen/w4-kette`, Basis d4c4d61d8: Tore nebeneinander, ein Bau je Rechner, kleiner Platz, Umgebung oder Code; Beleg Linux, server1, kein Lauf auf GitHub) / 23.12.2026 (PROD-1, Zweig `offen/prod-ci`, Basis `main` 3d00280d3: eigene Bau-Runner, Bauwurzel, Minuten, Zug-Ergebnis für alle Jobs; Beleg Linux, server3, kein Lauf auf GitHub) / 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Basis `main` 93c369e; Beleg der neuen Teile: Linux) / 20.12.2026 · geprüft gegen `main` b9e718fd5 (Fuzz-Ziele `bus`/`usb`/`netlink`, Zeitgrenze und Kern-Dateien `gen_xhci/hid.rs`, `rtnl.rs`, `genl.rs` der Auswahl: Zweig `offen/7.30-fuzz-bus-usb` auf `main` 728cc4b, Linux 20.12.2026; Zweig `claude/project-thread-sda9en`; Jobs `fuzz`, `reproducible-image`, `reproducible-image-compare` und die Bereiche `tools/fuzz/`, `image-tools`: Zweig `claude/project-thread-xyrk2o`, Behebungsplan 6.1/6.2, Selbsttest 33 Fälle 10.12.2026, erster CI-Lauf ausstehend) · Beleg: Linux (Selbsttest von `tools/ci/betroffen.py`, 30 zusammengeführte Pull Requests nachgerechnet, `actionlint` 1.7.12; PR #73: `gate` mit Selbsttest und Auswahl-Job auf GitHub grün, Lauf 48580919063)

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
| Liste aller QEMU-Tore, ihr Laufprogramm, ihre Bauten | `tools/kern-test/ci.sh`, `tore.py`, `vorbau.sh` |
| Zusammenzählen der Kern-Teile, Protokolle, Ergebnis-Cache | `tools/ci/kern-teile.sh`, `protokolle.sh`, `bestanden.sh` |
| Netzausfall und Werkzeuge, falscher Rechner | `tools/ci/umgebung.sh`, `bau-rechner.sh`, `tools/kern-test/runner-prep.sh` |
| Testprogramme und Fuzz-Ziele nebeneinander | `tools/ci/testlauf.sh`, `tools/fuzz/run.sh` |
| Kein Test ohne Lauf: Wächter, Kisten außerhalb des Arbeitsbereichs (Job `own-crates`) | `tools/ci/testdeckung.py`, `tools/ci/eigene-kisten.sh` |

Jede geänderte Datei fällt in den ersten passenden Bereich; der Bereich nennt die Jobs, die eine Änderung dort sehen
können. `gate` (Format, `ultar-check all`, `doku-check`, Veröffentlichungssperre) läuft immer und steht nicht in der Tabelle.

| Bereich | Pfade | Jobs |
|---|---|---|
| Workflow | `ci.yml` (nur die Jobs, deren Zeilen sich unterscheiden; Kopf oder `changes`: alle), `tools/ci/betroffen.py`, `tools/ci/umgebung.sh` | alle |
| CI-Skripte | `bestanden.sh`, `protokolle.sh`, `kern-teile.sh`, `nachweise.py`, `reste-beenden.sh` · `bau-rechner.sh` · `testlauf.sh` · Selbsttests, `zug_bestanden.py`, `letzter_erfolg.py`, `stabilitaet.py`, `minuten.py` | QEMU-Gruppe · alle übrigen · test · keiner (`gate` prüft sie) |
| Cargo | `rust-toolchain.toml`, `.cargo/`, `.gitattributes`, `tools/release/VERSION`, `scripts/baupfad.sh`, `scripts/statisch-linken*.sh`; `Cargo.toml` der Wurzel, wenn mehr als ihre Kistenlisten anders ist | alle |
| Abbild-Dateien | `rootfs/` (auch README-Dateien: sie kommen ins Abbild) | alle außer `repro_image` (reiner Inhalt) |
| UI-Listen | `docs/ui/` (`CLICKS.md`, `ICONS.md`) | test (mit `ui-regress.sh`), design |
| Tafel-Listen | `design/conformance/` | design, test |
| Design, Schriften | übriges `design/`, `assets/` | wie „Crate“; `assets/` dazu supply-chain |
| Doku | `docs/`, jede `*.md`, `tools/release/site/`, `tools/release/site-src/`, `tools/doku-check.py`, `.gitignore`, `.github/dependabot.yml`, andere Workflows | keiner |
| Regeln | `tools/ultar-check/`, `tools/check-baseline.toml`, `tools/check-layers.toml`, `tools/budgets.toml` | test, static |
| Lieferkette | `deny.toml`, `tools/ci/laufzeit_sbom.py`; `external/wpe-host/`; `tools/ultar-paketbau/` | supply-chain; dazu own-crates; dazu test, own-crates |
| Server | `server/ultraos-server/`, `server/cloud-e2e/`, `tools/ci/eigene-kisten.sh`, `tools/ci/nachts-server.sh` | own-crates |
| Lizenztexte | `tools/ci/lieferkette.py`, `tools/ci/fremdbestandteile.toml`; `LICENSE` | supply-chain, vmware, reproducible; supply-chain, vmware |
| Reproduzierbar | `tools/ci/reproduzierbar.sh`, `tools/ci/bau-wurzel.sh` | reproducible, repro_image |
| Abbild-Werkzeug | `tools/kern-test/gptimg.py` | QEMU-Gruppe, sign-chain-staging, reproducible |
| Fuzzing | `tools/fuzz/` (eigener Workspace) | fuzz |
| Angriffstest | `tools/angriffstest/` (Vergleich mit Ubuntu, Prompt; eigener Workflow `vergleich.yml`, `docs/integration/angriffstest.md`) | keiner |
| Design-Werkzeug | `tools/design-conformance/` | design |
| Signierdienst | `server/ultar-signd/` | sign-chain-staging |
| Crate | Ordner eines Workspace-Mitglieds (`Cargo.toml` `members`) | test, design, static, sign-chain-staging, reproducible, QEMU-Gruppe, own-crates (nur was seine Kisten bauen); dazu supply-chain bei dessen `Cargo.toml`, repro_image bei dessen `build.rs` |
| Kern | `kernel/`, `drivers/`, `scripts/build-kern.sh`, `scripts/build-loader.sh` | QEMU-Gruppe, test, reproducible |
| Kern-Test | `tools/kern-test/` (ohne `ab-agent`, das ist ein Crate) | QEMU-Gruppe, sign-chain-staging |
| VM, Wörterbücher, Schriftpakete, BusyBox, Modelle | `tools/vm/` · `tools/rechtschreibung/` · `scripts/font-packs.sh`, `scripts/locale-packs.sh` · `scripts/static-busybox.sh` · `ocr/` | QEMU-Gruppe, test, sign-chain-staging, reproducible (die kleineren davon nur ihr Teil) |
| Auslieferung | `tools/release/` · `check-kern-*.sh`, `check-loader.sh` · `esp-park.py` · `tools/secureboot/` · `tools/foreign/` · `external/ibis-office/` · `tools/werkstatt/` · `tools/geraet-lebenszyklus/` | sign-chain-staging, test · QEMU-Gruppe, sign-chain-staging, reproducible · kernel, installer, sign-chain-staging · sign-chain-staging, kernel · kernel, sign-chain-staging · test · test · installer |
| von Hand | Werkzeuge für Geräte, Entwickler und eigene Workflows, die kein Job liest (Liste „by hand“ in `betroffen.py`) | keiner |
| unbekannt | alles andere | alle |

QEMU-Gruppe = `kernel`, `installer`, `vmware-input`, `apps-kern`. Wer welche Datei liest, ist am Code geprüft
(10.12.2026): `ultar-init` liest in Tests `kernel/ultar-kern/src` und `tools/vm/make-vmware.sh`, `ultar-mobile`
`tools/vm/system-apps.sh`, `ultar-driverpkg` `drivers/manifests`, `ultar-desktop` `docs/ui/CLICKS.md`,
`static_checks.py` `docs/ui/ICONS.md`; `sign-chain-staging.sh` ruft `tools/kern-test/gptimg.py` und
`tools/vm/vmware-vm.py`, baut aber keinen Kern; `reproduzierbar.sh` nutzt `tools/vm` im Teil `abbild`.

Bis zum 24.12.2026 zählten die Zeilen „Auslieferung“, „von Hand“, `assets/` und `ocr/` als unbekannt, und `ci.yml` startete als Ganzes jeden
Job: von den letzten sieben Zügen lief `repro_image` in fünf, nach den neuen Regeln in vier (je einmal wegen fremder Pakete, `reproduzierbar.sh`,
`bau-wurzel.sh` und `betroffen.py` selbst; nachgerechnet an den Merge-Commits).

Zusätzlich (seit 10.12.2026): eine Änderung an einer Kiste, die die Fuzz-Ziele bauen (Pfadabhängigkeiten von
`tools/fuzz`, dazu `ext4.rs`, `ext4/`, `le.rs`, `drivers/gen_xhci/hid.rs`, `rtnl.rs` und `genl.rs` des Kerns), wählt in jedem Bereich auch `fuzz`. `repro_image`
(Jobs `reproducible-image` auf drei Runnern und `reproducible-image-compare`, `integration/release.md`) läuft im Zug
nur bei dem, was ein Rechner allein nicht beurteilen kann (seit 24.12.2026): Werkzeugkette und Bauweg, `reproduzierbar.sh`, `bau-wurzel.sh`,
neue oder andere Pakete von Dritten in `Cargo.lock`, `build.rs` einer Kiste, Unbekanntes. Was eine Zeile in `tools/vm/` oder eine neue
Abhängigkeit zwischen eigenen Kisten brechen kann, zeigt ein Rechner: `reproducible` baut Kern, Lader und sechs Programme doppelt und im
Zug auch die Schritte des Abbilds doppelt (aus den Programmen, die die QEMU-Jobs prüfen). Auf `main`, nachts und von Hand läuft
`repro_image` immer; ein Release verlangt grüne Nächte.

**Fuzz-Job** (`fuzz`, „Fuzzing (cargo-fuzz, coverage-guided)“, Behebungsplan 6.1, SECURITY-AUDIT K-10): `tools/fuzz`
ist ein eigenes cargo-fuzz-Projekt (libFuzzer, `nightly-2026-12-01`, cargo-fuzz 0.13.2) mit zwölf Zielen auf den
Parsern, die fremde Bytes lesen: ext4 des Kerns (unverändert über `tools/fuzz/kern`), exFAT, NTFS, LVM, Lader (GPT,
Slot-Tabelle, Startabbild), Verity, App-Pakete, Netzprotokolle, RAR, seit 20.12.2026 (FUZZ-1, OFFEN-PLAN 7.30 b) das
Routing des Systembusses (`ultar-bus` mit Feature `fuzzing`, nur hier gebaut) und USB (`ultar-usbtreiber`, `ultar-uac`,
HID-Leser des Kerns) und Netlink des Kerns (`rtnl.rs`, `genl.rs` mit nl80211, über Ersatzteile in `tools/fuzz/kern`) (Tabelle in `tools/fuzz/src/lib.rs`). Zeitgrenze des Jobs 85 min (12 × 300 s nachts und der Bau). Lokal:
`rustup toolchain install nightly-2026-12-01 --profile minimal`, `cargo install cargo-fuzz --version 0.13.2 --locked`,
dann `bash tools/fuzz/run.sh [ziel …]`; Variablen `FUZZ_SECONDS` (Vorgabe 60 s je Ziel), `FUZZ_TIMEOUT`, `FUZZ_OUT`
(Vorgabe `out/fuzz`: Korpus, Funde, Protokolle, `summary.txt`). Ein Fund beendet das Skript mit 1 und nennt Eingabe und
Panikort; die Eingabe eines behobenen Funds kommt nach `tools/fuzz/regressions/<ziel>/`, Harness-Test und jeder Lauf
spielen sie erneut ab. In der CI: Harness-Tests, dann `run.sh` mit 60 s je Ziel, nachts 300 s; Werkzeuge, Bau und
Korpus im Cache, Artefakt `fuzz` (30 Tage). Beim Aufbau am 10.12.2026 fand er 5 Fehler (ext4 des Kerns ×3, NTFS ×2;
dazu beim Lesen LVM und Verity), alle behoben. FAT32 des Kerns (`try_fat` in `fs.rs`) ist nicht host-baubar und nicht
gefuzzt. In `tools/fuzz` nur `cargo fmt` ohne `--all` (sonst wird Kern-Code umformatiert).

### Tore (seit 24.12.2026)

`tools/kern-test/ci.sh` ist die Tabelle aller QEMU-Tore, eine Zeile je Tor: `tor NAME SEKUNDEN [Optionen] -- Befehl` (Optionen: Kopf von
`tore.py`). Fünf Jobs sind Läufe dieser Tabelle: `kernel-teile` (`KERN_TEIL=1..5`), `installer`, `vmware-input` (`--lauf eingabe`), `apps-kern` (`--lauf apps`),
im Job `test` `--lauf test`. `ci.sh --tor NAME…` fährt einzelne Tore, `--liste` und `--plan` zeigen Tabelle und Aufteilung.

- **Nebeneinander:** ein Job fährt mehrere Tore zugleich (fünf ab 16 Prozessoren, drei ab zehn, zwei ab sechs, höchstens eins je 6 GiB freiem Speicher;
  `KERN_NEBEN`, Variable `ULTAR_KERN_NEBEN`). Jedes hat ein eigenes Testabbild (`$IMG`), einen eigenen `$TMPDIR` und ein eigenes Protokoll; ein Tor mit
  `allein` misst Zeit und läuft zuletzt, wenn sonst nichts läuft.
- **Fünf gleich lange Teile:** `tore.py` verteilt nach den Sekunden der Tabelle, auf jedem Rechner gleich; der Sammel-Job nennt Tore, deren Dauer von der
  Tabelle stark abweicht.
- **Vorbau:** Kern, Lader, sieben Laborkerne, alle Programme, VMware-Abbild, Linux- und Windows-Bereich baut `vorbau.sh` je einmal, nebeneinander. Mit `ULTAR_VORBAU_LAGER`
  (eigene Runner: `~/.cache/ultar-ci-vorbau`) liegen die Stücke je Rechner unter dem Quellbaum und den Werkzeugen; der nächste Job nimmt sie nach
  Vergleich der SHA-256-Liste, ein zweiter, der dasselbe will, wartet statt zu bauen. Vier Bäume bleiben liegen. Die Programme bauen in drei
  Zielordnern nebeneinander (Abbild, Prüfprogramme, Programme für den Rechner selbst): nacheinander waren es 14 Minuten je Rechner. Scheitert ein
  Stück, stehen die Fehler des Übersetzers vorn, nicht das Ende der Ausgabe.
- **Kein stilles Überspringen:** in der CI ist rot, wem ein Werkzeug fehlt, wer einen Teil von sich überspringt (`skip`, außer mit `darf=` benannt), wer
  ohne Urteilszeile endet, und in voller Tiefe wer abgeschaltet ist. `TORE: … gelaufen, … ausgelassen, … nicht gelaufen` zählt je Job;
  `kern-teile.sh` prüft über alle Teile, dass jedes Tor genau einmal gelaufen ist, und fehlt das Protokoll eines Teils, ist es rot. Vorher sagte ein
  fehlendes Werkzeug nur „skip“: `STICK-SCHREIBEN` und `FREMD-PLATTEN` liefen nie, `SEAL-E2E` nie ganz, `APPS-FUNKTION` in keinem Job.
- **Neues Tor:** eine Zeile. Ein Skript in `tools/kern-test/`, das kein Tor hat und das niemand ruft, meldet der Selbsttest
  (`tore.py --selbsttest`), bis es ein Tor oder in `tore_test.py` einen Grund hat.

### Gegenproben

Ein grünes Tor sagt nur etwas, wenn es bei einem Fehler rot wird. `tools/kern-test/gegenproben.toml` kennt je Tor einen Fehler: eine Zeile im
Quelltext, was sie kaputt macht, und die Worte, mit denen das Tor rot werden muss. `gegenprobe.py --lauf [TOR…]` baut jeden in eine Kopie der Quellen
(Kern, Treiber, Lader: nebeneinander in eigenen Kopien; Programme: nacheinander im Arbeitsordner, danach zurückgestellt), fährt das Tor und ist rot, wenn
eines grün blieb oder aus einem anderen Grund rot war. Der Ablauf `gegenprobe.yml` fährt alle einmal in der Woche (Sonntag 06:23 UTC), nie ein Zug;
Protokolle unter `gegenprobe/<TOR>/ausgabe.txt`. Passt eine Zeile nicht mehr zum Quelltext oder hat ein neues Tor keinen Fehler, warnt der Job `gate`
(`--pruefen`); der Wochenlauf ist damit rot. Ein neues Tor bekommt seinen Fehler mit in die Liste.

### Umgebung oder Code

- **Netz:** was von außen lädt (Ubuntu-Pakete, Rust, Linux-Bereich, Bauwurzel, Playwright), läuft über `mit_wiederholung` (`umgebung.sh`): scheitert es und
  antwortet die Gegenstelle nicht, vier Versuche mit wachsender Pause, dann Code 75 und `UMGEBUNG: … nicht zu laden`. Antwortet sie, gilt der Fehler sofort als
  der eigene. Was der Rechner schon hat (Rust, Pakete), lädt niemand mehr.
- **Tore:** scheitert eines an der Umgebung (75, Ladefehler im Protokoll, unter 1 GiB frei, KVM weg), läuft es einmal neu; scheitert es wieder, steht
  `FAIL NAME: UMGEBUNG, nicht der Code: …` da. Rot ist es trotzdem. `stabilitaet.py` zählt solche Läufe in einer eigenen Spalte.
- **Zeitmaße:** „Frame budgets“ läuft über `messen` (`umgebung.sh`): rot neben anderer Arbeit (Last über der Hälfte der Prozessoren) heißt warten und noch einmal
  messen, dreimal höchstens, dann 75 und `UMGEBUNG: … kein Urteil über den Code`; rot auf einem ruhigen Rechner gilt sofort. Die Grenzen (8 und 16 ms) sind
  unverändert. Anlass: Lauf 51703965365, dasselbe Bild 5, 9 und 13 ms bei Last 40 auf 16 Prozessoren.
- **Falscher Runner:** `runner-prep.sh` prüft zuerst Betriebssystem, KVM und `sudo`, `bau-rechner.sh` den Signierrechner; die Meldung „Falscher Runner für diesen
  Job“ mit Rechner und Grund steht nach Sekunden da, vor jeder Installation.

### Ein roter Lauf nennt alles (seit 25.12.2026)

Jede weitere Runde kostet einen Zug rund eine Stunde; darum hört ein Lauf nicht beim ersten Fehler auf.

- `gate` und `test` fahren jeden Schritt, auch hinter einem roten.
- Clippy sieht alle Kisten: `CARGO_BUILD_WARNINGS=deny` mit `--keep-going` statt `-D warnings`. Vorher endete der Lauf bei den ersten Kisten mit einem
  Hinweis, und alles, was sie braucht, blieb ungeprüft (Lauf 51703965456: vier Stellen gezeigt, sieben gab es).
- `testlauf.sh`: übersetzt eine Kiste nicht, startet `cargo test` keinen einzigen Test. Jetzt stehen dann alle Übersetzungsfehler da, und die Tests der
  übrigen Kisten laufen; was die kaputte braucht, steht als `not tested, it needs …` rot dabei.

- **Lock-Dateien:** `tools/ci/sperrdateien.sh` (Job `gate`) verlangt, dass jede `Cargo.lock` des Baums zu ihrer `Cargo.toml` und den Kisten daneben passt. Eine neue
  Abhängigkeit einer gemeinsamen Kiste ändert auch die Dateien der Arbeitsbereiche außerhalb (Browser-Engine, Server, Kern, Fuzzing); vergessen fiel das erst in
  späteren Jobs auf, nacheinander.

### Protokolle

`tools/ci/protokolle.sh` sammelt sie für das Artefakt (14 Tage). Ein rotes Tor liegt vollständig unter `tore/<TOR>/`: `ausgabe.txt` und
`protokolle/` mit allem, was sein Skript geschrieben hat, auch wenn es seinen Arbeitsordner löscht (`tor-shim/rm`), nur eine Datei aus `mktemp` ohne Endung hat oder abgebrochen wurde. `tore/ergebnis.json` nennt je
Tor Zustand, Grund und Dauer. Ein grüner Job kürzt jede Datei auf ihre letzten 4 MiB.

### Kleiner Platz

Kurze Jobs (`gate`, `changes`, `supply-chain`, `static-aarch64`, Vergleich, `kernel`, `result`, „Frame budgets“) warten nie hinter langen Bauten. Sie laufen auf
`ULTAR_KLEIN_RUNNER`, ohne diese Variable auf `ULTAR_BAU_RUNNER`; lange Bauten nehmen `ULTAR_BAU_RUNNER` nur, wenn die kurzen einen eigenen Platz haben, sonst
`ULTAR_NETZ_RUNNER`. `tools/ci/binaerdateien.py` hält die Liste der kurzen Jobs und ist rot, wenn ein anderer dort landet. Anlass (24.12.2026): `changes` hatte bis
749 s gewartet, die Zusammenfassung `kernel` bis 5029 s; der A/B-Vergleich der Oberfläche belegte bei jedem Push beide Bau-Runner und läuft
seitdem nur nachts, von Hand oder mit dem Label `ci-ab`.

Ein eigener Runner dafür auf server1 (freiwillig, Inhaber; im Modell wird der Zug damit rund zehn Minuten kürzer, weil die langen Bauten
dann einen dritten und vierten Platz haben):

```
mkdir ~/actions-runner-klein && cd ~/actions-runner-klein && tar xf <Paket der anderen Runner>
./config.sh --url <Adresse des Repositorys> --token <Einstellungen → Actions → Runners> --name server1-klein --labels ultar-klein --unattended
sudo ./svc.sh install && sudo ./svc.sh start
gh variable set ULTAR_KLEIN_RUNNER --body '["self-hosted","ultar-klein"]'     # erst, wenn er „Idle“ zeigt
```

### Testprogramme nebeneinander

`tools/ci/testlauf.sh` ruft `cargo test` unverändert auf, aber cargo startet jedes Testprogramm über ein Zwischenprogramm
(`CARGO_TARGET_<Ziel>_RUNNER`), das es im Hintergrund laufen lässt: ein Programm je drei Prozessoren zugleich, mit Ordner und Umgebung wie immer. Ein rotes läuft
danach einmal allein, so wie früher jedes lief; scheitert es dort, ist der Job rot, sonst steht es als Warnung da. Doku-Tests laufen wie bisher.
Die Fuzz-Ziele laufen ebenso nebeneinander, jedes mit seiner vollen Zeit.

### Kein Test ohne Lauf (seit 25.12.2026)

Rund 500 Tests standen im Repository und liefen in keinem Job: `drivers/kernel/{exfat,ntfs,iwl-pcie}` (22; die Liste im Tor KISTEN
war von Hand geführt), Tests in den Quellen des Kerns (18; der Kern wird für die Firmware gebaut und hat keine eigenen Testläufe,
zwei ließen sich nicht einmal übersetzen), `server/ultraos-server` (338), `server/cloud-e2e` (26; die Sperrdatei passte nicht mehr),
`external/wpe-host` (49), `tools/ultar-paketbau` (13), `ultar-llm` (30) und `ultar-modelpack` mit dem Merkmal `net` (3).

- Das Tor KISTEN nimmt jeden Ordner unter `drivers/kernel`.
- `tools/fuzz/kern` nimmt Kernquellen mit eigenen Tests unverändert auf (`devices.rs`); der Job `fuzz` fährt sie.
- Den Rest fährt der Job `own-crates` mit `tools/ci/eigene-kisten.sh`, wenn eine Änderung seine Kisten oder ihre
  Pfad-Abhängigkeiten trifft, und nachts. Nachts fährt er danach `tools/ci/nachts-server.sh`: Ausrollen, Sicherung und Wache
  des Kontoservers (`deploy/test-betrieb.sh`) und die Störprüfung des Verbunds gegen ihn (`tools/verbund-chaos/chaos.sh`,
  zusammen rund acht Minuten; Netzräume ohne root, wo der Rechner das zulässt, sonst über `sudo -n`).
- `tools/ci/testdeckung.py` (Job `gate`) ordnet jeden `#[test]` einem Lauf zu und ist rot, wenn einer übrig bleibt, auch bei
  `--exclude` und bei Merkmalen, die kein Lauf einschaltet. Mit `#[ignore]` abgeschaltete Tests (21, alle mit Grund: Netz, root,
  Messung, Dauer) zählen nicht dazu.

### Minutenverbrauch und eigene Bau-Runner (PROD-1, 23.12.2026)

Das Repository ist seit dem 23.12.2026 privat: Jobs auf GitHubs Rechnern verbrauchen die Freimenge (GitHub Free: 2000
Minuten im Monat, je Job aufgerundet, Windows zählt doppelt; Artefakte 500 MB; bei erschöpfter Menge ohne Zahlungsmittel starten sie nicht
mehr). Ein gehosteter Rechner hat für ein privates Repository 2 statt 4 Prozessoren; Bauten dauern dort etwa doppelt so
lang. Eigene Runner sind frei. `python3 tools/ci/minuten.py [--tage N]` misst aus den Läufen je Art und Job, rechnet
auf 30 Tage hoch und nennt den Platz der Artefakte (Ende mit 1 über 2000); Selbsttest im Job `gate`.

| Variable (Inhaber, Einstellungen → Actions → Variables) | Wirkung | ohne sie |
|---|---|---|
| `ULTAR_BAU_RUNNER` (z. B. `["self-hosted","ultar-bau"]`) | die kurzen Jobs („Kleiner Platz“); mit `ULTAR_KLEIN_RUNNER` stattdessen die langen Bauten | gehostet |
| `ULTAR_KLEIN_RUNNER` (z. B. `["self-hosted","ultar-klein"]`) | die kurzen Jobs | `ULTAR_BAU_RUNNER` |
| `ULTAR_NETZ_RUNNER` (z. B. `["self-hosted","ultar-netz"]`) | `vergleich.yml`; ohne `ULTAR_KLEIN_RUNNER` auch die langen Bauten (Tests, Fuzzing, Signierkette, Design, Reproduzierbarkeit, Nachtlauf, A/B). Nie der Signierrechner | `ULTAR_BAU_RUNNER` |
| `ULTAR_KERN_NEBEN` | Tore, die ein QEMU-Job zugleich fährt | nach Prozessoren und Speicher |
| `ULTAR_BAU2_RUNNER` (z. B. `["self-hosted","ultar-bau2"]`) | Bauer b des Abbilds, muss ein **anderer Rechner** sein | gehostet |
| `ULTAR_STABIL_RUNNER` | `stabilitaet.yml` (sonst der Platz der langen Bauten) | nach Plan gar nicht: die Nacht zählt als nicht gemessen und ist rot; „Run workflow“ läuft gehostet |
| `ULTAR_QEMU_RUNNER` | QEMU-Jobs, Teile von Ultar Office | gehostet |

- **Vor dem Auschecken:** Der Nachtlauf (`stabilitaet.yml`) fährt die Kernkette auch auf den Bau-Runnern und baut
  `out/foreign-linux` als root. Jeder Job auf eigenen Runnern übernimmt solche Dateien deshalb in einem Schritt **vor**
  `actions/checkout`; danach reicht es nicht, weil das Auschecken ohne `.git` alles löscht, auch mit `clean: false`
  (24.12.2026: dadurch fast alle Bau-Jobs rot).
- **Nicht auf dem Signierrechner:** der erste Schritt jedes Bau-Jobs (`tools/ci/bau-rechner.sh`) bricht ab, wenn der Rechner
  den Signierdienst oder seinen Schlüsselordner trägt. Das Label `qemu-8` taugt darum nicht für `ULTAR_BAU_RUNNER`: es liegt
  auch auf den Runnern des Signierrechners. Dort läuft nichts Zusätzliches.
- **Eigene Instanz:** ein Runner fährt einen Job zur Zeit; darum die zwei Plätze („Kleiner Platz“).
- **Was der Rechner braucht:** `git gh curl unzip python3 gcc rustup`, `sudo -n` oder vorab installiert: `build-essential
  binutils clang pkg-config file python3-venv python3-cryptography mmdebstrap ubuntu-keyring mtools dosfstools qemu-utils
  e2fsprogs xz-utils sbsigntool openssl osslsigncode`. Der Design-Abgleich holt Chromium über Playwright in den Ordner des Benutzers.
- **Rückfall:** Variable löschen, dann laufen die Jobs wieder gehostet (und kosten Minuten).
- **Auf `main` nichts doppelt:** ergibt der Merge eines Zugs genau dessen Quellbaum, startet `changes` keinen der Jobs
  `test`, `design`, `static`, `sign_chain`, `reproducible`, `repro_image`, `fuzz`, der im Zug bestanden hat
  (`zug_bestanden.py --jobs`, `betroffen.py --bestanden`); `letzter_erfolg.py` zählt sie an diesem Commit als bestanden. Die QEMU-Jobs
  starten weiter und nehmen den Treffer im ersten Schritt (das Release-Tor will den Job `Ultar kernel in QEMU` im
  `main`-Lauf selbst sehen), `supply_chain` läuft immer (Sicherheitsmeldungen ändern sich ohne Änderung am Baum). Ein
  Fehler der Abfrage startet alles.
- **`repro_image` nur im Zug**, auf `main`, nachts und mit `ci-qemu`/`ci-voll` – wie die QEMU-Jobs; der einzelne Pull
  Request baut Kern, Lader und sechs Programme doppelt (`reproducible`).
- **Artefakte:** gemessen am 23.12.2026 lagen 28,8 GB, davon 26 GB die Dateien der beiden Abbild-Bauer und 2,2 GB der
  Fuzz-Korpus. Beide werden nicht mehr hochgeladen (Dateien nur bei „Run workflow“ oder Label `ci-repro-dateien`; eigene Bauer behalten
  ihre letzten drei unter `~/.cache/ultar-repro/<Lauf>-<Bauer>`); die Listen, Funde und Protokolle bleiben.

Gemessen 16.–23.12.2026 (449 Läufe), auf 30 Tage hochgerechnet; „nachher“ sind dieselben Läufe nach den neuen Regeln
gerechnet, nicht gemessen:

| Lauf | vorher (min/30 Tage) | nachher mit den Variablen | nachher ohne Variablen |
|---|---|---|---|
| Pull Requests | 41 250 | 0 | 37 470 |
| `main` | 17 516 | 0 | 1 371 |
| `stabilitaet.yml` (vier Nächte in der Woche der Messung; jede Nacht: rund 18 000) | 12 990 | 0 | 0 (Nacht fehlt) |
| Merge-Züge | 3 253 | 0 | 6 261 (2 Prozessoren) |
| Nacht und von Hand | 2 665 | rund 215 (sonntags Bauer b und c bei GitHub) | 5 185 |
| `ui-budgets.yml` | 1 054 | 0 | 1 054 |
| Lieferungen und `release.yml` (22 Läufe in der Woche) | 2 815 | 1 630 (Bau gehostet, 1,5-fach) | 1 630 |
| **zusammen** | **81 544** | **rund 1 850** (bei vier bis acht Lieferungen im Monat rund 600) | 52 970 |

Ohne die Variablen reicht die Freimenge also auch nach dem Umbau nicht.

### Bauwurzel: das Abbild auf zwei verschiedenen Rechnern

`tools/ci/bau-wurzel.sh` legt mit `mmdebstrap` ein Ubuntu 24.04 mit festen Paketständen an (`snapshot.ubuntu.com`, Zeitpunkt im
Skript, Signatur des Ubuntu-Archivs geprüft) und führt darin den Bau aus: eigene Namensräume, eigenes `/tmp`, der Benutzer des
Runners. Bauer a und b bauen so mit derselben C-Bibliothek und denselben Abbild-Werkzeugen, auch wenn ihre Rechner
verschiedene Ubuntu-Fassungen haben (server3: 26.10); vorher ging der Vergleich nur zwischen zwei gleichen gehosteten
Rechnern und hing an deren Abbildstand.

Zwei Umgebungen bleiben es, denn was die Bauwurzel nicht festlegt, ist genau das, was nicht durchschlagen darf: Rechner,
Prozessor, laufender Kern, Last, dazu je Variante Ordner, umask, Zeitzone, Sprache, `CARGO_HOME` und Dateizeiten. Jede
Liste nennt ihren Rechner (`# rechner`, ein Kürzel der Rechnerkennung), und `--vergleich … --zwei-rechner` ist rot, wenn a und b
derselbe sind. Bauer c baut Kern und Lader ohne Bauwurzel im Ubuntu seines Rechners. **Sonntags** bauen b und c auf
GitHubs Rechnern (`fremd`), auch bei unverändertem `main`: sonst stünden alle Bauer unter einer Hand, und ein veränderter
eigener Rechner fiele nicht auf.

## Verhalten und Grenzen

- **Pull Request:** bewertet wird der ganze Pull Request gegen `main` – der Merge-Commit gegen seinen ersten Elternteil
  (`--basis HEAD^1`). Ein späterer reiner Doku-Push in einen Pull Request mit Code ändert daran nichts.
- **Push auf `main`:** genau wie ein Pull Request, verglichen mit dem Stand des letzten `main`-Laufs, der bestanden hat
  (seit 17.12.2026; vorher bei jedem Push alle Jobs – 220 Läufe in einer Woche).
- **Merge-Zug (seit 22.12.2026, Inhaber: testen ohne lange Wartezeit und hohen Verbrauch):** ein einzelner Pull
  Request startet keinen QEMU-Job (`kernel`, `installer`, `apps-kern`, `vmware-input`) – Format, Regeln, Clippy, Tests,
  Lieferkette, Fuzzing und Reproduzierbarkeit laufen wie bisher. Fertige Pull Requests kommen zusammen in einen Zweig
  `offen/zug-<Datum>` (jeder mit eigenem Merge-Commit, damit GitHub ihn als gemergt erkennt); dessen Pull Request läuft
  **einmal in voller Tiefe** und wird mit Merge-Commit (nicht Squash) auf `main` gebracht. Der Lauf auf `main` findet
  denselben Quellbaum im Ergebnis-Cache. Gemergt wird nur über einen Zug oder mit dem Label `ci-qemu` (QEMU-Jobs in
  schneller Tiefe) bzw. `ci-voll` (volle Tiefe); reine Doku-Änderungen brauchen beides nicht. Anlass: am 22.12. warteten
  zwölf Pull Requests (der erste über vier Stunden) auf fünf Runner, jeder mit eigenem Kern-Lauf.
- **Kein Internet in den Netz-Toren (22.12.2026):** `nettest` fragt den DNS-Server nach `localhost`; bis dahin wurde
  `USB-TREIBER` bei einem Netzausfall rot (`github.com` nicht auflösbar, Lauf 51066153034).
- **Namensdienst des Prüfrechners (25.12.2026, OFFEN-PLAN 7.35 r):** QEMU reicht die Namensfragen des Gastes an den
  Namensdienst des Wirts weiter; ist der weg (WSL, 23.12.2026, zwei Minuten), bekommt der Gast keine Antwort, ohne dass
  am Kern etwas falsch ist. `tools/kern-test/namensdienst.sh` fragt ihn während jedes Laufs alle zwei Sekunden selbst.
  Wiederholt wird **einmal**, und nur, wenn er in dieser Zeit nachweislich weg war und nichts anderes als Namensfragen
  fehlschlug; das zweite Ergebnis zählt. Genutzt von `netz-e2e.sh`, `netz-treiber.sh`, `usb-treiber.sh`, `usb-net-e2e.sh`.
- **Schnelle Spur (Pull Requests, seit 17.12.2026):** Ausgabe `tiefe` des Jobs `changes` – `schnell` für einen
  Pull Request, `voll` für `main`, Nacht, „Run workflow“ und einen Pull Request mit dem Label `ci-voll` (vor dem Push
  setzen oder danach „Re-run“). Schnell heißt: `kernel` ohne A/B-Startkette, Kernstopp, Secure Boot, Startbild-Signatur,
  Versiegelung, Netz-Angriffe, fremde Programme, Wine, USB-Netz und VMware-ähnliche Hardware (die Teile werden ohne sie verteilt),
  Speichergrenzen nur mit 512 MiB; `vmware-input` gar nicht (nur `main`, Nacht, „Run workflow“, `ci-voll`); Fuzzing 15 s je Ziel; die Code-Werkstatt mit echter Toolchain nur
  bei `voll`. Was die schnelle Spur auslässt, prüft der Lauf nach dem Merge. Der Ergebnis-Cache führt beide Tiefen
  getrennt; ein voller Pass gilt auch für die schnelle.
- **`reproducible` nur ohne `reproducible-image`:** läuft das Abbild auf zwei Bauern (Kern, Lader und jedes
  Programm, jede Datei verglichen), entfällt der doppelte Bau von Kern, Lader und Programmen auf einem Runner.
- **Tests auf den eigenen Runnern:** `test` (Clippy, Tests, i18n) läuft auf dem Platz der langen Bauten (bis 24.12.2026 auf jedem QEMU-Runner);
  `target/` bleibt zwischen den Läufen, kein GitHub-Cache dort. Ohne die Variablen gehostet.
- **Gruppen `ci-main` und je Pull Request `ci-pr-<nr>`** (seit 21.12.2026, Inhaber; vorher eine Gruppe `ci-pr` für
  alle Pull Requests, deren Läufe sich gegenseitig abbrachen): auf `main` (Push, Nacht, „Run workflow“) läuft der
  aktuelle Lauf zu Ende, nur der neueste wartet – ein neuerer Push ersetzt den wartenden, und weil `changes` gegen den
  letzten grünen Stand vergleicht, geht nichts verloren. Pull Requests: ein neuer Push bricht nur den Lauf desselben
  Pull Requests ab; Läufe verschiedener Pull Requests warten auf einen freien Runner.
  QEMU-Jobs eines schon abgebrochenen Laufs beenden sich im ersten Schritt (`bestanden.sh` fragt GitHub).
- **Basis je Job (Push auf `main`, seit 17.12.2026):** jeder Job vergleicht gegen den Commit seines eigenen letzten
  bestandenen `main`-Laufs (`tools/ci/letzter_erfolg.py`, die neuesten 40 Läufe). Ein Job, der bestanden hat, läuft
  nicht wieder, nur weil ein anderer Job desselben Laufs rot war. Ohne bekannten Pass, oder wenn GitHub nicht antwortet:
  die Basis des Laufs wie oben.
- **Nacht (02:17 UTC):** alle Jobs, ohne Vergleich – fängt Änderungen außerhalb des Repos (Sicherheitsmeldungen zu
  Crates, Paketspiegel) und alles, was die Auswahl übersehen hat. Ist `main` seit dem letzten bestandenen Nachtlauf
  unverändert, läuft nur `supply-chain` (Sicherheitsmeldungen). **„Run workflow“:** immer alle Jobs.
- **`Cargo.lock`:** nicht mehr als Ganzes. Die Einträge, die sich gegenüber der Basis ändern, und alles, was davon
  abhängt, ergeben die erreichten Crates des Workspaces; sie zählen wie geänderte `Cargo.toml` dieser Crates, dazu
  `supply-chain`. Ist die alte Datei nicht lesbar oder erreicht die Änderung ein Paket außerhalb des Workspaces: alle Jobs.
- **Teil-QEMU-Jobs:** `installer` und `apps-kern` bauen nur einen Teil (`PARTIAL_QEMU` in `betroffen.py`: die Pakete,
  die ihre Skripte mit `-p` nennen, die System-Apps aus `tools/vm/system-apps.sh`, Kern und Lader, mit allen
  Pfad-Abhängigkeiten). Eine Crate-Änderung außerhalb davon startet sie nicht; `kernel` und `vmware-input` prüfen das
  ganze System und laufen weiter bei jeder Crate-Änderung. Die Pakete werden bei jedem Lauf aus den Skripten gelesen.
- **Treffer über Rechner hinweg (`tools/ci/zug_bestanden.py`; für die übrigen Jobs siehe „Auf `main` nichts doppelt“):** ergibt der Merge eines Zugs (`offen/zug-*`) auf `main` genau
  dessen Quellbaum, gilt je QEMU-Job das grüne Ergebnis des Zugs, auch wenn der Runner ein anderer ist. Nachtlauf und
  „Run workflow“ prüfen weiter alles.
- **Ergebnis-Cache der QEMU-Jobs** (`tools/ci/bestanden.sh`): auf den eigenen Runnern überspringt ein QEMU-Job einen
  Quellbaum (`HEAD^{tree}`), der dort mit denselben Werkzeugen (Rust, QEMU, OVMF, Kernel des Runners) schon bestanden
  hat – typisch der Merge eines Pull Requests, dessen Baum der PR-Lauf schon geprüft hat. Merkt nur bestandene Läufe,
  nie auf gehosteten Runnern, nie nachts oder bei „Run workflow“; Einträge in `~/.cache/ultar-ci-bestanden` (30 Tage). Ein Treffer gibt die Ergebnisse
  des bestandenen Laufs mit (oder die Adresse des Zugs), damit `kern-teile.sh` alle Teile zählen kann.
- **Fail-open:** unbekannter Pfad, nicht lesbare Basis (neuer Zweig, `000…`), fehlende Ausgabe oder ein Fehler im
  Skript → der Job läuft. Scheitert `changes` selbst, werden die Jobs übersprungen und `CI result` ist rot.
- **Übersprungen = bestanden:** GitHub wertet einen per `if` übersprungenen Job als erfolgreich. `CI result` läuft
  mit `always()` und ist rot bei `failure` oder `cancelled` irgendeines Jobs. Seit 10.12.2026
  verlangt der Branch-Schutz von `main` genau diesen einen Check (Quelle GitHub Actions, „up to date“ aus, Admins
  dürfen vorbei; setzt nur der Inhaber).
- **Dauer eines Zugs:** vorher 77 bis 90 Minuten (elf volle Läufe vom 23./24.12.2026). Der erste volle Lauf des Umbaus (51703965456, 25.12.2026) brauchte 79 Minuten
  bis zum letzten Tor, unter den ungünstigsten Umständen: alle Lager und Zielordner leer, server1 mit Last 30 bis 50 durch andere Arbeit, ab der 41. Minute ein
  zweiter Lauf auf denselben Runnern. Je Job in Minuten: Kern-Tore 47 (35 davon Bau), 14, 31 (27 davon ein rotes Tor, das auf Antworten wartete), 24 und 5;
  VMware-Eingabe 38 (vorher zwei Jobs, zusammen 72), Installer 25, System-Apps 18, Abbilder 16, 46 (GitHub) und 26. Ein Zug auf gefüllten Zielordnern ist noch nicht
  gemessen; das Modell sagt 44 Minuten, mit eigenem kleinen Runner 34. Engpass sind die fünf Plätze, die sich acht QEMU-Jobs mit den langen Bauten teilen.
- **Grenze – Vertrauen:** die Auswahl trifft das Skript aus dem Pull Request selbst; ein Pull Request kann seine
  eigene CI ändern (wie vorher auch `ci.yml`). Schutz ist die Durchsicht und der volle Lauf auf `main`.
- **Grenze – neue Lesewege:** liest Code künftig Dateien eines anderen Bereichs (z. B. ein Test unter `apps/` eine
  Datei unter `tools/kern-test/`), muss die Tabelle nachgezogen werden; sonst fällt es erst auf `main` auf.

## Prüfung

- `python3 tools/ci/betroffen.py --selbsttest` (Schritt im Job `gate`) – 51 Fälle (darunter #66, #71, #56, #49, #68) und jeder
  Workspace-Ordner fällt in den Bereich „Crate“: `BETROFFEN-SELBSTTEST: ALLES OK` (Linux 25.12.2026).
- Welle 4 (24./25.12.2026, **Linux**): Selbsttests `tore.py` (116 Tore), `gegenprobe.py --pruefen` (104 Fehler, jeder übersetzt), `test-vorbau.sh`,
  `test-umgebung.sh`, `test-baupfad.sh`, `testlauf.sh`, `testdeckung.py`, `binaerdateien.py`: ohne Befund; je Selbsttest mindestens eine Gegenprobe rot.
  **QEMU** (Teile 1 bis 5 auf einem Rechner mit QEMU 11.0.3, Stand 26ef44549, dazu einzelne Tore auf server1): zeigte Tore, die seit dem Umbau
  oder durch andere Zweige rot waren; behoben sind sie in `offen/w4-kette`, Liste im Verlauf der Zweige. **Nicht gelaufen:** `gegenprobe.yml` als Ganzes.
- `python3 tools/ci/betroffen.py --dateien <pfad>…` zeigt die Auswahl für beliebige Pfade.
- Nachgerechnet an den Merge-Commits von #40–#69 (10.12.2026): nur `gate` bei #40, #65, #66, #69; sieben von zehn
  Jobs bei #54, #56 (Kern); fünf bei #68 (Doku + `apps-e2e.sh`); alle bei Lockdatei-Updates (#48–#63).
- `actionlint` 1.7.12 mit shellcheck: keine neuen Befunde (die vier Hinweise SC2086 stehen unverändert in `test`
  und `static-aarch64`).

- Stabilität (OFFEN-PLAN 7.28 b, ab 19.12.2026): Workflow `stabilitaet.yml` fährt nachts (03:41 UTC) die ganze
  Kern-Kette (`ci.sh`) fünfmal nebeneinander auf dem Kopf von `main`; `tools/ci/stabilitaet.py` zählt je Tor die
  bestandenen Läufe (Zustand stabil/wackelt/rot) und fasst die letzten Nächte zusammen; ein Tor, das nicht in jedem Lauf
  besteht, macht den Workflow rot. Selbsttest im Job `gate`. Vier Nächte seit 20.12.2026, alle rot; seit 23.12.2026 nach
  Plan nur auf eigenen Runnern. Der Zähler `release-tor.py stand` nennt die grünen Nächte in Folge (`release.md`).
- Nachweise (OFFEN-PLAN 7.30 a, ab 19.12.2026): `tools/ci/nachweise.py` im Job `gate` (jede PASS-Zeile von
  `PRE-PRODUCTION-READINESS.md` nennt ein Tor, das es gibt) und im Kern-Job bei voller Tiefe gegen die eigene Ausgabe
  (`out/ci-kern.log`): ein PASS, dessen Tor im Lauf rot war, macht den Job rot.

- PROD-1 (23.12.2026, **Linux**, server3 mit Ubuntu 26.10): Abbild in der Bauwurzel (Ubuntu 24.04)
  in Variante a und b nacheinander auf einem Rechner: 287 Einträge gleich (`REPRODUZIERBAR: ALLES OK`), Bauzeit 13 und 16
  Minuten; Kern und Lader ohne Bauwurzel mit Ubuntu 26.10 gleich denen aus der Bauwurzel (Bauer c), erst nachdem
  `reproduzierbar.sh` die Werkzeugkette von rustup erzwingt (`RUST_PAKET=0`; Ubuntus `rustc-1.97` brach ab); `--zwei-rechner` lehnt
  zwei Listen eines Rechners ab. Schritte der Jobs `gate` (ohne Format, `ultar-check`), `design-conformance` (mit
  Tafel-Zeichner), `static-aarch64`, `fuzz` (15 s je Ziel), `sign-chain-staging` (Lieferung) von Hand gelaufen. Zug-Ergebnis gegen die echte
  Historie: für den Merge e344c63cb entfallen alle sieben Jobs. **Nicht gelaufen:** ein Lauf auf GitHub, der Vergleich zweier
  verschiedener Rechner, `stabilitaet.yml` und `ui-budgets.yml` auf einem eigenen Runner.

- Unit-Tests eines einzelnen Pull Requests (OFFEN-PLAN 1.11, seit 24.12.2026): `betroffen.py` gibt mit `pakete` die Kisten aus, die
  eine Änderung erreicht: die geänderten, alle, die von ihnen abhängen (auch nur für Tests), und jede, deren Quellen einen
  geänderten Pfad oder einen Ordner oberhalb der Kisten nennen. Ändert sich außerhalb der Kisten etwas, das der Job `test`
  sieht (rootfs, Werkzeuge, Lockdatei als Ganzes), laufen alle. Zug, `main` und Nacht testen immer alles; Clippy und
  `cargo check` sehen immer den ganzen Arbeitsbereich. Beispiel: nur `apps/ultar-tasks` → 48 von 153 Kisten. Selbsttest mit
  sechs Fällen; ein Lauf auf GitHub steht aus, die gesparte Zeit ist nicht gemessen.
- Zwei Jobs in einem Arbeitsordner (24.12.2026): der Job „System-Apps“ im Lauf 51553013048 endete auf `server1-bau3` ohne ein Wort
  mit 1. Ursache: der abgebrochene Lauf 51550444233 von `vergleich.yml` hatte dort nach dem Abbruch seinen Schritt „Ultar OS“
  noch begonnen (`if: always()`); seine Prozesse liefen elf Minuten weiter (sudo-Protokoll des Rechners bis 10:28:49, eine
  Zehntelsekunde nach dem Ende des neuen Jobs) und bauten mit `launcher-e2e.sh` dasselbe `out/ultar-kern-esp.img`. `mmd` und
  `mcopy` fragen bei einem Namen, den es schon gibt, am Terminal nach und enden ohne Terminal stumm mit 1 (nachgestellt auf
  server1). Dass genau dieser Aufruf getroffen wurde, ist geschlossen, nicht mitgeschrieben. Behoben: der Schritt läuft nur noch
  bei `!cancelled()`, und `runner-prep.sh` beendet zuerst, was ein anderer Job in diesem Arbeitsordner laufen ließ
  (`tools/ci/reste-beenden.sh`, erkannt an `RUNNER_TRACKING_ID`; Test `tools/ci/test-reste-beenden.sh` im Job `gate`, Linux
  24.12.2026).

## Offen

OFFEN-PLAN 1.11, 7.28.

## Verlauf

- 10.12.2026: Jobauswahl nach Bereichen, Sammel-Job `CI result`, Nacht- und Handlauf (CI-1); `CI result` als
  erforderlicher Check für `main` gesetzt.
- 12.12.2026: Bereich „Angriffstest“ (`tools/angriffstest/`, keine Jobs der Haupt-CI); der Vergleich mit Ubuntu
  läuft im eigenen Workflow `vergleich.yml` (`integration/angriffstest.md`).
- 21.12.2026 (FN-11, Zweig `offen/fn11-apps`): `vmware-input` in zwei Matrix-Jobs (OFFEN-PLAN 1.11); AB-TEST/PANIK-TEST
  bleiben im Job `kernel`.
- 23.12.2026 (PROD-1, Zweig `offen/prod-ci`): Bau-Jobs auf eigene Runner, Bauwurzel, Zug-Ergebnis für alle Jobs auf `main`,
  `minuten.py`; Anlass: das Repository ist privat.
- 24.12.2026 (Zweig `offen/w3-kette`): Reste eines abgebrochenen Jobs werden vor dem nächsten beendet.
- 24./25.12.2026 (Zweig `offen/w4-fremd`): Windows-Programme laufen in der Kern-CI (Tor `FOREIGN (Windows)`: `foreign-e2e.sh` mit
  dem Bereich der Windows-Komponente, Vorbau-Stück `fremdwindows`; `WINE_E2E=0` schaltet es ab), dazu die Oberflächen für Programme
  anderer Systeme (Tor `APPS-FUNKTION (fremd)`), beide nur mit KVM; Schritt „App names in the signed manifests, language packs
  whole“ im Job `gate`; `android-kern.yml` (nur von Hand: Android-Laufzeit aus ihren Quellen, dann ART und eine App mit Fenster auf
  dem Ultar-Kern, `ultar-foreign.md`); die Wächter `tools/bus-regeln.py` und `tools/release/app-names.py --selbsttest`.
- 24./25.12.2026 (Welle 4, Zweig `offen/w4-kette`, OFFEN-PLAN 1.11, 7.28): Tore als Liste, nebeneinander, jeder Bau einmal; kurze Jobs auf
  eigenem Platz, A/B-Vergleich nachts; Umgebung und Fehler im Code getrennt; Gegenprobe je Tor wöchentlich; kein Test ohne Lauf (Job
  `own-crates`).
