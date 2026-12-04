# Dateien – neuer Explorer, Systemauswahl, Teilen zwischen Bereichen

KM Code Craft · Ultar OS v2 · Plan vom 03.12.2026 · vom Inhaber am 03.12.2026 zur Umsetzung freigegeben
(Entscheidungen E1–E4 wie empfohlen). Gehört zu DESKTOP-SPEC §5.3/§9, FREMD-APPS, OFFEN-PLAN 9.

Auftrag: moderner Datei-Explorer nach dem Vorbild von Windows; er erreicht **alle abgetrennten Bereiche**
(Zellen, Apps aus anderen Systemen), USB usw.; **nirgendwo wird ein Pfad eingetippt** – die Datei wird immer
im Dateifenster gesucht; Dateien und Ordner lassen sich **zwischen den Bereichen teilen**.

## 1. Leitbild (Windows 11 Explorer, eigene Gestaltung)

| Teil | Verhalten |
|---|---|
| **Start** | zuletzt benutzt, angeheftete Ordner |
| **Dieses Gerät** | Kacheln mit Belegungsbalken: interner Speicher, weitere Partitionen, USB, SD, Handy am Kabel. Keine Laufwerksbuchstaben: Name + Symbol |
| **Bereiche** | jeder abgetrennte Teil als Ort (Linux-Programme, Windows-Programme je App, Android-Apps je App, Container). Standard „Dateien der App“; alles Übrige nur mit Schalter „Alle Daten zeigen“ |
| **Gemeinsam** | Ordner, die mehrere Bereiche gleichzeitig sehen |
| **Adressleiste** | Krümel zum Anklicken; Tippen möglich (Strg+L), nie nötig |
| **Reiter · Suche · Vorschau** | Strg+T/W · Name + Inhalt, „überall“ · Leertaste/Seitenbereich |
| **Kontextmenü** | Öffnen (mit) · **Senden an ▸** Bereich/App, Datenträger, Verbund-Gerät · **Freigeben für App…** · Packen/Entpacken · Eigenschaften |
| **Handy** | Orte als Startseite, Aktionen im Blatt von unten – eigener Entwurf |

## 2. Regel: nie ein Pfad eintippen

1. **Systemauswahl**: derselbe Explorer als Auswahlfenster („Datei öffnen“, „Ordner wählen“, später „Speichern unter“).
2. Die Wahl der Person ist die Erlaubnis. Apps ohne eigene Dateibereiche bekommen die Datei selbst
   (Deskriptor über den Bus), keinen Pfad.
3. Einstellungen zeigen einen Ort mit Namen („Dokumente › Verträge“) und „Auswählen…“ – kein Textfeld.
4. Einstellungsformate `path` (Ordner) und `file` (Datei) werden in der Einstellungen-App immer als Ort-Zeile
   gezeichnet (Test `apps/ultar-settings/tests/place.rs`).

## 3. Aufbau (Ziel)

```
 Dateien · Systemauswahl · Einstellungen · Helfer · Verbund ──bus──▶ ultar-filesd („Dateivermittler“)
        ├─ volumed (Datenträger, Partitionen)      ├─ launcher (Daten der Zellen, Freigaben binden)
        └─ foreign (Apps aus anderen Systemen)     └─ mesh / Netz (Verbund-Geräte, SMB/SFTP/WebDAV)
```
`ultar-filesd` (bei Bedarf): Liste aller Orte, reicht Deskriptoren weiter, führt Übertragungen zwischen Orten in
einer kurzlebigen **Übertragungszelle** aus (nur Quelle und Ziel gebunden, kein Netz, kein Bus), verwaltet
Freigaben, schreibt das Protokoll für die Datenschutz-Zentrale.

## 4. Teilen zwischen den Bereichen

| Weg | Bedienung |
|---|---|
| Kopieren/Verschieben | Ziehen, Strg+C/V, „Senden an ▸“ – zwischen beliebigen Orten |
| Für App freigeben | Rechtsklick → App(s) → nur lesen / lesen+schreiben → einmal / dauerhaft; erscheint in der Zelle unter „Freigegeben“ (Linux `~/Freigegeben`, Windows `U:`, Android `Ultar/`) |
| Gemeinsamer Ordner | ein Ordner, in mehrere Zellen gebunden |
| Übersicht/Widerruf | Dateien → „Freigaben“; Einstellungen › Apps › App › Dateien; Widerruf wirkt sofort |

Sicherheit: Standard nichts geteilt · fremde Apps sehen nur „Freigegeben“ · Dateien aus fremden Bereichen tragen
eine Herkunftsmarke, nie ausführbar · Links nie verfolgt · jeder Zugriff im Protokoll · dauerhafte Ordner-Freigabe
an fremde Apps mit Bestätigung des Verwalters; einzelne Datei über die Systemauswahl ohne Kennwort (E2).

## 5. Stufen

| Stufe | Inhalt | Stand |
|---|---|---|
| **D1 Systemauswahl** | Dateien als Auswahlfenster, Ort-Zeilen in den Einstellungen, Format `file`, Bus-Regeln | **auf `main` (03.12.2026)** – `docs/integration/file-picker.md`; nicht am Gerät/in QEMU gelaufen |
| **D1b** | Deskriptor-Übergabe am Bus, Auswahl im vertrauenswürdigen Rahmen, „Speichern unter“, Büro-Apps und Store-Apps | **„Speichern unter“ in der Systemauswahl auf `main` (03.12.)** (`Purpose::Save`); offen: Büro-Apps nutzen es, Deskriptor-Übergabe (Bus kann keine Deskriptoren), vertrauenswürdiger Rahmen, Store-Apps |
| **D0 Tafeln** | Entwurfstafeln (weit/mittel/kompakt, ar/en, hell/dunkel) für D2–D4, Einträge im Verzeichnis | offen – Freigabe des Inhabers nötig |
| **D2 Explorer-Oberfläche** | Navigationsbereich mit „Dieses Gerät“/„Bereiche“, Reiter, Krümel-Adressleiste, Vorschau, Archive, Ziehen zwischen Fenstern | offen |
| **D3 Bereiche** | `ultar-filesd`, Orte der Zellen/Apps, Übertragungszelle, Kopieren zwischen Bereichen | offen (Kern: Zugriff auf Daten fremder Benutzerkennung klären) |
| **D4 Freigeben** | „Freigegeben“ je Zelle, gemeinsame Ordner, Übersicht, Widerruf | offen |
| **D5 Datenträger und Netz** | interne Partitionen (fremde nur lesend, E4), SD, verschlüsselt; SMB/SFTP/WebDAV; Verbund-Geräte | offen |
| **D6 Ausbau** | fremde Apps rufen die Systemauswahl (Android über `@ultar`-Zeile, Linux über Portal in der Brücke); Helfer-Werkzeuge | offen |

## 5b. Nachtrag des Inhabers (03.12.2026): das muss funktionieren

| Auftrag | Stand auf `main` (im Code nachgesehen) | Schritt |
|---|---|---|
| Verknüpfung zu den Büro-Apps | **behoben 03.12.**: `launcher.resolve` gibt die Büro-App des Dateityps (PDF, .docx, .xlsx/.csv, Text/Code); vorher „keine App“ | am Gerät belegen |
| Bilder öffnen | **auf `main` 03.12.**: App `images` (PNG, JPEG, GIF, WebP, BMP, ICO; Ordner durchblättern, Zoom, Drehen) | Abbild bauen, am Gerät belegen |
| Videos / Musik öffnen | **auf `main` 03.12.**: App `media` auf dem gemeinsamen Abspielwerk `platform/ultar-playback` (aus dem Browser herausgezogen, nicht neu geschrieben): MP3, AAC/M4A, FLAC, Vorbis, WAV, Opus; Video MP4/H.264; Untertitel aus `.srt` neben dem Video; Pause, Spulen, Ordner durchblättern; Datei wird beim Abspielen von der Platte gelesen (nicht ganz in den Speicher) | Abbild bauen, am Gerät mit Ton belegen · VP9/AV1/H.265 fehlen: kein geprüfter Entpacker in sicherem Rust bzw. Patentlizenz (OFFEN 9.7) |
| zip / tar öffnen | **auf `main` 03.12.**: zip, tar, tar.gz, tar.xz, tar.zst, 7z entpacken (Öffnen = neuer Ordner daneben), zip packen, „Inhalt ansehen“ ohne Entpacken | rar (Lizenz), Kennwort-Archive (OFFEN 9.8) |
| Formatieren zu 100 %, ohne Wiederherstellung | **Teil auf `main` 03.12.**: Wechsellaufwerk in „Dateien“ formatieren oder vollständig überschreiben (`volumes.format`). Auf Flash-Speicher kann Überschreiben „ohne Wiederherstellung“ nicht garantieren (Reserveblöcke) | Löschkommando des Laufwerks (Secure Erase/Sanitize), am Gerät belegen (OFFEN 9.9) |
| Laufwerke verwalten | Einhängen, Auswerfen, Formatieren von Wechsellaufwerken; fremde eingebaute Platten nur lesend sichtbar | App „Datenträger“ (Partitionen, eingebaute Platten, nur Verwalter) (OFFEN 9.9) |
| Linux- und Windows-Platten lesen | **Teil auf `main` 03.12.**: `volumed` hängt Partitionen fremder Systeme auf eingebauten Platten (ext4, FAT, exFAT; NTFS wo der Kern es liest) **nur lesend** ein und meldet sie als `internal`; „Dateien“ zeigt sie als „Platte … (nur lesen)“. Der Ultar-Kern liest exFAT und NTFS nur lesend unter `/media` (`drivers/kernel/exfat`, `drivers/kernel/ntfs`; Kern auf dem Testrechner gebootet 03.12.: echte Windows-Platte „Windows“/„Recovery“ eingehängt, `System32` gelistet, Dateien gelesen); der Launcher bindet `/media` nur lesend als Laufwerksbereich in die Zellen, `volumed` meldet die Einhängungen des Kerns | Testrechner (Beelink) 03.12.: ganzes System aus `main` (`a885c3a`) eingespielt, startet bis zur Sperre, 15 Apps angemeldet (darunter `images`, `media`, `disks`, `camera`), `files`/`images`/`media`/`disks` starten über den Launcher und bleiben laufen. **Nicht gesehen** (Sperre, Anmeldung nötig): die Fenster selbst, Laufwerke in „Dateien“, Ton. Schreiben/Formatieren von Sticks unter dem Ultar-Kern (Kern hängt nur lesend ein) (OFFEN 9.10) |

## 6. Entscheidungen (03.12.2026)

E1 Standard „Dateien der App“, Schalter „Alle Daten zeigen“ · E2 einzelne Datei über die Systemauswahl ohne
Verwalter-Kennwort · E3 keine Laufwerksbuchstaben (nur in Windows-Programmen `U:`) · E4 fremde Partitionen
standardmäßig nur lesen.

## 7. Risiken / zu prüfen

Bindung in eine laufende Zelle (sonst wirkt eine Freigabe erst beim nächsten Start der App) · Dateisysteme im
Kern für D5 (NTFS, exFAT, verschlüsselt) · Android (ATL) kennt keine Inhalts-Anbieter anderer Apps ·
Geschwindigkeit großer Kopien über den Vermittler.
