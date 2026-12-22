# Tafel-Entwürfe – Klickverzeichnis

**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.

**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),
nimmt ihre Klicks in `design/boards/actions.py`, `docs/ui/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.
Gesamt: **32 Tafeln, 736 klickbare Elemente**, davon 88 neue Aktionen.

Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.

Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).

Status je Klick: **vorhanden** = Aktion steht schon in `docs/ui/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (Text = freigegebene Definition; kommt bei der Umsetzung nach `actions.py`).

| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |
|---|---|---|---|---|
| [ExplorerStart](vorschau/ExplorerStart.png) | 9.3 | Explorer D2 · weit · dunkel · Arabisch: Reiter, Krümelpfad, Start (angeheftet + zuletzt), Seitenleiste mit Orten, Bereichen, Gemeinsam, Verbund; Vorschau als Seitenbereich | 44 | freigegeben 21.12.2026, Umsetzung offen |
| [ExplorerDevice](vorschau/ExplorerDevice.png) | 9.3 | Explorer D2 · weit · hell · Englisch: „Dieses Gerät“ mit Belegungskacheln (intern, Partition, USB, SD, Handy am Kabel) und „Bereiche“ mit Schalter „Alle Daten zeigen“ | 45 | freigegeben 21.12.2026, Umsetzung offen |
| [ExplorerTwoSides](vorschau/ExplorerTwoSides.png) | 9.3 | Explorer D2 · mittel (960×640) · dunkel · Arabisch: zwei Seiten mit eigenen Reitern und Pfaden, aktive Seite mit Goldrand, Tasten F6/Umschalt+F5/F6 (gebaut 9.4, Tafel fehlte) | 30 | freigegeben 21.12.2026, Umsetzung offen |
| [ExplorerSendTo](vorschau/ExplorerSendTo.png) | 9.3 · 6.1d · B9 | Explorer · mittel · hell · Englisch: Kontextmenü für mehrere Dateien mit „Senden an ▸“ (Bereiche, Laufwerke, Verbund-Geräte; nicht verbundenes Gerät deaktiviert) | 29 | freigegeben 21.12.2026, Umsetzung offen |
| [CompactExplorer](vorschau/CompactExplorer.png) | 9.3 | Explorer · kompakt 360×800 · dunkel · Arabisch: Speicher als Startseite, zuletzt benutzt, langes Drücken öffnet die Aktionen im Blatt von unten | 11 | freigegeben 21.12.2026, Umsetzung offen |
| [StoreVersions](vorschau/StoreVersions.png) | 2.13 | Store · App-Seite · hell · Englisch: Verlauf der Versionen, Zurückrollen auf die aufgehobene Vorversion mit Rückfrage (Daten bleiben) | 14 | freigegeben 21.12.2026, Umsetzung offen |
| [CompactUpdateNotice](vorschau/CompactUpdateNotice.png) | 2.14 | Kompakt · dunkel · Arabisch: Update-Mitteilung mit Knöpfen „Aktualisieren“/„Später“, Platzmangel mit „Platz freigeben“, System-Update | 12 | freigegeben 21.12.2026, Umsetzung offen |
| [HelperMemory](vorschau/HelperMemory.png) | 5.3a | Einstellungen › Assistent › „Was der Helfer weiß“ · dunkel · Arabisch: Notizen und Aufgaben lesen, eine Zeile ändern (offen), einzeln/alle vergessen (Systemdialog) | 49 | freigegeben 21.12.2026, Umsetzung offen |
| [CompactHelperMemory](vorschau/CompactHelperMemory.png) | 5.3a | Kompakt · hell · Arabisch: „Was der Helfer weiß“ als Seite mit Zurück | 10 | freigegeben 21.12.2026, Umsetzung offen |
| [HelperFlows](vorschau/HelperFlows.png) | 5.10 | Einstellungen › Assistent › Abläufe · dunkel · Arabisch: Liste mit An/Aus, „Neuer Ablauf“ mit den vier erlaubten Auslösern (Entscheidung 21.12.: Zeit, Datei im Ordner, Gerät, Nachricht – Nachricht mit Warnung) | 49 | freigegeben 21.12.2026, Umsetzung offen |
| [ManualReader](vorschau/ManualReader.png) | 5.13 | Handbuch · Leseansicht · dunkel · Arabisch: Abschnitte nach Gruppen, Suche, Sprache, „Frag den Helfer“, Geplantes sichtbar als „geplant“ | 19 | freigegeben 21.12.2026, Umsetzung offen |
| [CompactManual](vorschau/CompactManual.png) | 5.13 | Handbuch · kompakt · hell · Arabisch: Liste der Abschnitte → Seite, Suche, Sprache | 12 | freigegeben 21.12.2026, Umsetzung offen |
| [HelperModelSheet](vorschau/HelperModelSheet.png) | 5.14b | Helfer-Blatt (Super+H) · dunkel · Arabisch: dieselbe Modellkarte wie in Einstellungen › Assistent – Stufen mit Passung, nicht passende deaktiviert mit Grund, installiertes Modell mit „Entfernen“ | 44 | freigegeben 21.12.2026, Umsetzung offen |
| [CompactHelperModel](vorschau/CompactHelperModel.png) | 5.14b | Helfer · kompakt · dunkel · Arabisch: Modellkarte im Blatt von unten | 6 | freigegeben 21.12.2026, Umsetzung offen |
| [InstallerModelTier](vorschau/InstallerModelTier.png) | 5.14c | Installer · Schritt Komponenten › Assistent: Stufe wählen (Empfehlung nach Speicher/Grafik/Platz, nicht passende deaktiviert mit Grund), Sprachsteuerung „Hey KM“ | 15 | freigegeben 21.12.2026, Umsetzung offen |
| [InstallerModelSource](vorschau/InstallerModelSource.png) | 5.14c | Installer · Schritt Komponenten › Assistent: Quelle wählen (Installations-Stick mit `ultar-models/` ohne Netz, Ultar-Server, später) | 13 | freigegeben 21.12.2026, Umsetzung offen |
| [InstallerRepair](vorschau/InstallerRepair.png) | P5.7 | Installer · Schritt Platte: „Ultar OS reparieren“ – vorhandenes Ultar erkannt, System neu, Daten und Partitionstabelle bleiben; Bestätigung durch Eintippen des Plattennamens; Hinweis Wiederherstellungsschlüssel (ENTWURF, Freigabe offen) | 17 | ENTWURF – Freigabe durch den Inhaber offen |
| [SettingsMeshReason](vorschau/SettingsMeshReason.png) | 6.3c | Einstellungen › Verbund · dunkel · Arabisch: Relais-Zustand als Zeile, Gerät „über Relais“, abgewiesenes Gerät mit Grund und „Erneut koppeln“ statt „nicht gekoppelt“ | 41 | freigegeben 21.12.2026, Umsetzung offen |
| [MeshClipboard](vorschau/MeshClipboard.png) | 6.10 | Verbund · Zwischenablage · dunkel · Arabisch: Hinweis „von KM One“ als Toast und im Kontextmenü „Einfügen von KM One“ mit Art, Größe, Alter | 25 | freigegeben 21.12.2026, Umsetzung offen |
| [MeshPairQR](vorschau/MeshPairQR.png) | 6.13 (a) | Verbund · Koppeln · dunkel · Arabisch: der Dialog „Gerät koppeln“ zeigt QR-Code und Ziffern zusammen (heute nur Ziffern auf `main`) | 45 | freigegeben 21.12.2026, Umsetzung offen |
| [CompactMeshPairQR](vorschau/CompactMeshPairQR.png) | 6.13 (a) | Verbund · Koppeln · kompakt · hell · Arabisch: QR + Ziffern, dazu „Code eines anderen Geräts scannen“ (öffnet die Kamera) | 5 | freigegeben 21.12.2026, Umsetzung offen |
| [PhoneContacts](vorschau/PhoneContacts.png) | 1.8 · B24 | Telefon · Kontakte · dunkel · Arabisch: Reiter Wählen/Anrufe/Kontakte, Liste nach Buchstaben mit Suche, Karte mit Anrufen, Video, Ändern, Entfernen (gebaut, ohne Tafel) | 18 | freigegeben 21.12.2026, Umsetzung offen |
| [CompactContacts](vorschau/CompactContacts.png) | 1.8 · B24 | Telefon · Kontakte · kompakt · dunkel · Arabisch: Liste → Seite, neuer Kontakt als Knopf unten | 12 | freigegeben 21.12.2026, Umsetzung offen |
| [MediaVideo](vorschau/MediaVideo.png) | 9.7c · 9.7e | Medien · Video · dunkel · Arabisch: Spurwahl der Untertitel (in der Datei, daneben .srt/.vtt/.ass, aus, Datei hinzufügen), Lautstärke der App mit Stumm, Bedienleiste | 17 | freigegeben 21.12.2026, Umsetzung offen |
| [MediaMusic](vorschau/MediaMusic.png) | 9.7d · 9.7e | Medien · Musik · hell · Englisch: gespeicherte Listen, Reihenfolge ziehen, Zufall, Wiederholen (aus/Liste/Datei), Lautstärke der App | 18 | freigegeben 21.12.2026, Umsetzung offen |
| [ArchivePeek](vorschau/ArchivePeek.png) | 9.8b | Dateien · „Inhalt ansehen“ · dunkel · Arabisch: „Herausziehen“ je Eintrag, „Alles herausziehen“, Ziel über die Systemauswahl | 44 | freigegeben 21.12.2026, Umsetzung offen |
| [ArchivePassword](vorschau/ArchivePassword.png) | 9.8b | Dateien · Archiv mit Kennwort · hell · Englisch: „Falsches Kennwort“ statt „konnte nicht geöffnet werden“ | 16 | freigegeben 21.12.2026, Umsetzung offen |
| [DisksFormat](vorschau/DisksFormat.png) | 9.13 | Datenträger · Formatieren · dunkel · Arabisch: Name des neuen Dateisystems, Wahl exFAT/FAT32/ext4 mit Erklärung, „nur formatieren“/„ganz löschen“, Warnung | 12 | freigegeben 21.12.2026, Umsetzung offen |
| [DisksFormatProgress](vorschau/DisksFormatProgress.png) | 9.13 | Datenträger · Formatieren läuft · dunkel · Arabisch: Fortschritt in Prozent im Fenster (heute nur im Helfer-Faden) | 5 | freigegeben 21.12.2026, Umsetzung offen |
| [BrowserMenu](vorschau/BrowserMenu.png) | 9.16 · B23 | Browser · hell · Englisch: Menü-Knopf (⋯) am Ende der Adresszeile mit dem Menü, das heute nur über Tastatur und Zweitklick erreichbar ist (`browser.menu`) | 42 | freigegeben 21.12.2026, Umsetzung offen |
| [CompactCameraMic](vorschau/CompactCameraMic.png) | 4.1c | Kamera · kompakt · dunkel · Arabisch: Systemfrage beim ersten Video „Mikrofon erlauben?“ (Entscheidung 21.12.), Ablehnen = Video ohne Ton | 8 | freigegeben 21.12.2026, Umsetzung offen |
| [CameraMic](vorschau/CameraMic.png) | 4.1c | Kamera · Desktop · hell · Englisch: dieselbe Systemfrage als Dialog des Systems | 9 | freigegeben 21.12.2026, Umsetzung offen |

## Neue Symbole (noch nicht in `ultar-ui`)

| Name | Bedeutung | Pfad (24er Raster) |
|---|---|---|
| `subtitles` | subtitles | `M3 5h18v14H3zM7 12h4M13 12h4M7 15h10` |
| `shuffle` | random order | `M4 7h3l10 10h3M4 17h3l3-3M14 10l3-3h3M18 5l2 2-2 2M18 15l2 2-2 2` |
| `repeat` | repeat | `M4 11V9a2 2 0 0 1 2-2h13M16 4l3 3-3 3M20 13v2a2 2 0 0 1-2 2H5M8 20l-3-3 3-3` |
| `book` | handbook | `M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3zM5 17a3 3 0 0 1 3-3h11M9 8h6` |
| `clipboard` | clipboard | `M9 3h6v4H9zM7 5H5v16h14V5h-2` |
| `split` | two sides next to each other | `M3 5h18v14H3zM12 5v14` |

## ExplorerStart (44)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مشاريع | `files.pin` | Opens the pinned folder; right click offers "Unpin". | NEU (9.4, Definition freigegeben) |
| 2 | عقود | `files.pin` | Opens the pinned folder; right click offers "Unpin". | NEU (9.4, Definition freigegeben) |
| 3 | فواتير 2026 | `files.pin` | Opens the pinned folder; right click offers "Unpin". | NEU (9.4, Definition freigegeben) |
| 4 | صور العائلة | `files.pin` | Opens the pinned folder; right click offers "Unpin". | NEU (9.4, Definition freigegeben) |
| 5 | تقرير الربع الرابع.docx | `files.recent` | Opens the recently used file with its app; right click offers "Show in folder". | NEU (9.4, Definition freigegeben) |
| 6 | ميزانية 2027.xlsx | `files.recent` | Opens the recently used file with its app; right click offers "Show in folder". | NEU (9.4, Definition freigegeben) |
| 7 | مخطط المكتب.png | `files.recent` | Opens the recently used file with its app; right click offers "Show in folder". | NEU (9.4, Definition freigegeben) |
| 8 | notes.txt | `files.recent` | Opens the recently used file with its app; right click offers "Show in folder". | NEU (9.4, Definition freigegeben) |
| 9 | فواتير 2026 | `files.recent` | Opens the recently used file with its app; right click offers "Show in folder". | NEU (9.4, Definition freigegeben) |
| 10 | فتح تقرير الربع الرابع.docx | `files.preview.open` | Opens the previewed file with its app. | NEU (9.4, Definition freigegeben) |
| 11 | البداية | `files.tab` | Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab. | NEU (9.4, Definition freigegeben) |
| 12 | إغلاق لسان «البداية» | `files.tab.close` | Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again. | NEU (9.4, Definition freigegeben) |
| 13 | المستندات | `files.tab` | Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab. | NEU (9.4, Definition freigegeben) |
| 14 | إغلاق لسان «المستندات» | `files.tab.close` | Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again. | NEU (9.4, Definition freigegeben) |
| 15 | ذاكرة KINGSTON | `files.tab` | Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab. | NEU (9.4, Definition freigegeben) |
| 16 | إغلاق لسان «ذاكرة KINGSTON» | `files.tab.close` | Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again. | NEU (9.4, Definition freigegeben) |
| 17 | لسان جديد | `files.tab.new` | Opens a new tab with the start page (Ctrl+T). | NEU (9.4, Definition freigegeben) |
| 18 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 19 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 20 | ابحث في الأسماء والمحتوى | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 21 | أين يُبحث | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | NEU (9.4, Definition freigegeben) |
| 22 | عرض كقائمة | `files.view` | Switches the folder between grid and list. | NEU (9.3, Definition freigegeben) |
| 23 | جزء المعاينة | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | NEU (9.4, Definition freigegeben) |
| 24 | جهتان متجاورتان | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | NEU (9.4, Definition freigegeben) |
| 25 | البداية | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 26 | البداية | `files.start` | Opens the start page: pinned folders and recently used files. | NEU (9.4, Definition freigegeben) |
| 27 | هذا الجهاز | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | NEU (9.4, Definition freigegeben) |
| 28 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 29 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 30 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 31 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 32 | إخراج ذاكرة KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 33 | ذاكرة KINGSTON | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 34 | برامج Linux | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 35 | Notepad++ | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 36 | Signal | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 37 | حاوية web-dev | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 38 | المجلدات المشتركة | `files.shared` | Opens the shared folders: folders that several areas see at the same time. | NEU (9.4, Definition freigegeben) |
| 39 | KM One | `files.peer` | Opens what a paired device shares through Mesh; a device that is not connected is shown disabled. | NEU (9.4, Definition freigegeben) |
| 40 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 41 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 42 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 43 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 44 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ExplorerDevice (45)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Internal storage | `files.volume` | Opens this storage (internal, partition, USB, SD card, phone by cable) in this tab; a removable one has Eject beside it. | NEU (9.4, Definition freigegeben) |
| 2 | Windows | `files.volume` | Opens this storage (internal, partition, USB, SD card, phone by cable) in this tab; a removable one has Eject beside it. | NEU (9.4, Definition freigegeben) |
| 3 | Eject KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 4 | KINGSTON | `files.volume` | Opens this storage (internal, partition, USB, SD card, phone by cable) in this tab; a removable one has Eject beside it. | NEU (9.4, Definition freigegeben) |
| 5 | Eject SD card | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 6 | SD card | `files.volume` | Opens this storage (internal, partition, USB, SD card, phone by cable) in this tab; a removable one has Eject beside it. | NEU (9.4, Definition freigegeben) |
| 7 | Eject KM One | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 8 | KM One | `files.volume` | Opens this storage (internal, partition, USB, SD card, phone by cable) in this tab; a removable one has Eject beside it. | NEU (9.4, Definition freigegeben) |
| 9 | Linux programs | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 10 | Notepad++ | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 11 | Signal | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 12 | web-dev | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 13 | Show all data of the areas | `files.area.all` | Switch "Show all data": the areas show everything, not only "Files of the app". Off by default. | NEU (9.4, Definition freigegeben) |
| 14 | This device | `files.tab` | Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab. | NEU (9.4, Definition freigegeben) |
| 15 | Close tab This device | `files.tab.close` | Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again. | NEU (9.4, Definition freigegeben) |
| 16 | Documents | `files.tab` | Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab. | NEU (9.4, Definition freigegeben) |
| 17 | Close tab Documents | `files.tab.close` | Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again. | NEU (9.4, Definition freigegeben) |
| 18 | New tab | `files.tab.new` | Opens a new tab with the start page (Ctrl+T). | NEU (9.4, Definition freigegeben) |
| 19 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 20 | Forward | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 21 | Search names and content everywhere | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 22 | Search where | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | NEU (9.4, Definition freigegeben) |
| 23 | Show as list | `files.view` | Switches the folder between grid and list. | NEU (9.3, Definition freigegeben) |
| 24 | Preview pane | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | NEU (9.4, Definition freigegeben) |
| 25 | Two sides | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | NEU (9.4, Definition freigegeben) |
| 26 | This device | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 27 | Start | `files.start` | Opens the start page: pinned folders and recently used files. | NEU (9.4, Definition freigegeben) |
| 28 | This device | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | NEU (9.4, Definition freigegeben) |
| 29 | Home folder | `files.place` | Opens the place in this window. | vorhanden |
| 30 | Documents | `files.place` | Opens the place in this window. | vorhanden |
| 31 | Downloads | `files.place` | Opens the place in this window. | vorhanden |
| 32 | Pictures | `files.place` | Opens the place in this window. | vorhanden |
| 33 | Eject KINGSTON drive | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 34 | KINGSTON drive | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 35 | Linux programs | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 36 | Notepad++ | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 37 | Signal | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 38 | Container web-dev | `files.area` | Opens a separated area (Linux programs, one Windows or Android app, a container). By default only "Files of the app". | NEU (9.4, Definition freigegeben) |
| 39 | Shared folders | `files.shared` | Opens the shared folders: folders that several areas see at the same time. | NEU (9.4, Definition freigegeben) |
| 40 | KM One | `files.peer` | Opens what a paired device shares through Mesh; a device that is not connected is shown disabled. | NEU (9.4, Definition freigegeben) |
| 41 | Trash | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 42 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 43 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 44 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 45 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ExplorerTwoSides (30)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مشاريع | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 2 | تقرير الربع الرابع.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 3 | ميزانية 2027.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 4 | مخطط المكتب.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 5 | المستندات | `files.tab` | Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab. | NEU (9.4, Definition freigegeben) |
| 6 | إغلاق لسان «المستندات» | `files.tab.close` | Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again. | NEU (9.4, Definition freigegeben) |
| 7 | لسان جديد | `files.tab.new` | Opens a new tab with the start page (Ctrl+T). | NEU (9.4, Definition freigegeben) |
| 8 | المجلد الرئيسي | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 9 | المستندات | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 10 | أرشيف 2025 | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 11 | عقد الإيجار.pdf | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 12 | ذاكرة KINGSTON | `files.tab` | Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab. | NEU (9.4, Definition freigegeben) |
| 13 | إغلاق لسان «ذاكرة KINGSTON» | `files.tab.close` | Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again. | NEU (9.4, Definition freigegeben) |
| 14 | الصور | `files.tab` | Shows this tab. Ctrl+Tab steps through the tabs; a middle click on a folder opens it in a new tab. | NEU (9.4, Definition freigegeben) |
| 15 | إغلاق لسان «الصور» | `files.tab.close` | Closes this tab (Ctrl+W); Ctrl+Shift+T opens the last closed tab again. | NEU (9.4, Definition freigegeben) |
| 16 | لسان جديد | `files.tab.new` | Opens a new tab with the start page (Ctrl+T). | NEU (9.4, Definition freigegeben) |
| 17 | ذاكرة KINGSTON | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 18 | نسخ | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 19 | تفعيل هذه الجهة | `files.side` | Makes this side the active one (accent edge). Shift+F5 copies, Shift+F6 moves the selection to the other side. | NEU (9.4, Definition freigegeben) |
| 20 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 21 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 22 | ابحث هنا | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 23 | أين يُبحث | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | NEU (9.4, Definition freigegeben) |
| 24 | عرض كقائمة | `files.view` | Switches the folder between grid and list. | NEU (9.3, Definition freigegeben) |
| 25 | جزء المعاينة | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | NEU (9.4, Definition freigegeben) |
| 26 | جهتان متجاورتان | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | NEU (9.4, Definition freigegeben) |
| 27 | المستندات | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 28 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 29 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 30 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ExplorerSendTo (29)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Q4 report.docx | `files.select` | Selects the row; Ctrl and Shift add rows. The menu then applies to all selected items. | NEU (6.1d, Definition freigegeben) |
| 2 | Budget 2027.xlsx | `files.select` | Selects the row; Ctrl and Shift add rows. The menu then applies to all selected items. | NEU (6.1d, Definition freigegeben) |
| 3 | Office plan.png | `files.select` | Selects the row; Ctrl and Shift add rows. The menu then applies to all selected items. | NEU (6.1d, Definition freigegeben) |
| 4 | Projects | `files.select` | Selects the row; Ctrl and Shift add rows. The menu then applies to all selected items. | NEU (6.1d, Definition freigegeben) |
| 5 | Open | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | Open with | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | Send to | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 8 | Share with an app… | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 9 | Compress (zip) | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 10 | Copy | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 11 | Move to the Trash | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 12 | Properties | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 13 | Linux programs | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 14 | Signal (Android) | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 15 | KINGSTON drive | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 16 | KM One | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 17 | beelink · not connected | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 18 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 19 | Forward | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 20 | Search here | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 21 | Search where | `files.scope` | Chooses where the search looks: this folder, or everywhere (all places and areas the person may see). | NEU (9.4, Definition freigegeben) |
| 22 | Show as list | `files.view` | Switches the folder between grid and list. | NEU (9.3, Definition freigegeben) |
| 23 | Preview pane | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | NEU (9.4, Definition freigegeben) |
| 24 | Two sides | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | NEU (9.4, Definition freigegeben) |
| 25 | Home folder | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 26 | Documents | `files.crumb` | Opens this folder of the path. Ctrl+L turns the path into a text field; typing a path is never needed. | NEU (9.3, Definition freigegeben) |
| 27 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 28 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 29 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactExplorer (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | بحث في كل مكان | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 2 | هذا الهاتف | `files.volume` | Opens this storage (internal, partition, USB, SD card, phone by cable) in this tab; a removable one has Eject beside it. | NEU (9.4, Definition freigegeben) |
| 3 | KINGSTON | `files.volume` | Opens this storage (internal, partition, USB, SD card, phone by cable) in this tab; a removable one has Eject beside it. | NEU (9.4, Definition freigegeben) |
| 4 | فتح | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | إرسال إلى… | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | مشاركة مع تطبيق… | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | ضغط (zip) | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 8 | الخصائص | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 9 | نقل إلى سلة المحذوفات | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 10 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 11 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## StoreVersions (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Go back to 1.4.1 | `store.rollback` | Asks "Go back to <version>?" (data stays) and then installs the kept previous package. Only the one previous version is kept. | NEU (2.13, Definition freigegeben) |
| 2 | Back to Installed | `store.back` | Returns from the app page to the list it was opened from, at the same scroll position. | vorhanden |
| 3 | Open Media | `store.launch` | Starts the installed app. | vorhanden |
| 4 | Cancel | `store.rollback.cancel` | Closes the question; nothing changes. | NEU (2.13, Definition freigegeben) |
| 5 | Go back | `store.rollback.confirm` | Goes back to the previous version; the newer one is removed and offered again only when a still newer one arrives. | NEU (2.13, Definition freigegeben) |
| 6 | Discover | `store.area` | Opens the Store area. | vorhanden |
| 7 | Installed | `store.area` | Opens the Store area. | vorhanden |
| 8 | Updates | `store.area` | Opens the Store area. | vorhanden |
| 9 | Install from a file | `store.area` | Opens the Store area. | vorhanden |
| 10 | Offline sources | `store.area` | Opens the Store area. | vorhanden |
| 11 | Account | `store.area` | Opens the Store area. | vorhanden |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactUpdateNotice (12)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الوسائط: تحديث | `note.action` | Runs the action of the notification directly (Open, Eject, Restart now, Later) and removes the notification. | vorhanden |
| 2 | الوسائط: لاحقاً | `note.action` | Runs the action of the notification directly (Open, Eject, Restart now, Later) and removes the notification. | vorhanden |
| 3 | إخفاء الإشعار: تحديث «الوسائط» جاهز | `note.dismiss` | Removes this one notification. The body of a notification is not clickable; only its buttons act. | vorhanden |
| 4 | المكتب: تحرير مساحة | `note.action` | Runs the action of the notification directly (Open, Eject, Restart now, Later) and removes the notification. | vorhanden |
| 5 | المكتب: تخطّي هذا الإصدار | `note.action` | Runs the action of the notification directly (Open, Eject, Restart now, Later) and removes the notification. | vorhanden |
| 6 | إخفاء الإشعار: لا توجد مساحة كافية لتحديث «المكتب» | `note.dismiss` | Removes this one notification. The body of a notification is not clickable; only its buttons act. | vorhanden |
| 7 | تحديث النظام: إعادة التشغيل الآن | `note.action` | Runs the action of the notification directly (Open, Eject, Restart now, Later) and removes the notification. | vorhanden |
| 8 | إخفاء الإشعار: تحديث النظام جاهز | `note.dismiss` | Removes this one notification. The body of a notification is not clickable; only its buttons act. | vorhanden |
| 9 | إغلاق الإشعارات | `sheet.close` | Closes the sheet; the focus returns to the control that opened it. A press on the dimmed part or Esc does the same. | vorhanden |
| 10 | مسح الكل | `note.clear` | Removes all notifications from the list; a bar "Undo" stays for 5 s. | vorhanden |
| 11 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 12 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## HelperMemory (49)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | تعديل: رمز باب المكتب يتغيّر كل شهر | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | NEU (5.3a, Definition freigegeben) |
| 2 | نسيان: رمز باب المكتب يتغيّر كل شهر | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | NEU (5.3a, Definition freigegeben) |
| 3 | نص الملاحظة | `assistant.memory.field` | The text of the note or task, one line, at most 500 characters. | NEU (5.3a, Definition freigegeben) |
| 4 | إلغاء | `assistant.memory.cancel` | Leaves the line unchanged. | NEU (5.3a, Definition freigegeben) |
| 5 | حفظ | `assistant.memory.save` | Saves the changed line; the list shows it at once. | NEU (5.3a, Definition freigegeben) |
| 6 | تعديل: مقاس ورق الطابعة في المكتب A4 | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | NEU (5.3a, Definition freigegeben) |
| 7 | نسيان: مقاس ورق الطابعة في المكتب A4 | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | NEU (5.3a, Definition freigegeben) |
| 8 | تعديل: الاتصال بالبنك | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | NEU (5.3a, Definition freigegeben) |
| 9 | نسيان: الاتصال بالبنك | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | NEU (5.3a, Definition freigegeben) |
| 10 | تعديل: إرسال تقرير الربع الرابع | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | NEU (5.3a, Definition freigegeben) |
| 11 | نسيان: إرسال تقرير الربع الرابع | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | NEU (5.3a, Definition freigegeben) |
| 12 | نسيان الكل | `assistant.memory.forget_all` | Asks in the system dialog "Forget all notes and tasks?" and then removes them all. | NEU (5.3a, Definition freigegeben) |
| 13 | رجوع إلى المساعد | `assistant.back` | Returns to Settings › Assistant (Alt+Left; in Arabic the arrow points right). | NEU (5.3a, Definition freigegeben) |
| 14 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 15 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 41 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 42 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 43 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 44 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 45 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 46 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 47 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 48 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 49 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactHelperMemory (10)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | رجوع | `assistant.back` | Returns to Settings › Assistant (Alt+Left; in Arabic the arrow points right). | NEU (5.3a, Definition freigegeben) |
| 2 | تعديل: رمز باب المكتب يتغيّر كل شهر | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | NEU (5.3a, Definition freigegeben) |
| 3 | نسيان: رمز باب المكتب يتغيّر كل شهر | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | NEU (5.3a, Definition freigegeben) |
| 4 | تعديل: مقاس ورق الطابعة A4 | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | NEU (5.3a, Definition freigegeben) |
| 5 | نسيان: مقاس ورق الطابعة A4 | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | NEU (5.3a, Definition freigegeben) |
| 6 | تعديل: الاتصال بالبنك | `assistant.memory.edit` | Turns this note or task into a text field with Save and Cancel (agent.memory_edit, one line). | NEU (5.3a, Definition freigegeben) |
| 7 | نسيان: الاتصال بالبنك | `assistant.memory.forget` | Asks in the system dialog "Forget this?" and then removes this one entry (agent.memory_forget). | NEU (5.3a, Definition freigegeben) |
| 8 | نسيان الكل | `assistant.memory.forget_all` | Asks in the system dialog "Forget all notes and tasks?" and then removes them all. | NEU (5.3a, Definition freigegeben) |
| 9 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 10 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## HelperFlows (49)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إجراء جديد | `assistant.flow.new` | Opens "New routine": first the trigger, then the steps in the person's words. | NEU (5.10, Definition freigegeben) |
| 2 | صباح المكتب | `assistant.flow.toggle` | Switches the routine on or off; off it never runs by itself. | NEU (5.10, Definition freigegeben) |
| 3 | فتح: صباح المكتب | `assistant.flow.open` | Opens the routine: trigger, steps, last runs, Delete. | NEU (5.10, Definition freigegeben) |
| 4 | فواتير جديدة | `assistant.flow.toggle` | Switches the routine on or off; off it never runs by itself. | NEU (5.10, Definition freigegeben) |
| 5 | فتح: فواتير جديدة | `assistant.flow.open` | Opens the routine: trigger, steps, last runs, Delete. | NEU (5.10, Definition freigegeben) |
| 6 | اختيار المجلد المراقَب | `assistant.flow.folder` | Opens the system folder dialog; the routine watches only this folder (no path is typed). | NEU (5.10, Definition freigegeben) |
| 7 | في وقت محدَّد | `assistant.flow.trigger` | Chooses the trigger (one of a radio group): time, new file in a folder, device connected, new message. | NEU (5.10, Definition freigegeben) |
| 8 | ملف جديد في مجلد | `assistant.flow.trigger` | Chooses the trigger (one of a radio group): time, new file in a folder, device connected, new message. | NEU (5.10, Definition freigegeben) |
| 9 | توصيل جهاز | `assistant.flow.trigger` | Chooses the trigger (one of a radio group): time, new file in a folder, device connected, new message. | NEU (5.10, Definition freigegeben) |
| 10 | رسالة جديدة | `assistant.flow.trigger` | Chooses the trigger (one of a radio group): time, new file in a folder, device connected, new message. | NEU (5.10, Definition freigegeben) |
| 11 | إلغاء | `assistant.flow.cancel` | Closes the dialog; nothing is saved. | NEU (5.10, Definition freigegeben) |
| 12 | التالي | `assistant.flow.next` | Goes on to the steps of the routine. | NEU (5.10, Definition freigegeben) |
| 13 | رجوع إلى المساعد | `assistant.back` | Returns to Settings › Assistant (Alt+Left; in Arabic the arrow points right). | NEU (5.3a, Definition freigegeben) |
| 14 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 15 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 41 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 42 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 43 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 44 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 45 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 46 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 47 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 48 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 49 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ManualReader (19)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | ابحث في الدليل | `manual.search` | Searches titles and text of the handbook in the chosen language; Arabic tolerant as the helper. | NEU (5.13, Definition freigegeben) |
| 2 | ما هو Ultar OS؟ | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 3 | سطح المكتب في لمحة | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 4 | اختصارات لوحة المفاتيح | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 5 | الملفات | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 6 | متجر Ultar | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 7 | الترابط: إقران الأجهزة | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 8 | المساعد | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 9 | إجراءات المساعد وملاحظاته ومهامه | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 10 | تحديث النظام | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 11 | لا يوجد إنترنت أو الواي فاي لا يتصل | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 12 | اسأل المساعد عن هذا | `manual.ask` | Opens the helper with this section as the topic ("Ask about this"). | NEU (5.13, Definition freigegeben) |
| 13 | السابق: سؤال المساعد عمّا على الشاشة | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 14 | التالي: الورشة | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 15 | لغة الدليل | `manual.language` | Chooses the language of the handbook: العربية, English, Deutsch. | NEU (5.13, Definition freigegeben) |
| 16 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 17 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 18 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 19 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactManual (12)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | اسأل المساعد عن هذا | `manual.ask` | Opens the helper with this section as the topic ("Ask about this"). | NEU (5.13, Definition freigegeben) |
| 2 | ابحث في الدليل | `manual.search` | Searches titles and text of the handbook in the chosen language; Arabic tolerant as the helper. | NEU (5.13, Definition freigegeben) |
| 3 | ما هو Ultar OS؟ | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 4 | سطح المكتب في لمحة | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 5 | اختصارات لوحة المفاتيح | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 6 | الملفات | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 7 | متجر Ultar | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 8 | الترابط: إقران الأجهزة | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 9 | المساعد | `manual.section` | Opens the section; the list marks the open one. | NEU (5.13, Definition freigegeben) |
| 10 | لغة الدليل | `manual.language` | Chooses the language of the handbook: العربية, English, Deutsch. | NEU (5.13, Definition freigegeben) |
| 11 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 12 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## HelperModelSheet (44)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | صغير · 2.1 GB | `model.tier` | Chooses the size of the language model (one of a radio group); a size that does not fit is disabled with the reason. | NEU (5.14b, Definition freigegeben) |
| 2 | قياسي · 5.8 GB | `model.tier` | Chooses the size of the language model (one of a radio group); a size that does not fit is disabled with the reason. | NEU (5.14b, Definition freigegeben) |
| 3 | كبير · 22.6 GB | `model.tier` | Chooses the size of the language model (one of a radio group); a size that does not fit is disabled with the reason. | NEU (5.14b, Definition freigegeben) |
| 4 | إزالة النموذج القياسي | `model.remove` | Asks in the system dialog (model.confirm.remove) and then removes the model; shared files stay. | NEU (5.14b, Definition freigegeben) |
| 5 | ما يصل إليه المساعد | `helper.settings` | Opens Settings › Assistant: what the helper reaches and what it did. | vorhanden |
| 6 | لاحقاً | `model.later` | Closes the card; the helper answers from the handbook without a model. | NEU (5.14b, Definition freigegeben) |
| 7 | تثبيت قياسي | `model.install` | Asks in the system dialog (model.confirm.install) and then loads, checks and sets up the package. | NEU (5.14b, Definition freigegeben) |
| 8 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 9 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 10 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 11 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 12 | الموسيقى | `files.place` | Opens the place in this window. | vorhanden |
| 13 | إخراج ذاكرة USB | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 14 | ذاكرة USB | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 15 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 16 | ابحث في المستندات | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 17 | مجلد جديد | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 18 | مشاريع | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 19 | عقود | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 20 | فواتير | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 21 | تقرير.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 22 | ميزانية.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 23 | مخطط.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 24 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 25 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 26 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 27 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 28 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 29 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 30 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 31 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 32 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 33 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 34 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 35 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 36 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 37 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 38 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 39 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 40 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 41 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 42 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 43 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 44 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## CompactHelperModel (6)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | صغير · 2.1 GB | `model.tier` | Chooses the size of the language model (one of a radio group); a size that does not fit is disabled with the reason. | NEU (5.14b, Definition freigegeben) |
| 2 | قياسي · 5.8 GB | `model.tier` | Chooses the size of the language model (one of a radio group); a size that does not fit is disabled with the reason. | NEU (5.14b, Definition freigegeben) |
| 3 | تثبيت صغير | `model.install` | Asks in the system dialog (model.confirm.install) and then loads, checks and sets up the package. | NEU (5.14b, Definition freigegeben) |
| 4 | لاحقاً | `model.later` | Closes the card; the helper answers from the handbook without a model. | NEU (5.14b, Definition freigegeben) |
| 5 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 6 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## InstallerModelTier (15)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | صغير · 2.1 GB | `installer.model.tier` | Chooses the model size for the component Assistant; the recommended one is preselected from memory, graphics and space. | NEU (5.14c, Definition freigegeben) |
| 2 | قياسي · 5.8 GB | `installer.model.tier` | Chooses the model size for the component Assistant; the recommended one is preselected from memory, graphics and space. | NEU (5.14c, Definition freigegeben) |
| 3 | كبير · 22.6 GB | `installer.model.tier` | Chooses the model size for the component Assistant; the recommended one is preselected from memory, graphics and space. | NEU (5.14c, Definition freigegeben) |
| 4 | ممتاز · 48 GB | `installer.model.tier` | Chooses the model size for the component Assistant; the recommended one is preselected from memory, graphics and space. | NEU (5.14c, Definition freigegeben) |
| 5 | التحكّم الصوتي | `installer.model.voice` | Switch: voice control "Hey KM" (adds the voice model). | NEU (5.14c, Definition freigegeben) |
| 6 | الخطوة 1: اللغة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 7 | الخطوة 2: تسهيلات الاستخدام | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 8 | الخطوة 3: لوحة المفاتيح | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 9 | الخطوة 4: الشبكة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 10 | الخطوة 5: تجربة أو تثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 11 | الخطوة 6: نوع التثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 12 | الخطوة 7: العتاد والتعريفات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 13 | إلغاء التثبيت | `installer.cancel` | Asks "Cancel the installation?" and returns to the live session; nothing has been written before step 15. | vorhanden |
| 14 | السابق | `installer.prev` | Goes to the previous step; entries of the current step stay. | vorhanden |
| 15 | التالي | `installer.next` | Goes to the next step. Disabled while the step is not valid (not enough space, passphrases differ, erase not confirmed); the reason stands next to it. On the summary it is called "Install" and starts step 15. | vorhanden |

## InstallerModelSource (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | من ذاكرة التثبيت | `installer.model.source` | Chooses where the model comes from: the installation stick (folder ultar-models, no network), the Ultar server, or later. | NEU (5.14c, Definition freigegeben) |
| 2 | من خادم Ultar | `installer.model.source` | Chooses where the model comes from: the installation stick (folder ultar-models, no network), the Ultar server, or later. | NEU (5.14c, Definition freigegeben) |
| 3 | لاحقاً | `installer.model.source` | Chooses where the model comes from: the installation stick (folder ultar-models, no network), the Ultar server, or later. | NEU (5.14c, Definition freigegeben) |
| 4 | الخطوة 1: اللغة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 5 | الخطوة 2: تسهيلات الاستخدام | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 6 | الخطوة 3: لوحة المفاتيح | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 7 | الخطوة 4: الشبكة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 8 | الخطوة 5: تجربة أو تثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 9 | الخطوة 6: نوع التثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 10 | الخطوة 7: العتاد والتعريفات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 11 | إلغاء التثبيت | `installer.cancel` | Asks "Cancel the installation?" and returns to the live session; nothing has been written before step 15. | vorhanden |
| 12 | السابق | `installer.prev` | Goes to the previous step; entries of the current step stay. | vorhanden |
| 13 | التالي | `installer.next` | Goes to the next step. Disabled while the step is not valid (not enough space, passphrases differ, erase not confirmed); the reason stands next to it. On the summary it is called "Install" and starts step 15. | vorhanden |

## InstallerRepair (17)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إصلاح Ultar OS | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 2 | استخدام القرص كاملاً | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 3 | يدوي | `installer.disk.mode` | Whole disk, beside the existing system, or manual. | vorhanden |
| 4 | القرص | `installer.disk.select` | Choice of the disk (name and size). | vorhanden |
| 5 | اكتب اسم القرص للتأكيد | `installer.repair.confirm` | Repair: the disk name typed again confirms that the system is rewritten; the data partition and the partition table stay untouched. | NEU (P5.7, Definition im Entwurf, Freigabe offen) |
| 6 | الخطوة 1: اللغة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 7 | الخطوة 2: تسهيلات الاستخدام | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 8 | الخطوة 3: لوحة المفاتيح | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 9 | الخطوة 4: الشبكة | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 10 | الخطوة 5: تجربة أو تثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 11 | الخطوة 6: نوع التثبيت | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 12 | الخطوة 7: العتاد والتعريفات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 13 | الخطوة 8: المكوّنات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 14 | الخطوة 9: إضافات | `installer.step` | Jumps back to a finished step; everything entered stays. Later steps cannot be jumped to. | vorhanden |
| 15 | إلغاء التثبيت | `installer.cancel` | Asks "Cancel the installation?" and returns to the live session; nothing has been written before step 15. | vorhanden |
| 16 | السابق | `installer.prev` | Goes to the previous step; entries of the current step stay. | vorhanden |
| 17 | التالي | `installer.next` | Goes to the next step. Disabled while the step is not valid (not enough space, passphrases differ, erase not confirmed); the reason stands next to it. On the summary it is called "Install" and starts step 15. | vorhanden |

## SettingsMeshReason (41)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الترابط | `mesh.toggle` | Switches Mesh on or off at once (mesh.set_enabled). Off: no port is open and no device sees this one; paired devices stay paired. The quick-settings tile shows the same state. | vorhanden |
| 2 | إقران جهاز | `mesh.pair` | Opens the pairing dialog: this device shows a six-digit code (valid 5 minutes, 5 attempts) for the other device to type. | vorhanden |
| 3 | الصلاحيات: KM One | `mesh.device` | Opens the page of this paired device (rights, unpair). | vorhanden |
| 4 | الصلاحيات: beelink | `mesh.device` | Opens the page of this paired device (rights, unpair). | vorhanden |
| 5 | إعادة الإقران مع ultar-office | `mesh.near.pair` | Opens the dialog to type the code the named nearby device shows. | vorhanden |
| 6 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 7 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 40 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 41 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## MeshClipboard (25)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 2 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 3 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 4 | قص | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | نسخ | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | لصق من KM One | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | تحديد الكل | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 8 | تجاهل | `toast.action` | Runs the action of the toast (Ctrl+Enter from the keyboard) and closes it. | vorhanden |
| 9 | إغلاق | `toast.close` | Closes the toast at once (Esc closes the newest); otherwise it closes by itself after motion.toast. | vorhanden |
| 10 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 11 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 12 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 13 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 14 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 15 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 16 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 17 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 18 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 19 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 20 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 21 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 22 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 23 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 24 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 25 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## MeshPairQR (45)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلغاء الإقران الجاري | `mesh.pair.cancel` | Closes the pairing dialog; a shown code is no longer valid. | vorhanden |
| 2 | الترابط | `mesh.toggle` | Switches Mesh on or off at once (mesh.set_enabled). Off: no port is open and no device sees this one; paired devices stay paired. The quick-settings tile shows the same state. | vorhanden |
| 3 | نسخ معرّف الجهاز | `mesh.copy` | Copies the device id to the clipboard; a toast confirms it. | vorhanden |
| 4 | تغيير مجلد الاستلام | `mesh.inbox` | Opens the system folder dialog to choose where accepted files are stored. | vorhanden |
| 5 | إقران جهاز | `mesh.pair` | Opens the pairing dialog: this device shows a six-digit code (valid 5 minutes, 5 attempts) for the other device to type. | vorhanden |
| 6 | الصلاحيات: KM One | `mesh.device` | Opens the page of this paired device (rights, unpair). | vorhanden |
| 7 | الصلاحيات: beelink | `mesh.device` | Opens the page of this paired device (rights, unpair). | vorhanden |
| 8 | الصلاحيات: ultar-office | `mesh.device` | Opens the page of this paired device (rights, unpair). | vorhanden |
| 9 | إقران مع lab-board | `mesh.near.pair` | Opens the dialog to type the code the named nearby device shows. | vorhanden |
| 10 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 11 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 39 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 40 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 41 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 42 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 43 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 44 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 45 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactMeshPairQR (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مسح رمز جهاز آخر | `mesh.pair.scan` | Opens the camera to read the QR code of the other device; the code field is filled and pairing still waits for "Pair". | NEU (6.13, Definition freigegeben) |
| 2 | إلغاء الإقران الجاري | `mesh.pair.cancel` | Closes the pairing dialog; a shown code is no longer valid. | vorhanden |
| 3 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 4 | رجوع | `mesh.back` | Goes back to the page before (Alt+Left; in Arabic the arrow points right). | vorhanden |
| 5 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## PhoneContacts (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | جهة اتصال جديدة | `phone.contacts.add` | Opens the empty form "New contact" (name and number). | NEU (1.8, Definition freigegeben) |
| 2 | ابحث بالاسم أو الرقم | `phone.contacts.search` | Filters the contacts by name or number while typing. | NEU (1.8, Definition freigegeben) |
| 3 | بشير الأحمد | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 4 | سامر | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 5 | سلمى خوري | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 6 | ليلى حداد | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 7 | مكتب KM Code Craft | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 8 | اتصال | `phone.tab` | Shows the page: Dial, Calls or Contacts. | NEU (1.8, Definition freigegeben) |
| 9 | السجلّ | `phone.tab` | Shows the page: Dial, Calls or Contacts. | NEU (1.8, Definition freigegeben) |
| 10 | جهات الاتصال | `phone.tab` | Shows the page: Dial, Calls or Contacts. | NEU (1.8, Definition freigegeben) |
| 11 | اتصال بليلى حداد | `phone.contacts.call` | Calls the number of the contact on the chosen way. | NEU (1.8, Definition freigegeben) |
| 12 | مكالمة فيديو مع ليلى حداد | `phone.call.video` | Starts a video call (Ultar number only; disabled for the mobile network). | vorhanden |
| 13 | تعديل ليلى حداد | `phone.contacts.edit` | Opens the form "Edit contact" with name and number. | NEU (1.8, Definition freigegeben) |
| 14 | إزالة ليلى حداد | `phone.contacts.remove` | Asks "Remove <name>?" (calls stay in the list) and then removes the contact. | NEU (1.8, Definition freigegeben) |
| 15 | نسخ رقم Ultar | `account.copy` | Copies the Ultar number to the clipboard and confirms with "Copied". | vorhanden |
| 16 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 17 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 18 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactContacts (12)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | جهة اتصال جديدة | `phone.contacts.add` | Opens the empty form "New contact" (name and number). | NEU (1.8, Definition freigegeben) |
| 2 | اتصال | `phone.tab` | Shows the page: Dial, Calls or Contacts. | NEU (1.8, Definition freigegeben) |
| 3 | السجلّ | `phone.tab` | Shows the page: Dial, Calls or Contacts. | NEU (1.8, Definition freigegeben) |
| 4 | جهات الاتصال | `phone.tab` | Shows the page: Dial, Calls or Contacts. | NEU (1.8, Definition freigegeben) |
| 5 | ابحث بالاسم أو الرقم | `phone.contacts.search` | Filters the contacts by name or number while typing. | NEU (1.8, Definition freigegeben) |
| 6 | بشير الأحمد | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 7 | سامر | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 8 | سلمى خوري | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 9 | ليلى حداد | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 10 | مكتب KM Code Craft | `phone.contacts.open` | Selects the contact; its card shows at the end side (on a phone: a page). | NEU (1.8, Definition freigegeben) |
| 11 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 12 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## MediaVideo (17)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | كتم صوت الوسائط | `media.mute` | Mutes or unmutes this app. | NEU (9.7e, Definition freigegeben) |
| 2 | صوت الوسائط | `media.volume` | Volume of this app only, on top of the system volume; arrow keys step 5. | NEU (9.7e, Definition freigegeben) |
| 3 | الموضع | `media.seek` | Position in the file; arrow keys step 10 s. | NEU (9.7d, Definition freigegeben) |
| 4 | الملف السابق | `media.prev` | Previous file of the list. | NEU (9.7d, Definition freigegeben) |
| 5 | إيقاف مؤقت | `media.play` | Plays or pauses (Space). | NEU (9.7d, Definition freigegeben) |
| 6 | الملف التالي | `media.next` | Next file of the list. | NEU (9.7d, Definition freigegeben) |
| 7 | الترجمة: العربية (في الملف) | `media.subtitles` | Opens the list of subtitle tracks: in the file, beside the file (.srt, .vtt, .ass), off, add a file. | NEU (9.7c, Definition freigegeben) |
| 8 | قائمة التشغيل | `media.list` | Shows or hides the play list at the end side. | NEU (9.7d, Definition freigegeben) |
| 9 | ملء الشاشة | `media.fullscreen` | Full screen (F); Esc leaves it. | NEU (9.7c, Definition freigegeben) |
| 10 | بلا ترجمة | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | NEU (9.7c, Definition freigegeben) |
| 11 | العربية · في الملف | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | NEU (9.7c, Definition freigegeben) |
| 12 | English · في الملف | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | NEU (9.7c, Definition freigegeben) |
| 13 | film.fr.srt · بجانب الملف | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | NEU (9.7c, Definition freigegeben) |
| 14 | إضافة ملف ترجمة… | `media.subtitle.track` | Chooses the subtitle track; the check marks the shown one. | NEU (9.7c, Definition freigegeben) |
| 15 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 16 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 17 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## MediaMusic (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Play list | `media.list.choose` | Chooses a saved list or "This folder". | NEU (9.7d, Definition freigegeben) |
| 2 | Save list | `media.list.save` | Saves the current list under a name (a file in Music). | NEU (9.7d, Definition freigegeben) |
| 3 | Ya Mal el-Sham | `media.list.item` | Plays this entry; dragging changes the order. | NEU (9.7d, Definition freigegeben) |
| 4 | Lamma Bada | `media.list.item` | Plays this entry; dragging changes the order. | NEU (9.7d, Definition freigegeben) |
| 5 | Zourouni | `media.list.item` | Plays this entry; dragging changes the order. | NEU (9.7d, Definition freigegeben) |
| 6 | Al Bint al Shalabiya | `media.list.item` | Plays this entry; dragging changes the order. | NEU (9.7d, Definition freigegeben) |
| 7 | Nassam Alayna | `media.list.item` | Plays this entry; dragging changes the order. | NEU (9.7d, Definition freigegeben) |
| 8 | Position | `media.seek` | Position in the file; arrow keys step 10 s. | NEU (9.7d, Definition freigegeben) |
| 9 | Random order: on | `media.shuffle` | Switches random order on or off. | NEU (9.7d, Definition freigegeben) |
| 10 | Previous file | `media.prev` | Previous file of the list. | NEU (9.7d, Definition freigegeben) |
| 11 | Pause | `media.play` | Plays or pauses (Space). | NEU (9.7d, Definition freigegeben) |
| 12 | Next file | `media.next` | Next file of the list. | NEU (9.7d, Definition freigegeben) |
| 13 | Repeat: the list | `media.repeat` | Steps through: no repeat, repeat the list, repeat this file. | NEU (9.7d, Definition freigegeben) |
| 14 | Mute Media | `media.mute` | Mutes or unmutes this app. | NEU (9.7e, Definition freigegeben) |
| 15 | Volume of Media | `media.volume` | Volume of this app only, on top of the system volume; arrow keys step 5. | NEU (9.7e, Definition freigegeben) |
| 16 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 17 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 18 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ArchivePeek (44)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | استخراج صور/ | `files.peek.extract` | Extracts this one entry: the system folder dialog asks where (default: beside the archive). | NEU (9.8b, Definition freigegeben) |
| 2 | استخراج صور/الواجهة.png | `files.peek.extract` | Extracts this one entry: the system folder dialog asks where (default: beside the archive). | NEU (9.8b, Definition freigegeben) |
| 3 | استخراج عقد.docx | `files.peek.extract` | Extracts this one entry: the system folder dialog asks where (default: beside the archive). | NEU (9.8b, Definition freigegeben) |
| 4 | استخراج حسابات.xlsx | `files.peek.extract` | Extracts this one entry: the system folder dialog asks where (default: beside the archive). | NEU (9.8b, Definition freigegeben) |
| 5 | استخراج README.txt | `files.peek.extract` | Extracts this one entry: the system folder dialog asks where (default: beside the archive). | NEU (9.8b, Definition freigegeben) |
| 6 | إغلاق | `files.peek.close` | Closes the list. | NEU (9.8b, Definition freigegeben) |
| 7 | استخراج الكل | `files.peek.extract_all` | Extracts everything into a new folder beside the archive. | NEU (9.8b, Definition freigegeben) |
| 8 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 9 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 10 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 11 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 12 | الموسيقى | `files.place` | Opens the place in this window. | vorhanden |
| 13 | إخراج ذاكرة USB | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 14 | ذاكرة USB | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 15 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 16 | ابحث في المستندات | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 17 | مجلد جديد | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 18 | مشاريع | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 19 | عقود | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 20 | فواتير | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 21 | تقرير.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 22 | ميزانية.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 23 | مخطط.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 24 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 25 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 26 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 27 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 28 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 29 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 30 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 31 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 32 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 33 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 34 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 35 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 36 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 37 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 38 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 39 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 40 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 41 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 42 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 43 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 44 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## ArchivePassword (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `files.peek.close` | Closes the list. | NEU (9.8b, Definition freigegeben) |
| 2 | Open | `files.peek.unlock` | Opens the archive with the typed password. | NEU (9.8b, Definition freigegeben) |
| 3 | Password of the archive | `files.peek.password` | Password of the protected archive; a wrong one shows "Wrong password" below the field. | NEU (9.8b, Definition freigegeben) |
| 4 | Trash | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 5 | Overview | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 6 | All apps | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 7 | Search | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 8 | Files | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 9 | Browser | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 10 | Terminal | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 11 | Text editor | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 12 | Ultar Store | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 13 | Settings | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 14 | Input language: English | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 15 | Quick settings | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 16 | Calendar and notifications | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## DisksFormat (12)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | exFAT | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | NEU (9.13, Definition freigegeben) |
| 2 | FAT32 | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | NEU (9.13, Definition freigegeben) |
| 3 | ext4 | `disks.format.fs` | Chooses the file system: FAT32, exFAT or ext4 (one of a radio group). | NEU (9.13, Definition freigegeben) |
| 4 | تهيئة فقط | `disks.format.erase` | Chooses "Format only" or "Erase completely" (slow). | NEU (9.13, Definition freigegeben) |
| 5 | محو كامل | `disks.format.erase` | Chooses "Format only" or "Erase completely" (slow). | NEU (9.13, Definition freigegeben) |
| 6 | اسم وحدة التخزين | `disks.format.name` | Name of the new file system (FAT32 at most 11 characters, exFAT 15, ext4 16); an error text below the field says what does not fit. | NEU (9.13, Definition freigegeben) |
| 7 | إلغاء | `disks.format.cancel` | Closes the dialog; nothing is written. | NEU (9.13, Definition freigegeben) |
| 8 | تهيئة | `disks.format.go` | Formats after this question; the window shows the progress in percent. | NEU (9.13, Definition freigegeben) |
| 9 | إخراج KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 10 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 11 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 12 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## DisksFormatProgress (5)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | متابعة التهيئة في الخلفية | `disks.format.cancel` | Closes the dialog; nothing is written. | NEU (9.13, Definition freigegeben) |
| 2 | إخراج KINGSTON | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 3 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 4 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 5 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserMenu (42)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | code-craft.tech | `browser.tab` | Shows this tab. | vorhanden |
| 2 | Close tab code-craft.tech | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | New tab | `browser.tab` | Shows this tab. | vorhanden |
| 4 | Close tab New tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 6 | Tracking protection: on | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 7 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | NEU (9.16, Definition freigegeben) |
| 8 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 9 | Forward | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 10 | Reload | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 11 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 12 | Downloads | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 13 | Smaller | `browser.zoom` | Makes the page smaller or larger in steps of 10 % (Ctrl+− / Ctrl++); the middle resets to 100 %. | NEU (9.16, Definition freigegeben) |
| 14 | Reset zoom to 100% | `browser.zoom` | Makes the page smaller or larger in steps of 10 % (Ctrl+− / Ctrl++); the middle resets to 100 %. | NEU (9.16, Definition freigegeben) |
| 15 | Larger | `browser.zoom` | Makes the page smaller or larger in steps of 10 % (Ctrl+− / Ctrl++); the middle resets to 100 %. | NEU (9.16, Definition freigegeben) |
| 16 | New tab | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 17 | New private window | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 18 | History | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 19 | Bookmarks | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 20 | Downloads | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 21 | Find in page | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 22 | Print | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 23 | Save page as | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 24 | Continue on another device | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 25 | Browser settings | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 26 | About Ultar Browser | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 27 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 28 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 29 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 30 | Trash | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 31 | Overview | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 32 | All apps | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 33 | Search | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 34 | Files | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 35 | Browser | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 36 | Terminal | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 37 | Text editor | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 38 | Ultar Store | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 39 | Settings | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 40 | Input language: English | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 41 | Quick settings | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 42 | Calendar and notifications | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## CompactCameraMic (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | صورة | `camera.mode` | Chooses what the camera is used for: photo, video, document. | NEU (4.1c, Definition freigegeben) |
| 2 | فيديو | `camera.mode` | Chooses what the camera is used for: photo, video, document. | NEU (4.1c, Definition freigegeben) |
| 3 | مستند | `camera.mode` | Chooses what the camera is used for: photo, video, document. | NEU (4.1c, Definition freigegeben) |
| 4 | بدء تسجيل الفيديو | `camera.record` | Starts or stops the video. The first time, the system asks whether the camera may use the microphone. | NEU (4.1c, Definition freigegeben) |
| 5 | السماح | `perm.allow` | System question: allows the app this right; it can be taken back in Settings › Privacy and security. | NEU (4.1c, Definition freigegeben) |
| 6 | عدم السماح: فيديو بلا صوت | `perm.deny` | System question: refuses; the video is recorded without sound and the app says so. | NEU (4.1c, Definition freigegeben) |
| 7 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 8 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CameraMic (9)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Photo | `camera.mode` | Chooses what the camera is used for: photo, video, document. | NEU (4.1c, Definition freigegeben) |
| 2 | Video | `camera.mode` | Chooses what the camera is used for: photo, video, document. | NEU (4.1c, Definition freigegeben) |
| 3 | Document | `camera.mode` | Chooses what the camera is used for: photo, video, document. | NEU (4.1c, Definition freigegeben) |
| 4 | Start recording | `camera.record` | Starts or stops the video. The first time, the system asks whether the camera may use the microphone. | NEU (4.1c, Definition freigegeben) |
| 5 | Don't allow: video without sound | `perm.deny` | System question: refuses; the video is recorded without sound and the app says so. | NEU (4.1c, Definition freigegeben) |
| 6 | Allow | `perm.allow` | System question: allows the app this right; it can be taken back in Settings › Privacy and security. | NEU (4.1c, Definition freigegeben) |
| 7 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 8 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 9 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |
