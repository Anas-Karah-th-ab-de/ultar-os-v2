# Ultar OS v2 – Stand

Stand 05.12.2026 · `main` 5f80fbb1 · KM Code Craft

Das **einzige** Stand-Dokument: was läuft und womit es belegt ist. Was offen ist, steht in `docs/OFFEN-PLAN.md`
und nur dort. Einzelheiten je Baustein: `docs/integration/`. Frühere Fassungen und der Verlauf der Wellen
(23.11.–04.12.) stehen in der Git-Historie (frühere Stand-Datei, bis Commit b9056da5).

Belegstufen: **Gerät** = am Beelink GTi15 Ultra gelaufen · **QEMU** = in QEMU/CI auf dem Bau-Rechner gelaufen ·
**Linux** = als Test unter Linux gelaufen · **gebaut** = Code auf `main`, kein Lauf · **unbelegt** = hier nicht
nachprüfbar. Eine Zeile ohne „Gerät“ ist am Gerät nicht belegt.

## 1. Am Gerät belegt (Beelink, Abbild `1e1526d`, 05.12.2026)

| Was | Ergebnis |
|---|---|
| Start direkt auf dem Gerät | läuft |
| NVMe mit Unterbrechungen (MSI-X) und Startwächter | läuft |
| Intel-Anzeige, Type-C ohne Dock | `tc=…6:legacy` |
| Bluetooth-Firmware (im Release-Bau) | wird geladen |
| Deskriptor-Übergabe am Bus (`fd_pass`) | 5 von 5 |
| Dateien über den Starter (`files_gate`) | 3 von 4 |
| Rechenaufgaben in einer Zelle (`jobs`) | 9 von 10 |

Früher am Gerät belegt (Fachdokument in Klammern): Intel-Anzeige mit Moduswechsel, zweitem Bildschirm, Hotplug
(`integration/intel-display.md`) · WLAN BE200 mit Suche, WPA2/WPA3, DHCP (`integration/wlan.md`) · Grafikkern und
`/dev/dri/renderD128` (`integration/intel-gt.md`) · NPU-Schnittstelle `/dev/accel/accel0` über VFIO
(`integration/intel-npu.md`) · USB4-Host-Router über VFIO (`integration/usb4.md`) · NTFS/exFAT nur lesend ·
Helfer mit dem 35B-Modell auf der Grafikeinheit (`integration/ultar-agentd.md`). Stand je Treiber:
`docs/TREIBER-STAND.md`.

### Nachtrag 05.12.2026, Abbild `634cfaa4` (b9056da5 + WLAN-MIC-Korrektur + Bluetooth-Einordnung)

- Leerlauf ≈ 97 % über 16 Kerne (10-s-Messung, zweimal); kein Hänger beim Start (Aussage des Inhabers, ein Start).
- `fd_pass` 5/5 · `jobs` nacheinander 10/10, parallel 3/10 (ungeklärt) · `fdtest` 142 ok-Zeilen · `weckziel` zweimal ok.
- `handover` 10/16: zwei echte Befunde (zweites Speichern abgelehnt; andere Inode nach dem Speichern), vier Tests
  scheitern nur an `symlink()` = EPERM in `/tmp` · `files_gate` 6/7 (derselbe Symlink-Grund). Siehe OFFEN-PLAN 6.1, 3.13.
- `ultar-devd-seat` uid 848, nur Kern-Recht `device_nodes` · NVMe mit MSI-X (0 Fertigmeldungen ohne Unterbrechung).
- WLAN (BE200): Firmware und Netzsuche laufen; seit der MIC-Korrektur **kein Verbindungsversuch** → Beitritt unbelegt.
- Weck-IPI (Vektor 0x42) 12–16 Tsd./s im Leerlauf; ext4 ohne Inode-/Verzeichnis-Zwischenspeicher (OFFEN-PLAN 3.11, 3.12).
- xHCI-Unterbrechung ist im Code abgeschaltet (`USE_INTERRUPT = false`), nicht am Gerät belegt (OFFEN-PLAN 4.7b).

## 2. Nur in QEMU belegt – am Gerät offen

| Was | Ergebnis in QEMU |
|---|---|
| Warten je Objekt / Weck-Flut (`architecture/adr-warten-je-objekt.md`) | idle 37,2 % → 99,81 % |
| Kern-Deskriptoren (`fdtest`) | 143 Prüfungen |
| `seat` als Benutzer 848 mit dem Kern-Recht `device_nodes` | läuft |
| Konsolen-Sperre (Kern-Konsole nur mit Entwicklerzugang) | `konsole-zu.sh` |
| 3.7 S1–S3 (Installer-Teile aus dem Kern, `architecture/kern-altlast-3.7.md`) | AB-TEST 44 Prüfungen |
| Android-Laufzeit (ART) auf dem Ultar-Kern | läuft; Test mit einer echten App offen |
| NVMe/AHCI mit Unterbrechungen, große Dateien, mehrere Kerne, Leichtschlaf, virtio-gpu, USB-Tonkarten | CI auf .8 |

## 3. Offen oder ungeklärt (Kurzfassung; Liste und Reihenfolge: `docs/OFFEN-PLAN.md`)

- `vmware-input-e2e usb-xga`: „high contrast did not survive a restart“.
- Hänger in der Geräteerkennung am Beelink (nicht bei jedem Start), Ursache ungeklärt.
- TCP/UDP und die Konsole warten weiter global.
- Thunderbolt-Modus der Anzeige (4.4): ohne Dock unbelegt.
- `stage0` läuft in der Startkette des Beelink nicht.
- Dateien im Verbund: nur unter Linux getestet. „An Gerät senden“: ohne Menüeintrag.
- 3.7 S4 (Kern-Installer löschen): erledigt 05.12. (auf `main`, in QEMU belegt); offen S5–S7.

## 4. Was auf `main` ist (Bausteine)

| Bereich | Stand | Fachdokument |
|---|---|---|
| Kern (`kernel/ultar-kern`) | eigener Rust-Kern, startet per UEFI; Zellen (Namensräume), Speichergruppen, Rechte je Prozess, A/B-Start | `integration/kernel-*.md`, `integration/boot-ab.md` |
| Start und Dienste | `ultar-init`, Dienste bei Bedarf, Systembus `ultar-busd` | `integration/ultar-init.md`, `ultar-bus.md`, `system-services.md` |
| Oberfläche | Compositor, Desktop-Hülle, Handy-Oberfläche, Sperre, Systemdialoge, Einstellungen | `COMPOSITOR.md`, `DESKTOP-SPEC.md`, `MOBILE.md`, `integration/ultar-compositor.md`, `desktop-shell.md`, `settings-wiring.md` |
| Starter und Store | Zellen je App, signierte Pakete, Store mit Fortschritt | `integration/ultar-launcher.md`, `ultar-store.md` |
| Apps | Dateien, Editor, Dokument, Tabelle, PDF, Bilder, Medien, Datenträger, Kamera, Telefon, Browser | `APP-RULES.md`, `integration/ultar-*.md` |
| Fremd-Apps | Linux, Windows (Wine), Android (ART) in Zellen | `FREMD-APPS.md`, `integration/ultar-foreign.md` |
| Installation, Updates | Installer mit Oberfläche, LUKS2, A/B-Update, Signatur | `integration/installer-boot.md`, `SYSTEM-UPDATE.md`, `integration/release.md` |
| Veröffentlichen | über Firmenportal und Release-Server, mit echtem Signierdienst gelaufen (Store 02./03.12., System-Update 0.9.0 und drei Komponenten 03.12.) | `integration/portal-publish.md` |
| Helfer | `ultar-agentd`, Modell-Dienst, Texterkennung | `HELFER-AYO-PLAN.md`, `integration/ultar-agentd.md`, `texterkennung.md` |
| Verbund | Kopplung, Zwischenablage, Anrufe, Weitergeben, Dateien über den Starter, Rechenaufgaben in Zellen; bei der Installation wählbar | `integration/ultar-mesh.md`, `mesh-*.md` |
| Sicherheit | bewusst root, begründet: `updated`, `firstboot`, `verbund`, `ultar-sshd`; alle anderen Dienste mit eigenem Benutzer | `ARCHITECTURE-DECISION-SECURITY.md`, `ROADMAP-SECURITY.md` |

Gestrichen: das alte Linux-Abbild; Updates alter A30-Installationen. Der A30-Baum (`devices/a30/`) und die
Dokumente des Vorgängers (`docs/legacy/`) beschreiben **nicht** den Stand von v2.

## 5. Namen, die doppelt belegt sind

**S1–S12** Treiber/Server (`DRIVER-TARGETS.md`) ≠ **S1–S8** Sicherheits-Fahrplan (`ROADMAP-SECURITY.md`) ≠
**S-4…S-15** Befunde (`review/OFFENE-BEFUNDE.md`) ≠ **S0–S7** Schritte von 3.7 (`architecture/kern-altlast-3.7.md`).
Immer mit Dokument nennen.
