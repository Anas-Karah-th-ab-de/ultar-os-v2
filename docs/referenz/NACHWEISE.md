# Nachweise je Kriterium

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Sicherheitsprüfer, Freigabe

Jede Zeile mit `PASS` nennt ihr automatisches Tor. `tools/ci/nachweise.py` prüft in der CI, dass es das Tor gibt und dass es im Lauf
grün war. `PARTIAL` heißt teilweise belegt, `FAIL` nicht erfüllt.

41 Kriterien: 18 `PASS`, 20 `PARTIAL`, 3 `FAIL`.

| Bereich | Kriterium | Status | Nachweis | Befund |
|---|---|---|---|---|
| Kernel | Keine bekannten kritischen Lücken | PARTIAL | Offline-Wurzel seit 23.12.2026; Verity und Update teilen noch einen Online-Schlüssel | V-02 |
| Kernel | Kernstopp führt in definierten Zustand | PASS | `panik-test.sh` | – |
| Kernel | Fremddaten lösen keinen Kernstopp aus | PARTIAL | `sysfuzz`, `tools/fuzz`, Durchsicht der Pfade; am 25.12.2026 fanden sich noch sechs Wege (behoben) | N-57, N-65 bis N-67, N-69, N-114 |
| Kernel | Jede `unsafe`-Stelle begründet | PARTIAL | `ultar-check all`; keine Zweitprüfung | – |
| Speicher | Kein Speicher im Kern schreibbar und ausführbar | PASS | `tools/kern-test/ci.sh` (Prüfung `w+x-seiten 0`) | – |
| Speicher | Dasselbe für Programme | PARTIAL | `schutztest`; der Code von Bibliotheken unter 64 KiB war bis zum 25.12.2026 schreibbar, die Prüfung dazu (`winetest`) war auf `main` noch nicht grün | N-163 |
| Speicher | SMEP, SMAP und KPTI erzwungen | PASS | `schutztest`, auch mit KPTI; am Gerät 25.12.2026 (KPTI dort nicht nötig) | – |
| Speicher | Stapel geschützt | PASS | `panik-test.sh`, `stapeltest`: Kern-, Haupt- und Fadenstapel (25.12.2026); Gerät offen | – |
| Speicher | Benutzerzeiger geprüft | PASS | `sysfuzz` | – |
| Isolation | Prozesse, Rechte, Namensräume | PASS | `rechtetest`, `zelltest` | – |
| Isolation | Treiber außerhalb des Kerns | PARTIAL | `pci-griff.sh`, `treiber-recovery.sh`; ab Werk nur Netzkarten | V-07 |
| Isolation | Dienste mit minimalen Rechten | PARTIAL | `system/core/ultar-init/tests/shipped_services.rs`; Starter hat starke Rechte | V-06 |
| IOMMU | Eigene Domäne je Gerät, sperrt im Fehlerfall | PASS | `iommu-fehler.sh` | – |
| IOMMU | Umleitung von Unterbrechungen | PASS | `iommu-fehler.sh` | – |
| IOMMU | Schutz auch auf AMD und ohne VT-d | PASS (QEMU) | `amd-vi.sh`, `pci-griff.sh` | – |
| Start | Signatur des Kerns geprüft | PASS | `startbild-signatur.sh` | – |
| Start | Secure Boot im Release | PARTIAL | `secureboot.sh`; am Gerät mit Prüfschlüssel (24.12.2026), mit Lieferschlüssel offen | V-04 |
| Start | TPM-Messung vollständig | PARTIAL | `seal-e2e.sh`; am Gerät geöffnet, Verweigerung nach Änderung offen | V-05 |
| Update | Rückfallschutz mit Hardware | PARTIAL | `secureboot.sh`; Grenze des Rettungssystems nur in der Variable | – |
| Update | A/B mit Wiederherstellung | PASS | `ab-test.sh`; am Gerät 24.12.2026 | – |
| Schlüssel | Offline, je Rolle, rotierbar, widerrufbar | PARTIAL | `test-wurzel.sh`; Verity-Unterschlüssel nicht eingeschaltet | V-02 |
| Schlüssel | Signaturprüfung vollständig | PARTIAL | `startbild-signatur.sh`, Sperrliste in `apps-e2e.sh`; Lieferweg am Gerät offen | – |
| Netz | Brandmauer geprüft | PASS | `angriff-test.sh` | – |
| Netz | Netz je Dienst und App abschaltbar | PARTIAL | `zell-netz-e2e.sh`; am Gerät lenkt eine Regel das Internet vom Kabel ins WLAN und zurück (25.12.2026); Heimnetz je App dort offen | – |
| Netz | Fernzugang abgesichert | PARTIAL | `ssh-e2e.sh`; je Verbindung ein eigener Prozess ohne Kernrechte, der aber den Wirtsschlüssel hält | V-15 |
| Helfer | Nur freigegebene Handlungen mit Bestätigung | PASS | `system/services/ultar-agentd/tests/grant.rs`; am Gerät 25.12.2026 (Tabelle und Brief erst nach der Frage geändert) | – |
| Helfer | Kann eigene Rechte nicht erweitern | PASS | `system/core/ultar-settingsd/src/core/tests/helper.rs` | – |
| Helfer | Schutz vor eingeschleusten Anweisungen | PARTIAL | `injektion.sh`, ein Modell | – |
| Helfer | Protokoll vor jeder Änderung | PARTIAL | `system/services/ultar-agentd/tests/injection.rs`; Anker nicht automatisch nach außen | – |
| Helfer | Anhalten und Zurücknehmen | PARTIAL | „Anhalten“ steht im Blatt des Helfers; Zurücknehmen ist am Bus gebaut, der Knopf fehlt | – |
| Tests | Alle Testarten vorhanden | PARTIAL | Tests, QEMU, Fuzzing mit 19 Zielen, Fremdplatten in jedem Lauf; Bilder und Filme ohne Fuzz-Ziel | – |
| CI | Prüfungen verpflichtend | FAIL | „CI result“ ist Pflicht, Verwalter dürfen es umgehen, kein Pflicht-Review | V-03 |
| CI | Hauptzweig dauerhaft grün | FAIL | Zähler siehe `release-tor.py stand` | V-09 |
| CI | Strenges Clippy für Sicherheitsdienste | PASS | `.github/workflows/ci.yml` (`STRICT_PACKAGES`) | – |
| Lieferkette | Stückliste (SBOM) bei jeder Lieferung | PARTIAL | `nachweis.py`, mit Wegwerfschlüsseln geprüft; erste echte Lieferung offen | – |
| Lieferkette | Abhängigkeiten und Lizenzen geprüft | PASS | `tools/ci/lieferkette.py` | V-11 |
| Lieferkette | Herkunftsnachweis signiert | PARTIAL | `nachweis.py`, `pruefe-lieferung.py`; erste echte Lieferung offen | – |
| Lieferkette | Bitgleiche Bauten | PASS | `tools/ci/reproduzierbar.sh` | – |
| Wiederherstellung | Rückfall und Rettung getestet | PASS | `ab-test.sh`, `startbild.py` | – |
| Dokumentation | Bedrohungen, Restrisiken, Nachweise | PARTIAL | SICHERHEIT.md, STAND.md; keine unabhängige Durchsicht | V-14 |
| Hardware | Abnahme eines Release-Kandidaten am Gerät | FAIL | kein Release-Kandidat; mit Laborabbildern Installation, Update und Rettung bestanden (24.12.2026), im Lauf am Schreibtisch rote Befunde ([STAND](../STAND.md#läufe-in-der-nacht-zum-26122026)) | N-157 bis N-169 |

## Pflegen

Status nur anheben, wenn ein automatisches Tor existiert und auf `main` grün war. Spaltenfolge nicht ändern, das Werkzeug liest sie.
Danach `python3 tools/ci/nachweise.py` laufen lassen.
