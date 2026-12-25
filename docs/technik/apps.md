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

### Bilder

`ultar-images` zeigt JPEG, PNG, GIF, WebP, BMP, TIFF und SVG; was eine Datei ist, sagt ihr Inhalt, nicht ihr Name.

| Teil | Umsetzung |
|---|---|
| Zeichnung (SVG) | malt ein zweiter Prozess derselben App ohne Rechte (`apps/ultar-apart`): kein Programm, keine Datei, 1 GiB Adressraum, höchstens 20 s. Er endet sofort, wenn die Person weitergeht |
| Zuschneiden, Drehen, Schwärzen | nur im Speicher; „Speichern unter“ schreibt über das Auswahlfenster eine neue Datei (ein JPEG bleibt eines, sonst PNG) ohne Angaben zu Ort und Kamera. Bevor etwas verloren geht, fragt die App |
| Diaschau | ganzer Bildschirm, hält ihn wach, überspringt Unlesbares |
| Als Hintergrund | Die App rechnet das Bild auf die Größe des Bildschirms (`shell.wallpaper_room`) und gibt der Hülle nur Bildpunkte in einem Speicher-Deskriptor (`shell.wallpaper`, höchstens 4096 × 2304). Die Hülle liest keine Bilddatei. Sie behält die Punkte je Person (`/data/ultar/desktop/<person>/wallpaper.rgb`) und stellt `appearance.wallpaper.mode` um |

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-images -p ultar-apart`, `ultar-desktop --test e2e_wallpaper`); am Gerät offen (OFFEN-PLAN 9.12).

### Medien

`ultar-media` spielt Musik, H.264 in MP4 und MKV und die AVI-Videos der Kamera (`platform/ultar-playback`, alles in Software).

| Teil | Umsetzung |
|---|---|
| Untertitel als Text | Spuren in MP4 und MKV oder eine Datei daneben (`.srt`, `.vtt`, `.ass`, `.ssa`); die Zeile steht unter dem Film |
| Untertitel als Bilder | Blu-ray (PGS: Spur in MKV oder `.sup`) und DVD (VobSub: Spur in MKV oder `.idx` mit `.sub`). `platform/ultar-subpictures` liest sie ohne fremden Code; ein Bild hat höchstens 4096 Punkte je Seite und 4 Millionen im Ganzen. Sie liegen an der Stelle der Scheibe über dem Film, in kleinen Fenstern größer. Suchen und Malen laufen neben dem Fenster |
| Wiedergabeliste | rollt für sich: ab 640 Punkten Breite an der Seite, sonst unter dem Spieler. In einem Ordner mit Hunderten Dateien zeigt sie die 200 um die laufende |
| Werkzeuge | unter 1024 Punkten nur die Zeichen; was an ist, hat ein zweites Zeichen daneben. Am Handy zwei Zeilen |

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-subpictures -p ultar-playback -p ultar-media`; ffmpeg liest die Prüfdateien und zeigt dasselbe Bild;
Fuzz-Ziel `subpictures` in `tools/fuzz`); Film mit Ton am Gerät offen (OFFEN-PLAN 9.7a).

### Drucken

Apps mit „Drucken“ setzen die Seiten selbst (`apps/ultar-printing`) und reichen PDF oder PWG-Raster über eine Pipe an `ultar-printd`.

- Der Dienst liest kein Dokument. Er spricht IPP Everywhere, nur im Heimnetz, und fragt vor jedem Drucker und jedem Auftrag im Systemfenster.
- Kann der Drucker verschlüsseln, merkt sich der Dienst beim Hinzufügen seinen Schlüssel und nimmt danach nur noch ihn. Zeigt er einen anderen,
  fragt das System, bevor etwas gesendet ist. Kann er es nicht, steht das im Dialog.
- Ohne echten Drucker prüfen: `python3 tools/druck/ersatzdrucker.py` ist ein Drucker als Programm. Er meldet sich im Netz, legt jeden Auftrag ab
  und beschreibt ihn in einer Zeile.

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-print -p ultar-printing`); am Gerät offen (OFFEN-PLAN 11.20).

### Dokument und Tabelle

`ultar-doc` und `ultar-sheet` lesen und schreiben Word- und Excel-Dateien mit eigenem Code (`apps/ultar-office`). Sie gehören zum
Handy-Abbild; der Desktop hat dafür Ultar Office.

| Teil | Umsetzung |
|---|---|
| Was verloren ginge | `docx::lossy_features` und `xlsx::lossy_features` nennen beim Öffnen jeden Teil, den das Modell nicht trägt. Die Tabelle zeigt ihn in einer eigenen Ansicht (Inhalte, Aussehen, was bleibt), aus der Leiste jederzeit wieder; das Dokument in einer Meldung |
| Original | vor dem ersten Speichern als „….original.xlsx“ oder „….original.docx“ daneben. Ist dort kein Platz (einzeln übergebene Datei, `.xlsm`), fragt „Speichern“ nach einer neuen Datei |
| Formeln | Tabellenspalten und benannte Bereiche werden beim Lesen zu Zellen (`xlsx/names.rs`). Wo ein Wert gefragt ist, gilt der in der eigenen Zeile oder Spalte; wo viele gefragt sind, rechnet die Formel Feld für Feld (`sheet_blocks.rs`) |
| Prüfdateien | von Excel und Word selbst gespeichert, aus Apache POI (`apps/ultar-office/tests/fixtures/poi`, Apache-Lizenz 2.0) |
| Zeit am Gerät | `tools/kern-test/buero-zeit.sh proben` baut die Zeitprüfungen als Programme ohne Bibliotheken; am Gerät misst `sh geraet-medien.sh zeit` Öffnen, Rollen, Tippen und Speichern gegen die Vorgaben |

Beleg: Linux, 25.12.2026 (`cargo test -p ultar-office -p ultar-sheet -p ultar-doc`); Zeiten am Gerät offen (OFFEN-PLAN 9.14).

### Bilder, Medien und Drucken am Gerät prüfen

`tools/kern-test/geraet-medien.sh` läuft in Ultar als root und braucht den Ordner `proben` daneben (`geraet-medien-proben.py`). `vor` legt
Prüfdateien in die Ordner der Person, `auf text|film|drucken|word|excel|powerpoint` öffnet sie, `nach` liest ab, was die Apps daraus gemacht
haben. Letzte Zeile: „GERAET-MEDIEN: ALLES OK“. Medien und Bilder schreiben dafür ins Protokoll, wie lange gespielt, wie viel Ton angenommen
und wie viele Textzeilen gelesen wurden, nie einen Namen.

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

## Prüfen

```bash
tools/kern-test/launcher-e2e.sh       # Starter und Zellen
tools/kern-test/apps-funktion.sh      # Funktion, Rechte, Absturz der System-Apps
tools/kern-test/foreign-e2e.sh        # Programme anderer Systeme
tools/kern-test/foreign-app-kern.sh   # ihr Fenster auf dem Kern
tools/foreign/geraet-fremd.sh         # am Gerät
tools/kern-test/kamera-e2e.sh         # Kamera am Kern, auch zwei zugleich
cargo test -p ultar-camera            # Fenster mit gespielter Kamera
```

## Vertiefung im Archiv

[Starter](../archiv/integration/ultar-launcher.md) · [Store](../archiv/integration/ultar-store.md) ·
[Fremd-Apps](../archiv/integration/ultar-foreign.md) · [Browser](../archiv/integration/ultar-web.md) und
[Engine](../archiv/integration/wpe-engine.md) · [Dateien](../archiv/integration/ultar-files.md) ·
[PDF](../archiv/integration/ultar-pdf.md) · [Bilder](../archiv/integration/ultar-images.md) ·
[Medien](../archiv/integration/ultar-media.md) · [Drucken](../archiv/integration/ultar-print.md) · [Telefon](../archiv/integration/ultar-phone.md) ·
[Kamera](../archiv/integration/kamera-app.md)
