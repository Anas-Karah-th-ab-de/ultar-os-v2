# Dateien – neuer Explorer, Systemauswahl, Teilen zwischen Bereichen

Stand: 22.12.2026 (D3, D4, Verbund-Geräte: UI-10) / 05.12.2026 · geprüft gegen `main` 4eee87dd · Art: Plan · Gilt: ja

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
| **D1 Systemauswahl** | Dateien als Auswahlfenster, Ort-Zeilen in den Einstellungen, Format `file`, Bus-Regeln | gebaut (auf `main` seit 03.12.2026; Linux-Tests) – `docs/integration/file-picker.md`; offen: gemeinsamer Lauf, OFFEN-PLAN 9.1 |
| **D1b** | Deskriptor-Übergabe am Bus, Auswahl im vertrauenswürdigen Rahmen, „Speichern unter“, Büro-Apps und Store-Apps | teilweise – gebaut: Deskriptor-Übergabe (`launcher.pick`), „Speichern unter“, `editor`/`doc`/`sheet`/`pdf` nutzen `platform/ultar-pick` (Linux, QEMU); offen: Lauf mit echtem Fenster 9.2a, vertrauenswürdiger Rahmen 9.2b, Browser 9.2c, Store-Apps 9.2d, „Ersetzen?“ 9.2e, Laufwerke 9.2f, Kleinreste 9.2g |
| **D0 Tafeln** | Entwurfstafeln (weit/mittel/kompakt, ar/en, hell/dunkel) für D2–D4, Einträge im Verzeichnis | offen – OFFEN-PLAN 9.3; Freigabe des Inhabers (dort B10) |
| **D2 Explorer-Oberfläche** | Navigationsbereich mit „Dieses Gerät“/„Bereiche“, Reiter, Krümel-Adressleiste, Vorschau, Archive, Ziehen zwischen Fenstern | offen – OFFEN-PLAN 9.4 |
| **D3 Bereiche** | `ultar-filesd`, Orte der Zellen/Apps, Übertragungszelle, Kopieren zwischen Bereichen | gebaut 22.12.2026 nach B34 (UI-10, Linux): der Vermittler ist Teil des Starters (`ultar-launcher/src/places`, er allein hat Rechte über die Kennungen der Apps; kein eigener Dienst `ultar-filesd`), Bereiche nur lesend je Eintrag über Deskriptoren, „Alle Daten zeigen“ nur mit Administrator im Systemdialog, Kopieren aus einem Bereich in „Dateien“ (keine Übertragungszelle: Files schreibt nur in die eigenen Bereiche) – `integration/ultar-launcher.md`, `integration/ultar-files.md`; Gerät offen (OFFEN-PLAN 9.5) |
| **D4 Freigeben** | „Freigegeben“ je Zelle, gemeinsame Ordner, Übersicht, Widerruf | gebaut 22.12.2026 nach B34 (UI-10, Linux): „Freigeben für ▸“ (App oder gekoppeltes Gerät), nur lesend; eine App bekommt eine Kopie in `Freigegeben/` ihrer Daten (keine Bindung in die laufende Zelle), Widerruf entfernt sie sofort; Ordner an fremde Apps mit Administrator; Übersicht „Freigegebene Ordner“. Lesen und Schreiben sowie ein Ordner in mehreren Zellen zugleich sind nach B34 nicht vorgesehen; Gerät offen (OFFEN-PLAN 9.5) |
| **D5 Datenträger und Netz** | interne Partitionen (fremde nur lesend, E4), SD, verschlüsselt; SMB/SFTP/WebDAV; Verbund-Geräte | teilweise – gebaut: fremde Partitionen auf eingebauten Platten nur lesend (Gerät: NTFS 03.12.); Verbund-Geräte als Ort gebaut 22.12.2026 (UI-10, Linux, 9.6c); offen: OFFEN-PLAN 9.6a, 9.6b, 9.10a–e |
| **D6 Ausbau** | fremde Apps rufen die Systemauswahl (Android über `@ultar`-Zeile, Linux über Portal in der Brücke); Helfer-Werkzeuge | offen – OFFEN-PLAN 9.6d |

## 5b. Auftrag des Inhabers vom 03.12.2026: das muss funktionieren (Teil des Plans; Offenes: OFFEN-PLAN 9.7–9.10)

| Auftrag | Stand auf `main` (im Code nachgesehen) | Schritt |
|---|---|---|
| Verknüpfung zu den Büro-Apps | **behoben 03.12.**: `launcher.resolve` gibt die Büro-App des Dateityps (PDF, .docx, .xlsx/.csv, Text/Code); vorher „keine App“ | am Gerät belegen |
| Bilder öffnen | **auf `main` 03.12.**: App `images` (PNG, JPEG, GIF, WebP, BMP, ICO; Ordner durchblättern, Zoom, Drehen) | Abbild bauen, am Gerät belegen |
| Videos / Musik öffnen | **auf `main` 03.12.**: App `media` auf dem gemeinsamen Abspielwerk `platform/ultar-playback` (aus dem Browser herausgezogen, nicht neu geschrieben): MP3, AAC/M4A, FLAC, Vorbis, WAV, Opus; Video MP4/H.264; Untertitel aus `.srt` neben dem Video; Pause, Spulen, Ordner durchblättern; Datei wird beim Abspielen von der Platte gelesen (nicht ganz in den Speicher) | Abbild bauen, am Gerät mit Ton belegen · VP9/AV1/H.265 fehlen: kein geprüfter Entpacker in sicherem Rust bzw. Patentlizenz (OFFEN 9.7) |
| zip / tar öffnen | **auf `main` 03.12.**: zip, tar, tar.gz, tar.xz, tar.zst, 7z entpacken (Öffnen = neuer Ordner daneben), zip packen, „Inhalt ansehen“ ohne Entpacken | rar (Lizenz): OFFEN-PLAN 9.8a; Kennwort-Archive und `tar.bz2` sind gebaut (04.12.); einzelne Datei herausziehen: 9.8b |
| Formatieren zu 100 %, ohne Wiederherstellung | **Teil auf `main` 03.12.**: Wechsellaufwerk in „Dateien“ formatieren oder vollständig überschreiben (`volumes.format`). Auf Flash-Speicher kann Überschreiben „ohne Wiederherstellung“ nicht garantieren (Reserveblöcke) | Löschkommando des Laufwerks (Secure Erase/Sanitize), am Gerät belegen (OFFEN 9.9) |
| Laufwerke verwalten | Einhängen, Auswerfen, Formatieren von Wechsellaufwerken; fremde eingebaute Platten nur lesend sichtbar | App „Datenträger“ ist gebaut (Wechsellaufwerke); eingebaute Platten und Partitionen: OFFEN-PLAN 9.9c, am Gerät 9.9d |
| Linux- und Windows-Platten lesen | **Teil auf `main` 03.12.**: `volumed` hängt Partitionen fremder Systeme auf eingebauten Platten (ext4, FAT, exFAT; NTFS wo der Kern es liest) **nur lesend** ein und meldet sie als `internal`; „Dateien“ zeigt sie als „Platte … (nur lesen)“. Der Ultar-Kern liest exFAT und NTFS nur lesend unter `/media` (`drivers/kernel/exfat`, `drivers/kernel/ntfs`; Kern auf dem Testrechner gebootet 03.12.: echte Windows-Platte „Windows“/„Recovery“ eingehängt, `System32` gelistet, Dateien gelesen); der Launcher bindet `/media` nur lesend als Laufwerksbereich in die Zellen, `volumed` meldet die Einhängungen des Kerns | Testrechner (Beelink) 03.12.: ganzes System aus `main` (`a885c3a`) eingespielt, startet bis zur Sperre, 15 Apps angemeldet (darunter `images`, `media`, `disks`, `camera`), `files`/`images`/`media`/`disks` starten über den Launcher und bleiben laufen. **Nicht gesehen** (Sperre, Anmeldung nötig): die Fenster selbst, Laufwerke in „Dateien“, Ton. Schreiben/Formatieren von Sticks unter dem Ultar-Kern (Kern hängt nur lesend ein) (OFFEN 9.10) |

## 6. Entscheidungen (03.12.2026)

E1 Standard „Dateien der App“, Schalter „Alle Daten zeigen“ · E2 einzelne Datei über die Systemauswahl ohne
Verwalter-Kennwort · E3 keine Laufwerksbuchstaben (nur in Windows-Programmen `U:`) · E4 fremde Partitionen
standardmäßig nur lesen.

## 7. Risiken / zu prüfen

Bindung in eine laufende Zelle (sonst wirkt eine Freigabe erst beim nächsten Start der App) · Dateisysteme im
Kern für D5 (NTFS, exFAT, verschlüsselt) · Android (ATL) kennt keine Inhalts-Anbieter anderer Apps ·
Geschwindigkeit großer Kopien über den Vermittler.
