# Architektur

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Entwickler, Architekten, technische Prüfer

Dieses Dokument zeigt das Ganze. Einzelheiten je Bereich stehen unter [technik/](technik/), Gründe für die Bauweise in
[ENTSCHEIDUNGEN.md](ENTSCHEIDUNGEN.md).

## Das System auf einen Blick

```mermaid
flowchart TB
  A["Apps – jede in eigener Zelle<br/>apps/, external/"]
  P["Plattform: Compositor, Desktop, Sperre, Systemdialoge<br/>platform/"]
  D["Systemdienste: Netz, Ton, Helfer, Verbund, Treiberprozesse<br/>system/services/"]
  S["Systemkern: ultar-init, Systembus, Starter, Pakete, Update<br/>system/core/, system/hal/"]
  K["Ultar-Kern und Lader<br/>kernel/, drivers/"]
  H["Hardware, UEFI, TPM"]
  A --> P --> D --> S --> K --> H
```

Abhängigkeiten zeigen nur nach unten. Das prüft `ultar-check` bei jeder Änderung nach `tools/check-layers.toml`; Altlasten stehen
gezählt in `tools/check-baseline.toml` und dürfen nur weniger werden.

| Bereich | Ordner | Aufgabe | Einzelheiten |
|---|---|---|---|
| Kern | `kernel/` | Speicher, Prozesse, Systemaufrufe, Dateisysteme, Netz, IOMMU, Lader | [technik/kern.md](technik/kern.md) |
| Treiber | `drivers/` | signierte Treiberpakete, reine Treiberlogik | [technik/treiber.md](technik/treiber.md) |
| Systemkern | `system/core/`, `system/hal/` | erster Prozess, Bus, Starter, Pakete, Update, Sprache, Hardware-Schnittstelle | [technik/dienste-und-bus.md](technik/dienste-und-bus.md) |
| Dienste | `system/services/` | Netz, Ton, Konto, Helfer, Verbund, Treiberprozesse | [technik/dienste-und-bus.md](technik/dienste-und-bus.md) |
| Plattform | `platform/` | Fenster, Desktop, Sperre, Tastatur, Baukasten `ultar-ui` | [technik/oberflaeche.md](technik/oberflaeche.md) |
| Apps | `apps/`, `external/` | System-Apps, Ultar Office, Fremd-Apps | [technik/apps.md](technik/apps.md) |
| Server | `server/` | Konto, Store, Updates, Verbund-Relais, Signierdienst | [technik/server.md](technik/server.md) |

## Vom Einschalten bis zum Desktop

```mermaid
flowchart LR
  F["UEFI<br/>Secure Boot"] --> L["ultar-loader<br/>prüft Signatur, wählt Slot A/B, misst ins TPM"]
  L --> K["Ultar-Kern<br/>Systempartition nur über Verity"]
  K --> I["ultar-init<br/>erster Prozess"]
  I --> D["Dienste, je mit eigener Kennung"]
  D --> C["Compositor und Sperrbildschirm"] --> S["Desktop"]
  L -.->|"kein Slot startbar"| R["Rettungssystem"]
```

Ablauf, Partitionen und Rückfall: [technik/start-und-update.md](technik/start-und-update.md).

## Wie die Teile miteinander reden

- **Systembus.** Programme des Systems sprechen nur über `ultar-busd`: typisierte Aufrufe und Themen über Unix-Sockets. Erlaubt ist
  nur, was `rootfs/etc/ultar/bus-policy.toml` der jeweiligen Kennung erlaubt.
- **Dateien als offene Deskriptoren.** Eine App bekommt die gewählte Datei geöffnet, nie einen Pfad.
- **Fenster.** Der Compositor vergibt Rollen wie Sperre oder Systemdialog nur an die Kennungen aus `compositor-rights.toml`.
- **Geräte.** Ein Treiberprozess erreicht genau ein Gerät über `/dev/ultar/pci`; DMA geht nur in seinen eigenen Speicherbereich.
- **Personen.** Angemeldet ist immer eine Person. Ihre Dateien, App-Daten und Rechte liegen vorn, die der anderen sind weggeräumt und nur dem
  Starter erreichbar. Einzelheiten: [technik/dienste-und-bus.md](technik/dienste-und-bus.md).

## Beispiel: Eine App öffnet eine Datei

```mermaid
sequenceDiagram
  participant A as App (Zelle)
  participant B as Systembus
  participant L as Starter
  participant F as Dateien
  participant P as Person
  A->>B: launcher.pick
  B->>L: erlaubt laut Bus-Regel
  L->>F: Auswahlfenster öffnen
  P->>F: wählt eine Datei
  F->>L: Auswahl
  L->>A: offener Deskriptor, kein Pfad
```

## Größenordnung

Gezählt am 26.12.2026 mit `git ls-files '*.rs' | xargs cat | wc -l` und dem gleichen Aufruf je Ordner.

| Bereich | Zeilen Rust | Testfunktionen |
|---|---|---|
| `system/` | 524 000 | 5 250 |
| `platform/` | 287 000 | 2 220 |
| `apps/` | 257 000 | 2 480 |
| `kernel/` | 110 000 | 100 (dazu Prüfprogramme in C und Läufe in QEMU) |
| `drivers/` | 93 000 | 1 180 |
| `server/`, `tools/`, `external/` | 75 000 | 940 |

## Wichtige Pfade

| Pfad im laufenden System | Inhalt |
|---|---|
| `/etc/ultar/services/*.toml` | Dienstdateien; Übersicht: [referenz/DIENSTE.md](referenz/DIENSTE.md) |
| `/etc/ultar/ids.toml`, `/etc/ultar/bus-policy.toml` | feste Kennungen, Regeln des Systembusses |
| `/etc/ultar/trusted-keys`, `/etc/ultar/update-keys` | Schlüssel, denen das Gerät vertraut |
| `/data/ultar/programs/<id>` | installierte Apps |
| `/data/ultar/areas/` | Dateien der Person, die angemeldet ist |
| `/data/ultar/people/<uid>/` | Dateien und App-Daten der übrigen Personen |
| `/data/ultar/<dienst>` | Daten je Dienst |

| Pfad im Repository | Inhalt |
|---|---|
| `rootfs/` | Dateien, die unverändert ins Abbild kommen |
| `tools/kern-test/` | Kern bauen und in QEMU prüfen |
| `tools/vm/` | Abbilder bauen, virtuelle Maschinen |
| `tools/release/` | Lieferung, Signieren, Webseite |

## Bekannte Schwächen der Bauweise

| Schwäche | Folge | Nummer |
|---|---|---|
| Intel-Grafik läuft im Kern | ein Fehler dort hält das System an | OFFEN-PLAN 7.24, 7.31 |
| USB, Ton, WLAN und Startplatte ab Werk im Kern | Prozessbetrieb ist gebaut, je Klasse schaltbar, aber am Gerät noch nicht freigegeben | OFFEN-PLAN 7.24 |
| Alte Oberfläche `platform/ultar-shell` noch im Repository | rund 70 Prozent der geduldeten Regelverstöße | – |
| Kein Schlafzustand, keine Akku-Steuerung | nicht für Laptops geeignet | – |
| Eine Person zur Zeit, keine Verschlüsselung je Person | wer den Kern überwindet, sieht alle Personen | – |
| IPv6 gebaut, aber ausgeliefert ausgeschaltet | Geräte sind nur über IPv4 im Netz | OFFEN-PLAN 3.18 |
