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

Was mehrere Apps brauchen, liegt in eigenen Kisten: Rechtschreibung mit F7 in `apps/ultar-spelling` (Editor, Dokument, Tabelle),
Dateiauswahl in `ultar-pick`. Gespeichert wird auf einem eigenen Faden; solange steht „wird gespeichert“ unten im Fenster, und das
Schließen wartet darauf.

## Apps aus der Werkstatt

Der App-Builder setzt sie aus geprüften Bausteinen zusammen (`apps/ultar-appkit`) und signiert sie mit dem Schlüssel des Geräts;
sie heißen `local.<name>` und laufen im Profil `app.standard`, ohne Netz und ohne Ordner der Person.

| Fähigkeit | Weg |
|---|---|
| Tabelle einlesen | die Person wählt die Datei in „Dateien“; Spalten nach Namen, Vorhandenes bleibt, vor dem Übernehmen eine Frage |
| Tabelle oder PDF ablegen | die Person wählt den Ort; Text aus der App wird nie zur Formel |
| Code scannen | Kameradienst, zwei gleiche Bilder nacheinander zählen; das System fragt die Person und nennt die App „auf diesem Gerät gebaut“ |

Die Rechte leitet `kit.rs` aus dem Bauplan ab: Kamera und Dateiauswahl bekommt nur, wer den Baustein hat. Die Kamera darf im
Standardprofil nur eine App dieses Geräts anmelden (`Profile::of`), keine aus dem Store.

## Datensicherung

`apps/ultar-backup` sichert die Bereiche der Person (Dokumente, Bilder, Videos, Musik, Schreibtisch, Downloads, persönlicher Ordner)
auf ein Laufwerk, nicht die Daten der Apps und nicht die Einstellungen.

- **Format:** `Ultar-Backup/<Zufallsname>/` im offenen Format von restic, geschrieben mit `rustic_core`. Jedes Stück liegt einmal da,
  gepackt und verschlüsselt; Namen und Inhalte sind auf dem Laufwerk nicht zu lesen.
- **Schlüssel:** Die Passphrase (mindestens 10 Zeichen) öffnet die Sicherung überall. Das Gerät behält den Schlüssel, nicht die
  Passphrase, im Datenbereich der App (`backup.json`, nur für die App lesbar).
- **Von selbst:** Ein Hintergrundprogramm folgt `backup.enabled`, `.schedule`, `.time` und `.keep_versions`. Ist das Laufwerk nicht da,
  sichert es, sobald es wieder da ist, und erinnert nach einigen Tagen. Es sieht nur die Dateien der Person, die vorn ist.
- **Abbruch:** Jede Datei bekommt ihren Namen erst, wenn sie auf dem Laufwerk steht, die Fassung zuletzt. Bricht ein Lauf ab, bleiben
  die früheren Fassungen, wie sie waren.
- **Zurückholen:** immer ein ganzer Bereich in einen neuen Ordner der Dokumente; überschrieben wird nichts.

Netzfreigabe und Ultar-Konto als Ziel fehlen.

## Programme anderer Systeme

| Art | Weg | Beleg |
|---|---|---|
| Linux `.deb` | Linux-Bereich auf Basis von Ubuntu | QEMU |
| Windows `.exe`, `.msi` | Wine im Linux-Bereich, gemeinsame Vorlage (rund 390 MB je App) | QEMU: `cmd`, 7-Zip, Installation von Notepad++; Fenster nur unter Linux |
| Android `.apk` | Android-Laufzeit (ART) | QEMU, nur Laufzeit |

`ultar-foreign` erkennt die Datei am Inhalt, ein Verwalter bestätigt die Installation, und jedes Programm bekommt seine eigene Zelle.
Einen unsicheren Modus gibt es nicht. Die Laufzeiten sind signierte Komponenten aus dem Store.

## Bekannte Lücken

- „Im Ordner zeigen“ im Browser geht nicht: Er ruft `ultar-files --select`, das Dateien nicht kennt (OFFEN-PLAN 11.25).
- `foreign-e2e.sh` ist rot, weil `wineboot -i` mit Fehler endet (OFFEN-PLAN 7.35); es läuft nicht in der CI.
- Farbige Emoji und Bildschirmleser fehlen im Baukasten (OFFEN-PLAN 1.5).
- Ein Test mit einer echten Android-App fehlt (OFFEN-PLAN 3.1).
- Kamera in einer gebauten App und Sicherung auf einen echten Stick sind am Gerät noch nicht gelaufen (OFFEN-PLAN 11.13, 11.23).

## Prüfen

```bash
tools/kern-test/launcher-e2e.sh       # Starter und Zellen
tools/kern-test/apps-funktion.sh      # Funktion, Rechte, Absturz der System-Apps
tools/kern-test/foreign-e2e.sh        # Programme anderer Systeme
cargo test -p werkstatt-e2e           # gebaute App: Tabelle, Kamera, Ablegen
cargo test -p ultar-backup            # Sicherung: Fassungen, Abbruch, Schaden, Fenster
```

## Vertiefung im Archiv

[Starter](../archiv/integration/ultar-launcher.md) · [Store](../archiv/integration/ultar-store.md) ·
[Fremd-Apps](../archiv/integration/ultar-foreign.md) · [Browser](../archiv/integration/ultar-web.md) und
[Engine](../archiv/integration/wpe-engine.md) · [Dateien](../archiv/integration/ultar-files.md) ·
[PDF](../archiv/integration/ultar-pdf.md) · [Telefon](../archiv/integration/ultar-phone.md)
