# Apps und Programme anderer Systeme

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 · Für: App-Entwickler, Prüfer

## Zweck

Jede App läuft in einer eigenen Zelle. Sie sieht nur ihre Dateien, bekommt nur erlaubte Rechte und kann andere nicht stören.

## Was eine App bekommt

| Schutz | Umsetzung |
|---|---|
| Eigene Kennung | Benutzernummer 20000–49999, dauerhaft an App und Unterzeichner gebunden |
| Eigener Dateibaum | System nur lesend, eigene Daten unter `/data`, nichts Ausführbares dort |
| Rechte | aus dem signierten Manifest; Kamera, Mikrofon und Ähnliches fragt das System nach |
| Zwischenspeicher | eigener Cache-Ordner je App, im Store freigebbar |
| Grenzen | Speicher und Prozesszahl aus `[limits]` |
| Netz | nur mit dem Recht `network` |

Zuständig ist der Starter `ultar-launcher`. Er prüft Pakete, legt Zellen an und nimmt Rechte zurück.

## Apps des Systems

Liste mit Rechten, erzeugt aus den Manifesten: [referenz/APPS.md](../referenz/APPS.md). Was ins Desktop-Abbild kommt, legt
`tools/vm/system-apps.sh` fest; was der Store anbietet, `tools/release/apps.list`.

## Eine App bauen

1. Crate unter `apps/ultar-<name>` mit `ultar-app.toml` und `locales/{ar,en,de}.ftl` anlegen; `apps/ultar-pdf` ist ein gutes Vorbild.
2. Zustand, Logik und Ansicht trennen; Dienste nur in `service.rs` ansprechen.
3. Rechte klein halten. Dateien über die Auswahl des Systems öffnen, nicht über Ordnerrechte.
4. Regel für die App in `bus-policy.toml` ergänzen; ein Test hält Regeln und Manifeste zusammen.
5. Tests für Logik, Ablauf und Darstellung in drei Sprachen.
6. Paket `.uap` bauen und signieren (`tools/release/build-apps.sh`).

Verbindliche Regeln: [referenz/APP-REGELN.md](../referenz/APP-REGELN.md).

## Kamera

| Teil | Umsetzung |
|---|---|
| Bilder | `/dev/ultar/kamera` … `kamera4` (je mit `-voll`) → `ultar-camerad`, der einzige Halter des Rechts `camera` → Strom an die App (`ultar-camstream`) |
| Mehrere Kameras | Die App fragt mit der Nummer und erfährt die Anzahl. Der neue Strom beginnt, bevor der alte endet: „Nur diesmal“ gilt weiter |
| Zoom | die Mitte des Bildes, vergrößert (1×, 2×, 4×); bei 1× bleibt das Foto das Bild der Kamera, sonst wird die Mitte neu gepackt |
| Codes | `ultar-codes` liest QR, EAN-13, EAN-8, UPC-A, Code 128 und Code 39 |
| Webadresse | Frage mit dem Namen der Seite, dann `launcher.resolve` und `launcher.start`; Warnung ohne Verschlüsselung, bei einem Namen vor „@“ und bei fremden Buchstaben |
| WLAN-Code | `settings://wifi/join?…` (`ultar-bus`, `NetCode`): Die Einstellungen fragen, erst dann wird verbunden. Das Kennwort steht im Aufruf und im Feld des Dialogs, nie im Bild, in der Zwischenablage oder im Protokoll |

Anordnung: Fenster ab 760 Punkten in einer Zeile, darunter eine eigene Zeile für Zoom und Selbstauslöser, unter 480 Punkten Höhe
alles neben dem Bild (`apps/ultar-camera/src/app_bar.rs`). Eine Kamera mit beweglichem Objektiv wird noch nicht gesteuert.

## Programme anderer Systeme

| Art | Weg | Beleg |
|---|---|---|
| Linux `.deb` | Linux-Bereich auf Basis von Ubuntu | QEMU |
| Windows `.exe`, `.msi` | Wine im Linux-Bereich, gemeinsame Vorlage (rund 390 MB je App) | QEMU: `cmd`, 7-Zip, Installation von Notepad++; Fenster nur unter Linux |
| Android `.apk` | Android-Laufzeit (ART) | QEMU, nur Laufzeit |

`ultar-foreign` erkennt die Datei am Inhalt, ein Verwalter bestätigt die Installation, und jedes Programm bekommt seine eigene Zelle.
Einen unsicheren Modus gibt es nicht. Die Laufzeiten sind signierte Komponenten aus dem Store.

## Bekannte Lücken

- „Im Ordner zeigen“ im Browser öffnet Dateien über den Starter (`ultar-files --select`), mit der ausgewählten Datei.
- `foreign-e2e.sh` ist rot, weil `wineboot -i` mit Fehler endet (OFFEN-PLAN 7.35); es läuft nicht in der CI.
- Farbige Emoji und Bildschirmleser fehlen im Baukasten (OFFEN-PLAN 1.5).
- Ein Test mit einer echten Android-App fehlt (OFFEN-PLAN 3.1).

## Prüfen

```bash
tools/kern-test/launcher-e2e.sh       # Starter und Zellen
tools/kern-test/apps-funktion.sh      # Funktion, Rechte, Absturz der System-Apps
tools/kern-test/foreign-e2e.sh        # Programme anderer Systeme
tools/kern-test/kamera-e2e.sh         # Kamera am Kern, auch zwei zugleich
cargo test -p ultar-camera            # Fenster mit gespielter Kamera
```

## Vertiefung im Archiv

[Starter](../archiv/integration/ultar-launcher.md) · [Store](../archiv/integration/ultar-store.md) ·
[Fremd-Apps](../archiv/integration/ultar-foreign.md) · [Browser](../archiv/integration/ultar-web.md) und
[Engine](../archiv/integration/wpe-engine.md) · [Dateien](../archiv/integration/ultar-files.md) ·
[PDF](../archiv/integration/ultar-pdf.md) · [Telefon](../archiv/integration/ultar-phone.md) ·
[Kamera](../archiv/integration/kamera-app.md)
