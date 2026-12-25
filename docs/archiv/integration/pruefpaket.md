# Prüfpaket für eine Prüfung von außen

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 19.12.2026 · geprüft gegen Zweig `claude/project-thread-8vaxn1` (auf `main` 3182b52) · Beleg: Doku (die genannten Tore liefen am 19.12.2026 in QEMU/TCG in der Cloud, Einzelbelege in `OFFEN-PLAN.md` 7.25–7.29)

## Zweck

Was eine unabhängige Stelle (Pentest, Code-Audit; Auftrag durch den Inhaber, OFFEN-PLAN B33) braucht, um Ultar OS ohne
Vorwissen zu bauen, die eigenen Tests nachzufahren und die Restrisiken zu kennen (OFFEN-PLAN 7.30 d). Dieses Dokument
behauptet keine Sicherheit; es sagt, wo die Belege stehen und wie man sie selbst erzeugt.

## Aufbau

### Umfang der Prüfung (Vorschlag)

| Teil | Wo im Repository | Warum zuerst |
|---|---|---|
| Kern (Rust, eigener Code) | `kernel/ultar-kern/src` (`unsafe` nur hier, in `drivers/` und `system/hal/`, je mit `SAFETY:`-Begründung, Regel von `ultar-check`) | höchste Rechte |
| Treiberprozesse und Geräte-Handle | `kernel/ultar-kern/src/svcdev/pci*`, `kernel/ultar-kern/src/iommu*`, `system/hal/ultar-hal-pci`, `system/services/ultar-*treiber` | DMA-fähige Geräte |
| Startkette und Update | `kernel/ultar-loader`, `system/core/ultar-verity`, `system/core/ultar-update`, `system/core/ultar-secure/keys`, `tools/secureboot/sb.sh`, `kernel/ultar-kern/src/tpm.rs` | Persistenz eines Angreifers |
| Lieferung und Release | `.github/workflows/release.yml`, `deliver.yml`, `tools/release/` (`freigabe.sh`, `key-ceremony.sh`, `release-guard.sh`) | alle Geräte zugleich |
| Helfer-Agent | `system/services/ultar-agentd`, `system/core/ultar-settingsd` | handelt im Namen der Person |

### Bauen und prüfen

Ein Linux-Rechner (Ubuntu 24.04) mit den Paketen aus `tools/kern-test/runner-prep.sh` (`KERN_PAKETE`) und rustup 1.97.0
mit `rust-src`. KVM ist nicht nötig (die Tore laufen auch unter TCG, langsamer).

```
IMG=1 bash scripts/build-kern.sh                 # Kern, Lader, Testprogramme, ESP-Abbild
bash tools/kern-test/ci.sh                       # alle Kern-Tore, je Zeile ok/FAIL, Ende mit der Zahl der roten Tore
python3 -I tools/ci/nachweise.py --lauf <ausgabe> # jede PASS-Zeile der Bereitschaftstabelle gegen ihr Tor im Lauf
python3 -I tools/ci/stabilitaet.py <ausgabe>...  # Bestehensquote je Tor über mehrere Läufe
cargo test --locked --workspace --exclude ultar-llm
```

Einzelne Tore mit Verdiktzeile „ALLES OK“: `pci-griff.sh` (auch `FLR=1`, `IOMMU=amd`), `iommu-fehler.sh`, `seal-e2e.sh`
(auch `SEAL_TPM_DEVICE=tpm-crb`), `secureboot.sh` (`SB_NUR=` je Teil), `ab-test.sh`, `startbild-signatur.sh`,
`panik-test.sh`, `sysfuzz.sh`, `angriff-test.sh`. Fuzzer: `tools/fuzz` (cargo-fuzz, Ziele in `fuzz_targets/`).

### Was eine Prüfung braucht, steht hier

| Frage | Dokument |
|---|---|
| Bedrohungsmodell, Vertrauensgrenzen, Angriffsflächen | `docs/SECURITY-THREAT-MODEL.md` (Abschnitt 8: Inventar) und `docs/security/THREAT-MODEL.md` |
| Befunde und ihr Zustand | `docs/security/VULNERABILITY-REGISTER.md` |
| Was als bestanden gilt und durch welches Tor | `docs/PRE-PRODUCTION-READINESS.md` (geprüft von `tools/ci/nachweise.py`) |
| Offene Punkte mit Nummer | `docs/OFFEN-PLAN.md` |
| Startkette, Secure Boot, Versiegelung | `docs/integration/boot-ab.md`, `secure-boot.md`, `installer-boot.md` |
| Treiber und IOMMU | `docs/integration/treiber-sicherheit.md` |
| Release, Integrität, Rückruf | `docs/integration/release.md` (Abschnitte „Integrity check for recipients“, „Release and recall“) |
| Erlaubte Angriffstests gegen ein laufendes System | `docs/integration/angriffstest.md`, `tools/angriffstest/prompt.md` |

## Verhalten und Grenzen

- Bekannte Restrisiken, die eine Prüfung nicht als neuen Befund melden muss, aber bewerten soll: die Wurzel der
  Startkette ist bis zur Zeremonie des Inhabers der Online-Update-Schlüssel (7.26 a, B32; Releases bis dahin nur als
  Vorabversion); Secure Boot mit eigenen Schlüsseln ist seit 19.12.2026 am Beelink G1 eingeschrieben (`STAND.md` 1.1f), Versiegelung und `TPM2_Shutdown` sind nur mit swtpm belegt, nicht mit dem TPM des Geräts; QEMU 8.2 meldet unter
  AMD-Vi keine DMA-Fehler (der Fehlersturm ist nur hinter VT-d geprüft); Firmware, Mikrocode und Seitenkanäle
  (Bedrohungsmodell Abschnitt 5).
- Geräte-Belege (Beelink) liegen nicht im Repository; `docs/STAND.md` nennt sie mit Datum.

## Prüfung

Dieses Dokument selbst hat keinen Test; seine Befehle sind die der genannten Tore. `python3 tools/doku-check.py` prüft
die Verweise.

## Offen

- see OFFEN-PLAN B33 – Auftrag an eine unabhängige Stelle (Inhaber).

## Verlauf

- 19.12.2026: angelegt (OFFEN-PLAN 7.30 d).
