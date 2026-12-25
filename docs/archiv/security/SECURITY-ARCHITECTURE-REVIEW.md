# Sicherheitsaudit SA-1 – Review der Sicherheitsarchitektur

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905 · Art: Stand · Gilt: ja – Momentaufnahme des Audits SA-1

Teil des Audits SA-1. Befund-IDs (V-…) in `VULNERABILITY-REGISTER.md`, Nachweise (EV-…) in `SECURITY-EVIDENCE-MATRIX.md`,
Tests (T…) in `SECURITY-TEST-RESULTS.md`. Plattformen getrennt: **A** Desktop x86-64 (eigener Ultar-Kern, Zielgerät Beelink
GTi15 Ultra), **B** Mobil ARM (Galaxy A30 mit Linux-Kern; TV-Box nur im Zweig `tv-box`, nicht auf `main`), **C** gemeinsame
Bausteine (Dienste, Update, Lieferung, CI), **D** nicht integrierte Konzepte.

## Überblick

Ultar OS (Plattform A) ist **kein Linux**: ein eigener Kern in Rust (`kernel/ultar-kern`, ~68 000 Zeilen) mit Linux-ABI für
Programme, eigenem UEFI-Lader (`kernel/ultar-loader`), eigenen Diensten (uid je Dienst, Bus mit Default-Deny) und
Fremd-App-Laufzeiten (Linux, Windows über Wine, Android). Plattform B nutzt einen Samsung-Linux-Kern 4.4 mit Ultar-Startabbild.

Stärken mit Beleg: abnehmende Rechte statt root-Allmacht, Zellen (Namensräume), Syscall-Filter je Dienst, W^X/SMEP/SMAP/KPTI,
IOMMU-Pflicht mit Interrupt Remapping, signierte Startkette mit Unterschlüsseln, TPM-Messung fail-closed, A/B mit Rückfall,
Default-Deny-Brandmauer, kleiner Netzstapel (nur IPv4), breite QEMU-Tests.

Schwächen mit Beleg: **keine ASLR** (V-01), Treiber in Ring 0 (V-07), Online-Wurzel (V-02), ein Konto ohne Vier-Augen-Prinzip
steuert Code und Signatur (V-03), Secure Boot und TPM nur in QEMU belegt (V-04, V-05), Plattform B ohne geprüften Start (V-12),
kein unabhängiger Prüfer hat Kern oder Lader je gesehen.

## A. Startkette und Firmware (Plattform A)

| Prüfpunkt | Befund | Evidenz |
|---|---|---|
| UEFI Secure Boot | Release-Lader mit Authenticode (`tools/ultar-sb-sign`); OVMF lehnt unsigniert/fremden db ab | E4 (T1-02, EV-13) |
| Eigene PK/KEK/db | Werkzeug `tools/secureboot/sb.sh keys/enrol`; db-Zertifikat `tools/release/keys/sb-db.crt`; **PK/KEK am Gerät nie eingeschrieben** | E2; Gerät E0 (V-04) |
| Signatur Lader → Kern | `UKS2`-Anhang, Zertifikat `UKC1` der Wurzel, Versionsbereich je Unterschlüssel | E4 (T1-01, 21/21) |
| Signatur Rettungsabbild | eigene Rolle, eigene Untergrenze; verändertes Rettungsabbild abgelehnt | E4 (T1-01) |
| Manipulierte Startkette | veränderter Kern, fremde Wurzel, Entwicklungsschlüssel am Release-Lader: abgelehnt | E4 |
| TPM-PCR | PCR 9: Slot-Eintrag, Verity-Wurzel, Kern, Optionen; nachgerechnet | E4 (swtpm) |
| TPM-Sealing | Datenschlüssel an PCR 0/2/4/7 + PIN (VS-1, 13.12.2026) | E4 (swtpm, `seal-e2e.sh`) |
| Anti-Rollback | Untergrenze im TPM-NV-Zähler, System-Floor `ultar.floor=`, Update-Rollback-Index | E4 (swtpm), E3 |
| Schlüsselrotation | Update-Schlüssel per Rotationsdokument; Lader-Wurzeln nur mit neuem Lader | E2 |
| Schlüsselwiderruf | Widerrufsliste für App-/Systemschlüssel (`ultar-pkg`); **dbx nicht genutzt** | E3 (Host); dbx E0 |
| Downgrade | Rollback-Index + Versionsprüfung; `--allow-downgrade` nur über Untergrenze | E3 (EV-15) |
| Manipulierte Firmware | **kein Schutz im Ultar-Umfang** (Firmware-Vertrauen = Hersteller) | – |
| Ungültige Signatur | Rückfall auf bestätigten Slot, dann Rettung, dann Firmware; kein Start eines ungeprüften Kerns | E4 |
| Wurzelschlüssel | **online** (V-02) | E2 |

**Bewertung A:** Mechanik der Startkette ist sorgfältig gebaut und in QEMU reproduzierbar belegt. Die **Vertrauenswurzel ist es
nicht**: Wurzel online, Gerät ohne eigene PK/KEK, keine Hardware-Messung belegt. QEMU beweist nicht, dass die Beelink-Firmware
Secure Boot korrekt erzwingt.

## B. Kern (Plattform A)

| Prüfpunkt | Befund | Evidenz |
|---|---|---|
| NX / W^X Kern und Benutzer | erzwungen, ohne NX kein Start | E4 (EV-01) |
| SMEP / SMAP / UMIP | Pflicht, Verstoß gefangen | E4 (EV-02) |
| KPTI | für betroffene CPUs, CI-Lauf mit KPTI | E4 (EV-03, 3fb596b6) |
| **ASLR (Benutzer)** | **fehlt**: Code, Daten, Heap, Stapel, mmap fest | E4 Gegenbeweis (EV-08, V-01) |
| **KASLR** | im Code nicht gefunden | E2 (Suche) |
| Stapelschutz | Schutzseite, IST für Double Fault, Lücke unter Programmstapeln; Programme mit glibc-Kanarienwert (`AT_RANDOM` zufällig) | E4 (PANIK-TEST, 3fb596b6) |
| Benutzerzeiger | `read_user`/`write_user` gehen über die Seitentabelle (P+U, W) | E2 (EV-07), Fuzz E4 |
| Syscall-Validierung | `sysfuzz` ≈ 700 000 Aufrufe ohne Kernstopp; Indizes in `syscall.rs`/`ext4.rs` durchgesehen (K-07) | E4 (3fb596b6) |
| Integer-/Pufferüberlauf | Rust-Prüfungen im Debug; im Release Wraparound. Stichprobe `read_user` (`a += n`): Überlauf endet an `translate` (keine Benutzerseite), unkritisch | E2 (Stichprobe) |
| Use-after-free / Double free | Rust-Besitz; Seitenfreigabe über IOMMU-Pfad geprüft; Rennen `munmap` ↔ Kopie über `mark.rs` begründet, nicht gezielt getestet | E2 |
| Panics | 17 `unwrap`, 1 `expect`, 0 `panic!` in `kernel/ultar-kern/src`; die meisten in Tests (`drivers/nvidia*`), im Betrieb u. a. `paging.rs` 100 (Seitentabelle beim Kernstart, begründet) und `proc.rs` 406/410 (Adressraum vorhanden, Invariante) | E2 |
| Kernstopp | definiert (NMI an andere Kerne, Protokoll in UEFI-Variable, Neustartregel, Wachhund) | E4 (EV-19) |
| DMA / IOMMU / IR | Domäne je Gerät, Quarantäne, ohne VT-d gesperrt, Interrupt Remapping | E4 (EV-09) |
| SMP | 4 Kerne in CI (MEHRKERN), Rennen nicht systematisch geprüft (kein TSan-Äquivalent) | E4 teilweise |
| Spekulation | eIBRS/IBRS/IBPB nach CPU; keine Retpoline, keine BHI-Schleife | E2 (V-13) |

### Rust `unsafe`

Zählung `git grep -E '\bunsafe\s*(\{|fn|impl)'` auf aa9ca905: Kern 498, Lader 50, `system/hal` 214, `tools` 3, alle übrigen
Bereiche 0 (`drivers/kernel/*`: 18 Kisten mit `forbid(unsafe_code)`). Größte Dichte im Kern: `power.rs` 23, `arch.rs` 20,
`proc.rs` 18, `main.rs` 17, `drivers/gen_xhci.rs` 17, `iommu/dmar.rs` 14, `iommu.rs` 13, `efi.rs` 12, `panik.rs` 11, `heap.rs` 11.
Alle 548 Stellen in Kern und Lader tragen eine `SAFETY`-Begründung im Umfeld (EV-22); `ultar-check all` hält das in der CI.

**Einschränkung, ausdrücklich:** Der Auftrag verlangt die Bewertung **jeder** Stelle einzeln. Das ist in SA-1 **nicht**
geschehen. Bewertet wurden als Stichprobe die Benutzerspeicher-Kopien (`proc.rs` 487–515) mit ihrer Invariante (Seite P+U im
Adressraum des Aufrufers, Kopie innerhalb einer Seite, Identitätsabbildung des RAM); keine Fehler gefunden. Die vollständige
Liste mit Risikoklasse je Stelle ist Arbeitspaket R-07 im Behebungsplan (Werkzeug: Skript über `git grep -n` + Durchsicht durch
eine zweite Person).

**Stand der Liste, 24.12.2026** (Zweig `offen/w4-kette`): `tools/ci/unsafe_liste.py` führt jede Stelle mit Datei, Zeile und einer von elf Risikoklassen
(Benutzerspeicher, Seitentabelle, DMA, Prozessor, Firmware, Register, Systemaufruf, fremde Bibliothek, Zusage, Zeiger, Zustand); heute Kern
602, Lader 62, `system/hal` 316, Treiberkisten 0. Gelesen heißt gelesen: `unsafe_liste.py offen` nennt die Dateien in der Reihenfolge des Risikos,
`unsafe_liste.py gelesen "<Name>" <Datei>…` trägt die Person mit dem Abdruck der Stellen ein (`tools/ci/unsafe-durchsicht.toml`). Ändert sich eine Stelle oder
ihre Begründung, ist die Datei wieder ungelesen; wer eine Datei allein geschrieben hat, zählt nicht. Der Job `gate` nennt in jedem Lauf die
Zahl der gelesenen Stellen: **heute 0**. Die Klassen setzt ein Muster, kein Urteil. Es fehlt allein die zweite Person.

### Sicherheitskritische Stellen (Auswahl mit Risiko)

| Datei: Zeile | Was | Risiko | Nachweis |
|---|---|---|---|
| `kernel/ultar-kern/src/proc.rs`: 28–31, 711, 932 | feste Adressen | HIGH (V-01) | T2-02 |
| `kernel/ultar-kern/src/proc.rs`: 487–515 | Kopie Benutzer ↔ Kern | hoch, wenn fehlerhaft; Stichprobe ohne Fehler | E2 + sysfuzz |
| `kernel/ultar-kern/src/paging.rs`: 443–456 | `translate` prüft P+U | Kern der Benutzergrenze | E2 |
| `kernel/ultar-kern/src/cred.rs`: 96–117 | `set_id` → jede uid | MEDIUM (V-06) | E2 |
| `kernel/ultar-kern/src/isolation/rights.rs`: 63–78 | `ALL`, `INIT`, `DEVELOPER` | Programme, die der Kern startet, haben alle Rechte | E2, RECHTETEST |
| `kernel/ultar-kern/src/socket/icmp.rs`: 7 | Roh-ICMP nur für uid 0 (nicht über ein Recht) | LOW (V-06) | E2 |
| `kernel/ultar-kern/src/drivers/gen_xhci.rs` | USB-Treiber in Ring 0, 17 `unsafe` | HIGH (V-07) | E2 |
| `system/core/ultar-update/src/verify.rs`: 108–147 | Annahme eines Updates | korrekt nach Durchsicht | E3 |
| `system/core/ultar-verity/src/kernsig.rs`: 278–341 | Prüfung der Startabbilder | korrekt nach Tests | E4 |

## C. Prozesse und Dienste

- 48 Dienstdateien in `rootfs/etc/ultar/services/`; 46 mit eigener uid, `ident` und `firstboot` als root (begründet in der Datei:
  `root-why`/`root-until`). Kein Dienst läuft im Normalbetrieb dauerhaft als root außer PID 1 (`ultar-init`, `Rights::INIT`) und dem
  SSH-Lauscher, wenn eingeschaltet (V-15).
- Starke Rechte: `launcher` (mount, set_id, file_admin, manage_groups, kill_any – V-06), `foreign` (mount, set_id, cell_chown),
  `btd` (net_admin, bluetooth, input_inject), `netd` (net_admin, set_time), `firstboot` (raw_device, file_admin), `updated` und
  `installer`/`compositor` (raw_device), `accountd`/`captured` (file_admin).
- Bus: `rootfs/etc/ultar/bus-policy.toml` Default-Deny, Aufrufe je Identität; Apps dürfen am Update-Dienst nur lesen, prüfen,
  laden (Zeile 150). 77 Busd-Tests laut READINESS; in SA-1 Teil der 656 Host-Tests (T6-01).
- Schreibzugriff auf Systemdateien: System-Partition per Verity schreibgeschützt (E4 über STARTBILD/AB-TEST). Schreibbar und
  sicherheitsrelevant bleiben `/data`-Pfade (Entwicklerschalter, `authorized_keys`, Update-Zustand); Schreiber mit `file_admin`
  sind dort allmächtig (V-06, V-15).
- Entwicklerzugang: standardmäßig aus; Sitzung uid 851 ohne Rechte; Schlüssel und Schalter für Sitzungen unerreichbar (E4, EV-17).

## D. Treiber und Hardware-Isolation

Alle Gerätetreiber laufen im Kern (V-07). Isolation besteht aus: IOMMU-Domäne je Gerät (E4), Interrupt Remapping (E4), Prüfung
der Ring-Meldungen für virtio/NVMe/xHCI/e1000 (Host-Fuzz 4 × 20 Mio., CI), Treiberlogik als `unsafe`-freie Kisten. Ein
kompromittierter Treiber kann den Kern übernehmen; ein bösartiges Gerät kann per DMA nur in seine Domäne schreiben (in QEMU belegt,
am Gerät nicht in SA-1). Hotplug: GERAETETEST-USB und `geraete-hotplug.py` in CI (E4, 3fb596b6). Auslagerbar laut ADR: USB, Netz,
Ton zuerst.

## E. Netz und Brandmauer

Eingehend Default-Deny im Kern; Öffnen je Port und je Benutzer (`offen 47810 nutzer 833`), ausgehend Sperrliste je Ziel
(`sperre ziel 169.254.169.254`). Nur IPv4 (TCP, UDP, ICMP-Echo); kein IPv6, keine Roh-Sockets außer ICMP-Echo für uid 0. T4-01 hat die
aktive Wirkung geprüft (Portscan, Flut, RST) – nicht nur die Konfigurationsdatei. Netzwerk-Namensräume für Zellen: ZELL-NETZ 53
(E4, 3fb596b6). Offen: VPN-Kill-Switch (V-16), DNS-Lecktest, Verhalten bei Netzwechsel unter Last.

## F. Dateisystem und Daten

`/data` als LUKS2 (CRYPTTEST: falscher Schlüssel abgelehnt, E4 3fb596b6); System über dm-verity-artige Prüfung (`ultar-verity`);
A/B mit Probestart; ext4 mit Kanten-Tests (ENOSPC ehrlich, e2fsck sauber). Symlink-/Hardlink-Angriffe: `zell-ext4`-Tests in CI;
in SA-1 nicht eigens geprüft. Schlüssel der Datenpartition nicht im TPM versiegelt (V-05).

## G. Update und Lieferkette

Update-Bündel Ed25519-signiert, Manifest mit Ablauf, Gerät, Kanal, Rollen, Rollback-Index (E3). Lieferung über GitHub Actions mit
Schlüsseln als Secrets der Umgebung `ultar-release` (V-02, V-17). SBOM CycloneDX, Actions per SHA gepinnt, Abbild reproduzierbar
(E3). Kein Pflicht-Review (V-03), kein Tag-Lauf von `release.yml`, keine Release-Attestierung im Umlauf. Angreiferpfad mit
Systemrechten: GitHub-Konto → Workflow in `ultar-release` → signiertes Update → alle Geräte. Dieser Pfad ist heute durch
**einen** Faktor (das Konto) geschützt.

## Plattform B (Mobil)

Galaxy A30: Linux 4.4.177 (Samsung-Quelle, nicht mehr gepflegt), Samsung-Härtungen abgeschaltet, vbmeta leer mit Flags 2 (V-12);
Start nicht bestätigt. Es gibt für B **keine** Tests auf `main`, die Sicherheitsgrenzen prüfen. Ergebnisse von A gelten nicht für B.

## Plattform D (nicht integriert)

Treiber im Benutzermodus (ADR, nicht gebaut), AMD-Vi (gesperrt), TPM-Sealing/Attestierung, Offline-Wurzel, TV-Box-Ausgabe (Zweig
`tv-box`). Diese Punkte zählen in keiner Bewertung als vorhanden.

## Doku gegen Code

Abweichungen in V-14. Grundsätzlich stimmen die Fachdokumente zu Startkette, IOMMU, Brandmauer und Rechten mit dem Code und den
Tests überein. `PRE-PRODUCTION-READINESS.md` ist seit 11.12. nicht neu bewertet und erwähnt ASLR nicht.
