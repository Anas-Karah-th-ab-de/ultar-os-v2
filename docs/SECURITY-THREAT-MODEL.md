# Bedrohungsmodell

Stand: 09.12.2026 · geprüft gegen `main` a74941cb0 (Abschnitt 2; übrige Abschnitte gegen 4eee87dd) · Art: Entscheidung · Gilt: ja

KM Code Craft · Ultar OS v2 · Fassung vom 30.11.2026 · gehört zu [`ARCHITECTURE-DECISION-SECURITY.md`](ARCHITECTURE-DECISION-SECURITY.md)

## 1. Was geschützt wird

Daten der Person (Dateien, Nachrichten, Kamera, Mikrofon, Standort), Schlüssel und Konten, Integrität von Kern und
System, Kontrolle über das Gerät (wer installiert, was läuft, was das Gerät verlässt).

## 2. Vertrauensgrenzen

| Grenze | Durchgesetzt durch |
|---|---|
| Gerät ↔ Netz | Brandmauer im Kern (alles zu), Noise-Kanal im Verbund, E2E bei Anrufen |
| App ↔ App, App ↔ System | eigene uid je App, keine Kern-Rechte, Zellen (Namensräume), Bus-Richtlinie, Manifest-Berechtigungen |
| Dienst ↔ Dienst | eigene uid, nur erklärte Rechte, Speichergruppen; Ausnahme: Root-Dienste (S1) |
| Prozess ↔ Kern | Ring 3, eigene Adressräume, SMEP/SMAP/UMIP/NX (SMEP/SMAP in der Kern-CI Pflicht), W^X im Kern ohne Dauer-Ausnahme, KPTI auf betroffenen CPUs, Systemaufruf-Filter für Apps und Dienste, geprüfte Systemaufrufe (QEMU-CI 09.12.2026); fehlt: eigene Filterprofile für die ausgenommenen Dienste, Argumentprüfung (OFFEN-PLAN P1.3, 7.13) |
| Gerät/Firmware ↔ Speicher | IOMMU V1 (teilweise), V2 (S3) |
| Herausgeber ↔ Gerät | signierte Pakete und Updates, auf dem Gerät eingebrannte Schlüssel, Startabbilder über Wurzel → Unterschlüssel, Widerrufsliste für Paket-/Store-Schlüssel; fehlt: Offline-Hauptschlüssel – die Wurzel ist bis zur Schlüsselzeremonie des Inhabers der Online-Update-Schlüssel (S6, SECURITY-AUDIT B-01) |
| Start | A/B mit Rückfall; Ultar-Kern prüft die Systempartition per Verity (signierte `verity.conf`, Wurzel aus dem Slot-Datensatz); Lader prüft Kern und `RESCUE.EFI` (Anhang `UKS2`), Untergrenze in UEFI-Variable mit TPM-Anker, eigene Untergrenze für `RESCUE.EFI`; Secure Boot mit eigenen PK/KEK/db, Authenticode in der Release-Kette; PCR 9 misst Slot, Verity-Wurzel, Kern, Startoptionen (QEMU-CI 09.12.2026, `docs/integration/verity-start.md`, `boot-ab.md`, `secure-boot.md`); fehlt: echte SB-Schlüssel und Einschreiben am Gerät, Versiegeln/Attestierung, Hardware-TPM am Gerät (S7, S8) |

## 3. Angreifer

| Angreifer | Ziel | Hält heute | Fehlt |
|---|---|---|---|
| Netz (fremd) | Dienst übernehmen, Daten abgreifen | Brandmauer, keine offenen Ports, Angriffstest 11/11 | Root-Dienste mit Netzkontakt: `verbund` (nur Kern-Testplatte); `net` und die Dienstdatei `entwickler` am 04.12. gestrichen; `ultar-sshd` startet der Kern selbst, nur mit Schalter (Abschnitt 6) → S1, S5 |
| Bösartige oder kompromittierte App | fremde Daten, Kamera/Mikrofon, Ausbruch | uid, Modi, keine Rechte, Zelle, Manifest | Handles statt globaler Rechte (S2), Systemaufruf-Filter (S4) |
| Fremd-App (Android/Windows/Linux) | wie oben, mit großer fremder Codebasis | eigene Zelle (`ultar-foreign`) | wie oben |
| Helfer/LLM mit falschem Auftrag oder manipuliertem Inhalt | gefährliche Aktion im Namen der Person | eigene uid ohne Rechte, Bestätigung an Werkzeug und Argumente gebunden; Werkzeugausgaben als Daten markiert, nach Daten von außen fragt jede Änderung (P6.7); Prüfprotokoll jedes Schritts in logd, ohne logd keine Änderung (P6.8) – `docs/integration/ultar-agentd.md`, Linux 06.12.2026 | Prüfprotokoll gegen echtes logd und am Gerät; Täuschung des Modells in seinen Worten an die Person bleibt möglich (S5, S7) |
| Kompromittiertes Gerät oder Firmware (DMA, Modem, USB4) | Kernspeicher lesen/schreiben, mithören | IOMMU V1: Firmware, SMRAM, MMIO geschützt | RAM je Gerät (S3) |
| Kompromittierter VPS | bösartiges Update oder Paket | Signaturprüfung auf dem Gerät | Schlüssel liegt auf dem VPS → S6 |
| Physischer Zugriff | System ändern, Daten lesen, alte Version einspielen | Datenverschlüsselung (wo eingerichtet), A/B; `stage0`: Signatur der Verity-Konfiguration und Zähler der Fassung – hält nur auf, wer weder `stage0` noch den Zählerbereich beschreiben kann | Verity in der UEFI-Kette, Rollback-Index in Hardware, Secure Boot (S7, S8) |

## 4. Geräte

| Gerät | Vertrauensanker | Einschränkung |
|---|---|---|
| PC, Beelink GTi15 Ultra | UEFI Secure Boot mit eigenen Schlüsseln möglich, TPM vorhanden | erst nach S8 aktiv |
| Samsung A30 | keiner (Bootloader offen, kein eigener AVB-Schlüssel) | Verity zeigt Manipulation nur an; harter Schutz nur über Datenverschlüsselung |

## 5. Restrisiken (bleiben)

CPU-Mikrocode und Firmware des Herstellers; Seitenkanäle (Spectre-Familie); Fehler im eigenen Rust-Code des Kerns
(kleiner durch Auslagerung, nie null); Hersteller-HAL auf dem A30 (`fingerabdruck`, `gnss`); die Person selbst
bestätigt eine schädliche Aktion.

## 6. Entwickler-Zugang (`ultar-sshd`)

Stand 04.12.2026, Einzelheiten und Belege: `ROADMAP-SECURITY.md` („Entwickler-Zugang `ultar-sshd`: wie er läuft“).

| | |
|---|---|
| Was er ist | eine root-Shell über SSH (Port 2222): Dienst und Sitzungen uid 0 mit allen Kern-Rechten. Gewollt – der Entwickler lädt Treiber, schreibt die Kern-Partition, startet neu |
| Wer ihn startet | der Kern selbst, nicht `ultar-init`; geführt in `ultar-init/tests/kernel_started.rs` |
| Wann | nur mit Schalter `/etc/ultar/entwickler` (Entwicklungsabbild) oder `/data/ultar/entwickler/an`; `…/aus` gewinnt. Ohne Schalter kein Prozess und kein offener Port (in QEMU belegt, `ssh-e2e.sh`) |
| Wer hinein darf | nur eingetragene öffentliche Schlüssel (`/data/ultar/entwickler/authorized_keys`, Ordner root 0700; `/etc/ultar/entwickler.keys`); kein Kennwort |
| Angreifer Netz | braucht einen eingetragenen privaten Schlüssel oder einen Fehler in `russh` vor der Anmeldung – der träfe einen Prozess mit allen Rechten. Darum: im ausgelieferten System aus |
| Angreifer auf dem Gerät | wer als uid 0 in `/data/ultar/entwickler` schreiben kann, schaltet den Zugang zum nächsten Start ein und trägt seinen Schlüssel ein. Das können Prozesse mit `file_admin` und Dienste mit uid 0 (`updated`, einmalig `firstboot`) – offen, bis `updated` eine eigene uid hat |
| Fernsteuerung | Bildschirmfoto, Tippen, Wischen nur mit `sharing.remote_control`; Bindung an bestätigte Aktionen fehlt (S5) |

