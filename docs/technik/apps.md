# Apps und Programme anderer Systeme

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 und PR #236 · Für: App-Entwickler, Prüfer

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
| Dateien der Person | nur, was sie im Auswahlfenster „Dateien“ wählt; der Rahmen nennt die App, die fragt |

Zuständig ist der Starter `ultar-launcher`. Er prüft Pakete, legt Zellen an und nimmt Rechte zurück.

- **Eine Person, ein Bestand.** Ohne angemeldete Person startet keine App. Dateien, App-Daten und Rechte gehören der Person, die vorn ist;
  die der anderen liegen unter `/data/ultar/people/`, wo nur der Starter hinkommt. Beim Wechsel tauscht er sie aus. Bricht der Tausch ab,
  liegt danach trotzdem genau eine Person ganz vorn (Linux, 25.12.2026; Wechsel am Gerät, 25.12.2026).
- **Zweite Datei.** Ist eine App schon offen, öffnet die nächste Datei ein weiteres Fenster oder das vorhandene nimmt sie an.
- **Neuer Schlüssel eines Herausgebers** gilt nur, wenn der alte ihn unterschrieben übergibt (`ultar_pkg::handover`). Sonst ist es eine andere App.
- **Große Pakete** liest der Starter stückweise: Ultar Office mit 98 MiB brauchte am Gerät höchstens 47 von 64 MiB (25.12.2026).

## Apps des Systems

Liste mit Rechten, erzeugt aus den Manifesten: [referenz/APPS.md](../referenz/APPS.md). Was ins Desktop-Abbild kommt, legt
`tools/vm/system-apps.sh` fest; was der Store anbietet, `tools/release/apps.list`.

### Kalender

Die App `ultar-calendar` zeigt Monat und Termine; die Termine selbst hält der Dienst `ultar-calendard`, je Person eine geprüfte Datei mit
höchstens 4096 Einträgen. Er kennt Serien, ganze Tage, Zeitzonen und Erinnerungen und läuft nur, wenn jemand fragt oder eine Erinnerung
bevorsteht. Eine `.ics`-Datei liest die App in ihrer Zelle (`ultar-ical`): Der Dienst sieht die fremde Datei nie, und nichts kommt in den
Kalender, bevor die Person „Übernehmen“ drückt. Eine beschädigte Datei überschreibt er nicht.
Beleg: Linux, 25.12.2026; auf dem Kern und am Gerät offen (OFFEN-PLAN 11.14).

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

Im Reiter „Dokument“ liest „Text erkennen“ das Blatt, das die Kamera zeigt, geradegerückt wie eine Seite, und bietet den Text zum
Kopieren an. Die gescannten Seiten liest der Dienst nebenher; ihre Worte liegen im PDF unsichtbar über dem Bild. Wer speichert, bevor
alles gelesen ist, wartet kurz oder nimmt „Ohne Text speichern“ (`app_text.rs`; Linux, 25.12.2026).

Anordnung: Fenster ab 760 Punkten in einer Zeile, darunter eine eigene Zeile für Zoom und Selbstauslöser, unter 480 Punkten Höhe
alles neben dem Bild (`apps/ultar-camera/src/app_bar.rs`). Eine Kamera mit beweglichem Objektiv wird noch nicht gesteuert.

## Schwärzen

Was die Person schwärzt, ist danach nicht verdeckt, sondern weg. Sie tippt Wörter an oder zieht Bereiche auf.

| App | Was geschieht | Code |
|---|---|---|
| PDF-Leser | Die Seite wird gezeichnet, geschwärzt und als Bild an ihre Stelle gesetzt; die sichtbaren Worte außerhalb der Flächen bleiben als unsichtbarer Text. Die unsichtbare Textschicht eines Scans geht ganz weg, denn niemand sieht, was sonst noch in ihr steht; „Text erkennen“ liest die geschwärzte Seite neu aus ihrem Bild. Die Datei entsteht neu, nur aus dem, was noch gebraucht wird: ohne frühere Fassungen, alte Seite, Links, Notizen und Felder dieser Seite, Strukturbaum und Signaturen | `ultar-office` `pdfedit/redact.rs`, `ultar-pdf` `edit_black.rs` |
| Bilder | Die Bildpunkte werden übermalt; gespeichert wird eine neue Datei | `ultar-images` `app_black.rs` |

Bevor der PDF-Leser die neue Datei nimmt, öffnet er sie wieder: Ist eine Fläche nicht schwarz oder ein Wort darin noch lesbar, gibt es
keine Datei. Bis zum Speichern bringt „Rückgängig“ alles zurück. Beleg: Linux, 25.12.2026, auch an Dateien aus Chrome und LibreOffice.
Die Tafeln sind Entwürfe (`design/entwuerfe/texterkennung.py`); die Freigabe des Inhabers steht aus.

## Programme anderer Systeme

| Art | Weg | Beleg |
|---|---|---|
| Linux `.deb` | Linux-Bereich auf Basis von Ubuntu, Wayland und X11 | QEMU/KVM, 25.12.2026: Fenster von `nedit` und `mousepad`, Text getippt |
| Windows `.exe`, `.msi` | Wine im Linux-Bereich, gemeinsame Vorlage (rund 390 MB je App) | QEMU/KVM, 25.12.2026: `cmd`, 7-Zip, Installation von Notepad++; Fenster nur unter Linux |
| Android `.apk` | Android-Laufzeit (ART); 256 MB Heap ab 4 GiB Speicher, darunter kleiner | QEMU, nur Laufzeit |

`ultar-foreign` erkennt die Datei am Inhalt, ein Verwalter bestätigt die Installation, und jedes Programm bekommt seine eigene Zelle.
Einen unsicheren Modus gibt es nicht. Die Laufzeiten sind signierte Komponenten aus dem Store. Auch diese Programme bekommen Dateien nur
über das Auswahlfenster des Systems. 17 Angriffe eines Linux-Programms aus seiner Zelle kamen nicht durch (QEMU/KVM, 25.12.2026).

## Bekannte Lücken

| Lücke | Nummer |
|---|---|
| Fenster von Windows-Programmen auf dem Ultar-Kern sind noch nicht belegt | OFFEN-PLAN 2.19 |
| Eine echte Android-App mit Fenster ist nie gelaufen | OFFEN-PLAN 3.1 |
| Kein Programm eines anderen Systems wurde am Gerät installiert und benutzt; dort wurde nur das Angebot im Store geprüft | OFFEN-PLAN 2.20, 2.21a |
| Ultar Office: Öffnen, Ändern und Speichern am Gerät | OFFEN-PLAN 11.4 |
| Drucken: nur gegen einen Ersatzdrucker unter Linux geprüft | OFFEN-PLAN 11.20 |
| Untertitel, die als Bilder im Film liegen | OFFEN-PLAN 9.7c |

## Prüfen

```bash
tools/kern-test/launcher-e2e.sh       # Starter und Zellen
tools/kern-test/apps-funktion.sh      # Funktion, Rechte, Absturz der System-Apps
tools/kern-test/foreign-e2e.sh        # Programme anderer Systeme
tools/kern-test/foreign-app-kern.sh   # ihr Fenster auf dem Kern
tools/foreign/geraet-fremd.sh         # am Gerät
tools/kern-test/kamera-e2e.sh         # Kamera am Kern, auch zwei zugleich
cargo test -p ultar-camera            # Fenster mit gespielter Kamera
cargo test -p ultar-pdf -p ultar-images --test black   # Schwärzen; geprüft an der geschriebenen Datei
```

## Vertiefung im Archiv

[Starter](../archiv/integration/ultar-launcher.md) · [Store](../archiv/integration/ultar-store.md) ·
[Fremd-Apps](../archiv/integration/ultar-foreign.md) · [Browser](../archiv/integration/ultar-web.md) und
[Engine](../archiv/integration/wpe-engine.md) · [Dateien](../archiv/integration/ultar-files.md) ·
[PDF](../archiv/integration/ultar-pdf.md) · [Telefon](../archiv/integration/ultar-phone.md) ·
[Kamera](../archiv/integration/kamera-app.md)
