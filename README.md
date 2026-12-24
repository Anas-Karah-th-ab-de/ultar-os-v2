# Ultar OS

Stand: 24.12.2026 · geprüft gegen Zweig `offen/abschluss-24-12` · Art: Regel · Gilt: ja

<div dir="rtl">

**نظام تشغيل مستقل من KM Code Craft** — نواة خاصة مكتوبة بلغة Rust، العربية أولاً، للهاتف والحاسوب والخادم.

</div>

Ultar OS is an independent operating system by **KM Code Craft** with its own kernel written in Rust
(the *Ultar kernel*), Arabic as its first language, and one code base for phone, desktop/laptop and server.

**KM Code Craft** · <https://code-craft.tech> · <info@code-craft.tech> · developed by Mohamad Anas Kara Mohamad
(محمد أنس قرة محمد) · names, logo and where they appear: [docs/BRAND.md](docs/BRAND.md)

> **Neuaufbau (v2).** Dieses Repository ordnet Ultar OS in sieben klar getrennte Bereiche. Was läuft und womit es
> belegt ist, steht nur in [docs/STAND.md](docs/STAND.md), alles Offene nur in [docs/OFFEN-PLAN.md](docs/OFFEN-PLAN.md);
> Einstieg in alle Dokumente: [docs/README.md](docs/README.md). Einzelne Teile der alten Oberfläche
> (`platform/ultar-shell`) bestehen noch.

## Produkt und Grenzen

Ausgeliefert ist Release 1 als Version 0.9.9 (Kanal stable, 20.12.2026); `main` trägt 0.9.10. Belegstufen wie in
[docs/STAND.md](docs/STAND.md): **Gerät** (Referenzgerät, auf dem dort genannten Abbild), **QEMU** (CI oder Bau-Rechner),
**Linux** (nur Tests), **gebaut** (kein Lauf). Kein Eintrag „Gerät“ gilt für den heutigen `main`.

| Punkt | Festlegung | Beleg |
|---|---|---|
| Zielplattform | PC mit x86-64 und UEFI, Ausgabe Desktop. Handy und ARM64 gehören nicht dazu: die Oberfläche ist im Baum, einen Kern dafür gibt es nicht | Gerät, QEMU |
| Referenzgerät | Beelink GTi15 Ultra („G1“, Core Ultra 9 285H, [Einzelheiten](devices/beelink-gti15/hardware.md)). Andere Hardware ist nicht freigegeben, auch das ThinkPad P1 Gen 3 nicht | Gerät |
| Voraussetzungen im Code | UEFI, Prozessor mit NX; Intel VT-d oder AMD-Vi – ohne IOMMU bleiben DMA-Geräte auf echter Hardware gesperrt. TPM 2.0 empfohlen (Versiegelung, Untergrenze), sonst Passphrase | Gerät (VT-d), QEMU (AMD-Vi, TPM) |
| Mindestspeicher, Mindestplatte | nicht festgelegt und nicht vermessen. Kleinste geprüfte Umgebung: 1 GiB RAM und 2 GiB Zielplatte für die Installation, 3 GiB RAM für die 15 System-Apps; der Browser darf allein bis 4 GiB nehmen. USB-Stick ab 8 GB | QEMU |
| Installation | vom USB-Stick mit Assistent, Daten immer verschlüsselt. Am G1 ohne Person über eine Vorgabedatei gelaufen. Einen Ablauf zum Entfernen gibt es nicht: die Platte wird neu beschrieben | Gerät, QEMU |
| Update | signiert, in den zweiten Slot, Probestart, Rückfall nach drei Fehlstarts, ältere Fassungen abgelehnt | QEMU; Gerät (Laborabbilder 9014 und 9015, ohne und mit Secure Boot, 24.12.2026) |
| Wiederherstellung | voriger Slot, sonst signiertes Rettungssystem; Datenschlüssel über den 48-stelligen Wiederherstellungsschlüssel. Am G1 startete das Rettungssystem, dort aber ohne Netz und USB-Eingabe. „Reparieren“ ohne Datenverlust ist gebaut, aber noch nicht im Assistenten | QEMU; Gerät (Rettungssystem und Reparieren über die Vorgabedatei, Laborabbild 24.12.2026) |

| Funktion | Beleg |
|---|---|
| Desktop, Sperre, Einstellungen, 15 System-Apps | QEMU; Gerät (Start aller Apps 11.12.2026, einzelne bedient) |
| Kabelnetz (E610), WLAN (BE200, WPA2), USB, Ton, Kamera, NVMe, Intel-Anzeige am ersten Bildschirm | Gerät |
| Eigener Kern mit Zellen, Systemaufruf-Filter, W^X, ASLR/KASLR, DMA-Schutz | QEMU; Gerät |
| Treiber als eigene Prozesse | als Vorgabe nur E610 und abgeschottete LAN-Karten (Gerät bzw. QEMU); USB, Ton, WLAN, Platten, NPU nur mit Schalter; Intel-Grafik und NVIDIA im Kern |
| Linux-Programme (`.deb`) | QEMU; am Gerät nur der Baustein installiert |
| Windows-Programme (Wine) | QEMU, einzelne Programme |
| Android-Programme | Laufzeit in QEMU gestartet, keine echte App belegt |
| Helfer mit lokalem Sprachmodell | Gerät (antwortet), Werkzeuge überwiegend Linux |
| Verbund zwischen Geräten | Linux; zwischen zwei Geräten nicht belegt |

**Nicht unterstützt:** Bereitschaft und Ruhezustand (S3/s2idle), Akku und Thermik über ACPI, IPv6, VPN, Ton über Bluetooth,
NVIDIA-Grafik, HDMI mit 4K60, Fingerabdruck, Netzlaufwerke, PCIe-Hotplug. Am Gerät
unbelegt sind außerdem Drucken und USB4-Docks.

**Geeignet** für Vorführung, technische Bewertung und Pilotversuche auf dem Referenzgerät mit Daten, die anderswo gesichert
sind. **Nicht geeignet** für unersetzliche Daten, Dauerbetrieb ohne Aufsicht oder Umgebungen, die eine Zertifizierung oder eine
Prüfung von außen verlangen – beides gibt es nicht.

**Bekannte Grenzen:** Die Lieferung 0.9.9 hängt noch am Online-Update-Schlüssel; die Offline-Wurzel (Zeremonie 23.12.2026) gilt ab der nächsten Lieferung, Geräte mit alter Wurzel brauchen eine Neuinstallation. Nach außen ist
Netzverkehr erlaubt, solange ihn keine Regel sperrt; von außen ist alles zu außer dem Verbund-Port, solange der Verbund an ist, und kurzen Antworten bei der Druckersuche. Die Versiegelung im TPM ist am
Gerät nur mit dem Laborabbild belegt (24.12.2026). Alles Weitere: [docs/OFFEN-PLAN.md](docs/OFFEN-PLAN.md).

## Aufbau – sieben Bereiche

| # | Bereich | Ordner | Inhalt |
|---|---|---|---|
| 1 | Kernel | `kernel/` | Ultar-Kern: Speicher, Prozesse, Systemaufrufe, Dateisysteme, Netz, Geräte-Busse |
| 2 | Treiber | `drivers/` | signierte Treiberpakete `.utr`, Treiber-Depot für das Installationsmedium |
| 3 | Systemkern | `system/core/`, `system/hal/` | Start, Geräteprofil, Systembus, Sprache, Pakete, Treiberwahl, Hardware-Schnittstelle |
| 4 | Systemdienste | `system/services/` | Netz, Ton, Mobilfunk, VPN, Verbund, Zellen, Sprachmodell … |
| 5 | Plattform | `platform/` | Oberfläche, Tastatur, Fensterverwaltung |
| 6 | System-Apps | `apps/` | Browser, Büro … |
| 7 | Fremd-Apps | `external/` | Pakete für Dienste Dritter |

Abhängigkeiten zeigen nur nach unten; das prüft `ultar-check` bei jeder Änderung.
Ursprünglicher Umbauplan (Verlauf): [docs/PLAN.md](docs/PLAN.md); geltender Stand und Offenes: [docs/STAND.md](docs/STAND.md), [docs/OFFEN-PLAN.md](docs/OFFEN-PLAN.md).

## Grundsätze

- **Eigener Kernel zuerst.** Desktop und Server laufen nur auf dem Ultar-Kern; keine neue Linux-Abhängigkeit.
- **Arabisch zuerst.** Jeder Text entsteht zuerst arabisch, Layout von rechts nach links; Englisch und Deutsch folgen.
- **Fähigkeiten statt Geräteklassen.** Das System richtet sich nach dem, was das Gerät kann (Touch, Akku, Modem,
  zweiter Bildschirm) – Desktop-Modus auch auf Handy und Tablet.
- **Treiber im Installationsmedium.** Signierte Pakete, Auswahl mit Rückfall, ohne Internet installierbar.
- **Leistung ist messbar.** Zielwerte je Gerät als Schranke (Start, Bildzeit, Speicher).
- **Sauberer Code.** Englische Bezeichner, keine Abstürze durch `unwrap`, Texte nur über Schlüssel.

## Neu in v2 (Bausteine; Belegstufe je Baustein: docs/STAND.md)

| Baustein | Aufgabe |
|---|---|
| `system/core/ultar-i18n` | eine Sprachquelle für alles: ar/en/de, arabische Mehrzahl, Hijri-Datum, arabische Suche und Sortierung |
| `system/core/ultar-profile` | Geräteprofil: Bauform, Fähigkeiten, Modus (mobil/Desktop/ohne Bildschirm), sichtbare Einstellungen |
| `system/hal/ultar-hal` | Hardware-Schnittstelle (16 Geräteklassen) mit vollständiger Test-Attrappe |
| `system/core/ultar-bus` | Systembus: Anfragen, Ereignisse, Rechte je Teilnehmer – ohne Polling |
| `system/core/ultar-driverpkg` | Treiberpaket `.utr`, Signaturprüfung, Depot, Zuordnung Gerät → Treiber (Werkzeug `udrv`) |
| `system/core/ultar-devd` | Treiberwahl zur Laufzeit: probieren, prüfen, Rückfall, Quarantäne, merken |
| `tools/ultar-check` | Regelprüfung des Repositories (Bereiche, Hardwarepfade, Texte, Größe, `unsafe` …) |
| `platform/ultar-mobile` | eigene Handy-Oberfläche und Handy-Sperrbildschirm, getrennt vom Desktop ([docs/MOBILE.md](docs/MOBILE.md)) |
| `platform/ultar-shell-host` | Compositor-Anbindung für beide Oberflächen (Flächen, Eingabe, Wischen) – ohne eigene Ansicht |
| `platform/ultar-lock-core` | Zustand der Sperre für alle Geräte: wer entsperren darf, Wartezeit nach Fehlversuchen |

## Bauen und prüfen

```bash
cargo test --workspace --exclude ultar-llm          # alle Tests des Systems
cargo run -p ultar-check -- all                     # Regeln des Repositories
tools/kern-test/ci.sh                               # Ultar-Kern bauen, in QEMU starten, Treiber + Bus prüfen
drivers/depot/build.sh --test-key                   # Treiber-Depot mit Testschlüssel bauen
```

Der Kern-Test braucht `rustc-1.97 cargo-1.97 rust-1.97-src qemu-system-x86 ovmf mtools dosfstools` (Ubuntu 24.04).

## Geräte

- Referenzgerät: Beelink GTi15 Ultra. Das Lenovo ThinkPad P1 Gen 3 ist zurückgestellt (`docs/OFFEN-PLAN.md`, Abschnitt D). Ziele je Rechner:
  [docs/DRIVER-TARGETS.md](docs/DRIVER-TARGETS.md)

## Weitere Dokumente

[Übersicht aller Dokumente](docs/README.md) · [Plan vom 22.11. (Verlauf)](docs/PLAN.md) · [Desktop, Installation, Komponenten](docs/DESKTOP-SPEC.md) · [Stand](docs/STAND.md) · [Treiberziele](docs/DRIVER-TARGETS.md) ·
[Schnittstellen der neuen Bausteine](docs/integration/) · [Texte für die Webseite](docs/homepage/) ·
[Dokumente des Vorgängers](docs/legacy/)

© KM Code Craft · Mohamad Anas Kara Mohamad · [code-craft.tech](https://code-craft.tech)

## Lizenz

Geschlossene Lizenz, alle Rechte vorbehalten: [LICENSE](LICENSE). Zugang zum Repository gibt kein Recht am Code. Teile Dritter stehen unter ihren
eigenen Lizenzen; sie stehen in `tools/ci/fremdbestandteile.toml` und im ausgelieferten System unter `/usr/share/ultar/lizenzen`.
