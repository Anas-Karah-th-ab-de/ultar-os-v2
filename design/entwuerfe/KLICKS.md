# Tafel-Entwürfe – Klickverzeichnis

**16 Tafeln, gebaut, die Freigabe durch den Inhaber steht aus** (freigegebene stehen in `design/boards`). Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.

266 klickbare Elemente, davon 16 neue Aktionen. **vorhanden** = Aktion einer freigegebenen Tafel; **NEU** = kommt mit der Freigabe nach `design/boards/actions.py`.

Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).

| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks |
|---|---|---|---|
| [SheetBeyond](vorschau/SheetBeyond.png) | 9.14 | Tabelle · dunkel · Arabisch: eine CSV mit mehr Zeilen oder Spalten, als ein Blatt zeigt; der Hinweis kommt einmal beim Öffnen | 4 |
| [ExplorerLocked](vorschau/ExplorerLocked.png) | 9.9b | Dateien · hell · Englisch: ein gesperrtes Laufwerk steht mit Schloss in der Seitenleiste und als Kachel; ein Klick fragt nach dem Kennwort | 18 |
| [CompactCameraDocument](vorschau/CompactCameraDocument.png) | 5.2b | Kamera am Handy, Dokument · hell · Arabisch: „Text erkennen“ hält das Bild an und liest das Blatt; „Als PDF speichern“ schreibt die gescannten Seiten | 13 |
| [CompactCameraText](vorschau/CompactCameraText.png) | 5.17 | Kamera am Handy, Dokument · dunkel · Arabisch: Nach „Text erkennen“ steht das Bild still, jede Zeile hat ihren Rahmen, wo sie liegt. Antippen kopiert eine Zeile, Ziehen markiert Wörter von rechts nach links über Zeilen hinweg, langes Drücken eines; „Kopieren“ nimmt das Markierte | 13 |
| [CameraText](vorschau/CameraText.png) | 5.17 | Kamera im Fenster, Dokument · hell · Englisch: dieselbe Auswahl auf dem Standbild, die Leiste oben. Ein Klick hat „Coffee“ kopiert; ohne Markierung kopiert der erste Knopf alles | 13 |
| [BackupSetup](vorschau/BackupSetup.png) | 11.23 | Datensicherung · hell · Englisch: Laufwerk, Bereiche und Passphrase, zweimal; erst was sich abziehen lässt, das mit dem meisten Platz ist gewählt; was nicht reicht, sagt es und ist nicht wählbar; Startpartitionen und Platten anderer Systeme stehen nicht da | 13 |
| [TasksPerformance](vorschau/TasksPerformance.png) | 11.22 | Aufgaben, Leistung · dunkel · Arabisch: je Messwert eine Karte mit den letzten zwei Minuten; zwei Ströme (Netz, Platte) stehen über und unter der Grundlinie, die Seite unterscheidet sie, nicht nur die Farbe | 7 |
| [HelperGlow](vorschau/HelperGlow.png) | 5.4 | Desktop · dunkel · Arabisch: ruhiges Licht am Rand, solange der Helfer zuhört oder arbeitet (Akzentfarbe); nie bei Sperre oder Systemdialog; abschaltbar (assistant.glow) | 40 |
| [BrowserCertificate](vorschau/BrowserCertificate.png) | 2.25 | Browser: das Zertifikat einer Seite wird nicht angenommen · dunkel · Arabisch: der Grund in Alltagssprache (abgelaufen, falscher Name, unbekannter Aussteller, zurückgezogen, fälschbar), „Zurück“ hat den Fokus; einen Weg an der Warnung vorbei gibt es nicht | 14 |
| [BrowserCertificateClock](vorschau/BrowserCertificateClock.png) | 2.25 | Browser: die Uhr des Geräts steht vor dem Beginn des Zertifikats · hell · Englisch: nicht die Seite ist schuld; genannt sind beide Tage und wo man die Uhr stellt | 14 |
| [BrowserCertificateHome](vorschau/BrowserCertificateHome.png) | 2.25 | Browser: ein Gerät im Heimnetz, unter seinem Namen geöffnet · dunkel · Arabisch: sein selbst ausgestelltes Zertifikat gilt nur unter seiner Adresse, der zweite Knopf führt dorthin; zeigt es dort später ein anderes, steht das da und der Knopf fehlt | 15 |
| [BrowserCompact](vorschau/BrowserCompact.png) | 2.10b | Browser in einem schmalen Fenster (Handy, angedockt) · dunkel · Arabisch: das Adressfeld hat mindestens die halbe Breite und zeigt den Namen der Website; daneben nur „Zurück“ und das Menü, jedes Ziel 44 Punkte groß | 10 |
| [BrowserCompactTyping](vorschau/BrowserCompactTyping.png) | 2.10b | Browser in einem schmalen Fenster · hell · Englisch: getippt wird in der ganzen Breite, die Adresse steht vollständig da und ist markiert; Eingabe, Esc, „Zurück“ oder ein Druck daneben, und die Knöpfe sind wieder da | 8 |
| [BrowserCompactMenu](vorschau/BrowserCompactMenu.png) | 2.10b | Browser in einem schmalen Fenster, Menü · dunkel · Arabisch: „Vorwärts“ und „Neu laden“ (während des Ladens „Laden abbrechen“) stehen oben im Menü, Downloads und der Schutz der Seite wie immer darin (hier ohne die Zeile „Zoom“) | 20 |
| [BrowserTabs](vorschau/BrowserTabs.png) | 2.10b | Browser, alle Tabs (Knopf neben den Tabs, sobald nicht alle Platz haben) · hell · Englisch: ein Tipp zeigt den Tab, der Knopf am Ende der Zeile schließt ihn, die Liste bleibt offen; „Neuer Tab“ bleibt immer im Fenster | 24 |
| [SettingsSoundOutput](vorschau/SettingsSoundOutput.png) | 4.12 | Einstellungen › Ton · dunkel · Arabisch: „Automatisch“ ist beim Ausgabegerät der erste Eintrag, wie beim Mikrofon, und nennt das Gerät, das gerade spielt; ohne Kopfhörer und ohne eigene Lautsprecher ist das der Bildschirm | 40 |

## SheetBeyond (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فهمت | `sheet.beyond.ok` | Closes the notice (Enter, Escape): the file has more rows or columns than a sheet shows. Nothing is lost; saved as CSV it keeps them. | NEU (OFFEN-PLAN 9.14) |
| 2 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 3 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 4 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## ExplorerLocked (18)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Home folder | `files.place` | Opens the place in this window. | vorhanden |
| 2 | Documents | `files.place` | Opens the place in this window. | vorhanden |
| 3 | Eject STICK | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 4 | STICK | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 5 | USB drive 64.0 GB | `files.locked` | An encrypted drive that is closed: the system dialog asks for its password, then the drive opens here. | NEU (OFFEN-PLAN 9.9b) |
| 6 | Trash | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 7 | This device | `files.device` | Opens "This device": every storage as a tile with its usage bar, no drive letters. | vorhanden |
| 8 | Unlock USB drive 64.0 GB | `files.locked` | An encrypted drive that is closed: the system dialog asks for its password, then the drive opens here. | NEU (OFFEN-PLAN 9.9b) |
| 9 | Back | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 10 | Forward | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 11 | New folder | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 12 | Preview pane | `files.preview` | Shows or hides the preview pane at the end side. Space opens the quick look; arrow keys step. | vorhanden |
| 13 | Show as list | `files.view` | Switches the folder between grid and list. | vorhanden |
| 14 | Two sides | `files.split` | Shows two sides next to each other (Ctrl+Shift+D). F6 moves to the other side. | vorhanden |
| 15 | Search everywhere | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 16 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 17 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 18 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## CompactCameraDocument (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | التعرّف على النص | `camera.text` | The picture stands still and the sheet on it is read; the text is picked there, on the picture. Nothing is stored. | vorhanden |
| 2 | حفظ كملف PDF | `camera.finish` | Saves the pages as one PDF; their words lie invisibly over the pictures. | NEU (OFFEN-PLAN 5.7) |
| 3 | صورة | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 4 | فيديو | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 5 | مستند | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 6 | رمز | `camera.mode` | Chooses what the camera is used for: photo, video, document. | vorhanden |
| 7 | 1× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | vorhanden |
| 8 | 2× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | vorhanden |
| 9 | 4× | `camera.zoom` | Shows the middle of the picture larger; photos and videos keep that part. Not while a video is recorded. | vorhanden |
| 10 | كيف تُحفظ الصفحات | `camera.tone` | How the pages are stored: in colour, in grey, or black writing on white paper. | vorhanden |
| 11 | مسح الصفحة | `camera.shoot` | Takes a photo, or one more page of a document. With the self-timer it counts first; pressed again it stops the timer. | vorhanden |
| 12 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CompactCameraText (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مقهى الميناء | `text.line` | Copies this one line. | vorhanden |
| 2 | شاي | `text.mark` | Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked. | NEU (OFFEN-PLAN 5.17) |
| 3 | بالنعناع | `text.mark` | Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked. | NEU (OFFEN-PLAN 5.17) |
| 4 | 3.50 | `text.mark` | Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked. | NEU (OFFEN-PLAN 5.17) |
| 5 | قهوة | `text.mark` | Dragging marks words from here to there, across lines; a long press marks one word, and the round ends can be moved. "Copy" then copies what is marked. | NEU (OFFEN-PLAN 5.17) |
| 6 | 4.20 | `text.line` | Copies this one line. | vorhanden |
| 7 | المجموع | `text.line` | Copies this one line. | vorhanden |
| 8 | 7.70 | `text.line` | Copies this one line. | vorhanden |
| 9 | إغلاق | `text.close` | Puts the text away (Escape); the camera shows its live picture again. | vorhanden |
| 10 | نسخ | `text.copy` | Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page). | vorhanden |
| 11 | نسخ كجدول | `text.table` | Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet. | vorhanden |
| 12 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 13 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## CameraText (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Harbour Café | `text.line` | Copies this one line. | vorhanden |
| 2 | Tea with milk | `text.line` | Copies this one line. | vorhanden |
| 3 | 3.50 | `text.line` | Copies this one line. | vorhanden |
| 4 | Coffee | `text.line` | Copies this one line. | vorhanden |
| 5 | 4.20 | `text.line` | Copies this one line. | vorhanden |
| 6 | Total | `text.line` | Copies this one line. | vorhanden |
| 7 | 7.70 | `text.line` | Copies this one line. | vorhanden |
| 8 | Copy all | `text.copy` | Copies what is marked, in reading order; when nothing is marked, all of the text (in a document: of the page). | vorhanden |
| 9 | As table | `text.table` | Copies rows and columns: what stands below one another on the paper lands below one another in the cells of a spreadsheet. | vorhanden |
| 10 | Close | `text.close` | Puts the text away (Escape); the camera shows its live picture again. | vorhanden |
| 11 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 12 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BackupSetup (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | STICK | `backup.place` | Chooses the drive the backup goes to. Listed are the drives of the person that can be written: first the ones that can be pulled out, the one with the most room is chosen already; a built-in disk is chosen only by the person. One with too little room says so and cannot be chosen; one that is put in appears by itself. | NEU (OFFEN-PLAN 11.23) |
| 2 | USB drive 8.0 GB | `backup.place` | Chooses the drive the backup goes to. Listed are the drives of the person that can be written: first the ones that can be pulled out, the one with the most room is chosen already; a built-in disk is chosen only by the person. One with too little room says so and cannot be chosen; one that is put in appears by itself. | NEU (OFFEN-PLAN 11.23) |
| 3 | Documents | `backup.area` | This area is backed up or left out, from the next version on. | vorhanden |
| 4 | Pictures | `backup.area` | This area is backed up or left out, from the next version on. | vorhanden |
| 5 | Videos | `backup.area` | This area is backed up or left out, from the next version on. | vorhanden |
| 6 | Home folder | `backup.area` | This area is backed up or left out, from the next version on. | vorhanden |
| 7 | Passphrase | `backup.words` | The passphrase of the backup, at least 10 characters. The device keeps the key, never the passphrase. | NEU (OFFEN-PLAN 11.23) |
| 8 | Passphrase again | `backup.again` | The passphrase once more; a difference is said below the field. | NEU (OFFEN-PLAN 11.23) |
| 9 | Back | `backup.back` | Back to the first page; nothing is made. | vorhanden |
| 10 | Create and back up | `backup.go` | Makes the backup and its first version. | NEU (OFFEN-PLAN 11.23) |
| 11 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 12 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 13 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## TasksPerformance (7)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | العمليات | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 2 | الأداء | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 3 | الخدمات | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 4 | بدء التشغيل | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 5 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 6 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 7 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## HelperGlow (40)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | ما يصل إليه المساعد | `helper.settings` | Opens Settings › Assistant: what the helper reaches and what it did. | vorhanden |
| 2 | إيقاف | `helper.stop` | Stops waiting for the answer; a step already done stays done and stays in the list. | vorhanden |
| 3 | اسأل المساعد | `helper.ask.field` | The request in the person's words, at most 4096 bytes. | vorhanden |
| 4 | المجلد الرئيسي | `files.place` | Opens the place in this window. | vorhanden |
| 5 | المستندات | `files.place` | Opens the place in this window. | vorhanden |
| 6 | التنزيلات | `files.place` | Opens the place in this window. | vorhanden |
| 7 | الصور | `files.place` | Opens the place in this window. | vorhanden |
| 8 | الموسيقى | `files.place` | Opens the place in this window. | vorhanden |
| 9 | إخراج ذاكرة USB | `files.eject` | Ejects the drive safely; a notification says when it may be removed. If files are open on it: names the app and offers "Eject anyway". | vorhanden |
| 10 | ذاكرة USB | `files.drive` | Opens the mounted drive in this window. | vorhanden |
| 11 | سلة المحذوفات | `files.trashplace` | Opens the Trash; items there offer Restore and Delete permanently. | vorhanden |
| 12 | ابحث في المستندات | `files.search` | Typing filters the current folder by name and content at once; Esc clears and leaves the field. | vorhanden |
| 13 | مجلد جديد | `files.newfolder` | Creates a folder in the current folder with the name selected for typing (Ctrl+Shift+N). | vorhanden |
| 14 | مشاريع | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 15 | عقود | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 16 | فواتير | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 17 | تقرير.docx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 18 | ميزانية.xlsx | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 19 | مخطط.png | `files.item` | Single click selects (Ctrl/Shift: several). Double click or Enter opens: a folder in this window, a file with its default app; if that app is missing the Store offers to install it. Space: preview. Right click: context menu. | vorhanden |
| 20 | رجوع | `files.back` | Goes back in the folder history of this window (Alt+Left; in Arabic the arrow points right). Disabled when there is no history. | vorhanden |
| 21 | إلى الأمام | `files.forward` | Goes forward in the folder history of this window. Disabled when there is nothing to go forward to. | vorhanden |
| 22 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 23 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 24 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
| 25 | المجلد الرئيسي | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 26 | ذاكرة USB | `desk.icon` | Single click selects the icon; double click or Enter opens it (folder or drive in Files). Right click: Open, Rename, Move to trash, Properties; on a drive also Eject. | vorhanden |
| 27 | سلة المحذوفات | `shell.trash` | Click opens the Trash in Files. Files dropped on it are moved to the Trash (with undo). Right click: Open, Empty trash (asks first). | vorhanden |
| 28 | ذاكرة USB | `shell.drive` | Click opens the mounted drive in Files. Right click: Open, Eject. The tile exists only while a drive is mounted. | vorhanden |
| 29 | نظرة عامة | `shell.overview` | Opens the Overview; second click or Esc closes it. No menu, no second meaning. | vorhanden |
| 30 | كل التطبيقات | `shell.apps` | Opens the app grid (all apps, alphabetical). | vorhanden |
| 31 | بحث | `shell.search` | Opens the Overview with the caret in its search field; typing searches at once. The bar itself holds no second search. | vorhanden |
| 32 | الملفات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 33 | المتصفح | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 34 | الطرفية | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 35 | محرر النصوص | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 36 | متجر Ultar | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 37 | الإعدادات | `shell.app` | Click: start the app or raise its window; with several windows a preview to choose from. Middle click: new window. Right click: window list, New window, quick actions, Pin/Unpin, Details in Store, Quit. Drag: reorder; a file dropped on it opens with the app. | vorhanden |
| 38 | لغة الإدخال: العربية | `shell.kbd` | Shown only with more than one input language. Click opens a menu: the input languages (choosing one switches at once), "Keyboard settings". Super+Space switches without the menu. | vorhanden |
| 39 | الإعدادات السريعة | `shell.status` | Opens the quick settings sheet above the end of the bar; second click, Esc or a click outside closes it and focus returns to this button. | vorhanden |
| 40 | التقويم والإشعارات | `shell.clock` | Opens the calendar and notifications sheet above the end of the bar; closes like the quick settings. Only one of the two sheets is open at a time. | vorhanden |

## BrowserCertificate (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | رجوع | `browser.refused.back` | Back to the page before; without one, to the start page. There is no button that opens the page all the same. | NEU (OFFEN-PLAN 2.25) |
| 2 | bank.example | `browser.tab` | Shows this tab. | vorhanden |
| 3 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 4 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 5 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 6 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 8 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 9 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 10 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 11 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 12 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 13 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserCertificateClock (14)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Back | `browser.refused.back` | Back to the page before; without one, to the start page. There is no button that opens the page all the same. | NEU (OFFEN-PLAN 2.25) |
| 2 | bank.example | `browser.tab` | Shows this tab. | vorhanden |
| 3 | Close tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 4 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 5 | Tracking protection: on | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 6 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | Forward | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 8 | Reload | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 9 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 10 | Downloads | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 11 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 12 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 13 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 14 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserCertificateHome (15)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح عنوان الجهاز | `browser.local.address` | Opens the device in the home network at its address, where the browser takes the certificate the device made itself. | NEU (OFFEN-PLAN 2.25) |
| 2 | رجوع | `browser.refused.back` | Back to the page before; without one, to the start page. There is no button that opens the page all the same. | NEU (OFFEN-PLAN 2.25) |
| 3 | router.lan | `browser.tab` | Shows this tab. | vorhanden |
| 4 | إغلاق علامة التبويب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 6 | الحماية من التتبع: مفعّلة | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 7 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 8 | تقدّم | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 9 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 10 | ابحث أو اكتب عنواناً | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 11 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 12 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 13 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 14 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 15 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## BrowserCompact (10)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | مكتبة المدينة | `browser.tab` | Shows this tab. | vorhanden |
| 2 | إغلاق علامة التبويب مكتبة المدينة | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | الطقس في حلب | `browser.tab` | Shows this tab. | vorhanden |
| 4 | إغلاق علامة التبويب الطقس في حلب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 6 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 7 | ابحث أو أدخل عنوانًا | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 8 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 9 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 10 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## BrowserCompactTyping (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | City library | `browser.tab` | Shows this tab. | vorhanden |
| 2 | Close tab City library | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | Weather in Aleppo | `browser.tab` | Shows this tab. | vorhanden |
| 4 | Close tab Weather in Aleppo | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 6 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 7 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 8 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## BrowserCompactMenu (20)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | إلى الأمام | `browser.forward` | Forward in the history of the tab; disabled when there is none. | vorhanden |
| 2 | إعادة التحميل | `browser.reload` | Loads the page again; while loading it stops the load. | vorhanden |
| 3 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 4 | علامة تبويب خاصة جديدة | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 5 | السجل | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 6 | الإشارات المرجعية | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 7 | التنزيلات | `browser.downloads` | Opens the download list of the browser (progress, Open, Show in folder, Clear). | vorhanden |
| 8 | حماية هذه الصفحة وأذوناتها | `browser.shield` | Opens the page panel: blocked trackers and ads of this page, a switch "Protection for this site", the permissions of the site (camera, microphone, location, notifications) and the connection state. It does not switch anything by itself. | vorhanden |
| 9 | كلمات المرور | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 10 | الإعدادات | `menu.item` | Runs the command and closes every menu level. An item with a submenu opens it instead (pointer rest, Enter or the arrow toward the end side). Arrows move, a letter jumps to the next item starting with it, Esc closes one level. A long press opens the context menu by touch. | vorhanden |
| 11 | مكتبة المدينة | `browser.tab` | Shows this tab. | vorhanden |
| 12 | إغلاق علامة التبويب مكتبة المدينة | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 13 | الطقس في حلب | `browser.tab` | Shows this tab. | vorhanden |
| 14 | إغلاق علامة التبويب الطقس في حلب | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 15 | علامة تبويب جديدة | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 16 | رجوع | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 17 | ابحث أو أدخل عنوانًا | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 18 | قائمة المتصفح | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 19 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 20 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## BrowserTabs (24)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | City library | `browser.tab` | Shows this tab. | vorhanden |
| 2 | Close tab City library | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 3 | Weather in Aleppo | `browser.tab` | Shows this tab. | vorhanden |
| 4 | Close tab Weather in Aleppo | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 5 | Winter recipes for a small kitchen | `browser.tab` | Shows this tab. | vorhanden |
| 6 | Close tab Winter recipes for a small kitchen | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 7 | Ultar OS | `browser.tab` | Shows this tab. | vorhanden |
| 8 | Close tab Ultar OS | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 9 | Bus timetable | `browser.tab` | Shows this tab. | vorhanden |
| 10 | Close tab Bus timetable | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 11 | Private tab | `browser.tab` | Shows this tab. | vorhanden |
| 12 | Close tab Private tab | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 13 | Close | `browser.tabs.close` | Closes the list; the page is there again. | NEU (OFFEN-PLAN 2.10b) |
| 14 | Winter recipes | `browser.tab` | Shows this tab. | vorhanden |
| 15 | Close tab Winter recipes | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 16 | Ultar OS | `browser.tab` | Shows this tab. | vorhanden |
| 17 | Close tab Ultar OS | `browser.tabclose` | Closes this tab (Ctrl+W); closing the last tab closes the window. | vorhanden |
| 18 | All tabs (6) | `browser.tabs` | Lists all tabs, when they do not all have room: a click shows one, the button at its end closes it, and the list stays. | NEU (OFFEN-PLAN 2.10b) |
| 19 | New tab | `browser.newtab` | Opens a new tab with the start page and the caret in the address field (Ctrl+T). | vorhanden |
| 20 | Back | `browser.back` | Back in the history of the tab; disabled without history. | vorhanden |
| 21 | Search or enter address | `browser.address` | Address field with search: Enter opens the address or searches; suggestions from bookmarks and history. | vorhanden |
| 22 | Browser menu | `browser.menu` | Opens the browser menu below the button (Alt+F); a second click or Esc closes it. | vorhanden |
| 23 | Quick settings | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 24 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |

## SettingsSoundOutput (40)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | جهاز الإخراج | `sound.output` | Where everything is heard. “Automatic” leaves it to the system: the computer itself, or a monitor while nobody would hear that. | NEU (OFFEN-PLAN 4.12) |
| 2 | مستوى الصوت | `sound.volume` | The volume of the output in use; every output keeps its own. | NEU (OFFEN-PLAN 4.12) |
| 3 | كتم الصوت | `sound.mute` | Silences the output in use. | NEU (OFFEN-PLAN 4.12) |
| 4 | الميكروفون | `sound.input` | The microphone apps record from; “Automatic” names the one it took. | NEU (OFFEN-PLAN 4.1a) |
| 5 | ابحث في الإعدادات | `settings.search` | Searches all areas and rows; a result opens the area and jumps to the row. | vorhanden |
| 6 | واي فاي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 7 | الشبكة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 8 | بلوتوث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 9 | الشاشات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 10 | الصوت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 11 | الطاقة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 12 | سطح المكتب والمرسى | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 13 | النوافذ ومساحات العمل | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 14 | المظهر | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 15 | الإشعارات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 16 | البحث | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 17 | التطبيقات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 18 | الفأرة ولوحة اللمس | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 19 | لوحة المفاتيح | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 20 | الطابعات والماسحات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 21 | الألوان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 22 | تسهيلات الاستخدام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 23 | الخصوصية والأمان | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 24 | المشاركة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 25 | الحسابات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 26 | المستخدمون | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 27 | المنطقة واللغة | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 28 | التاريخ والوقت | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 29 | التخزين | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 30 | العتاد والتعريفات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 31 | التحديثات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 32 | النسخ الاحتياطي | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 33 | الترابط | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 34 | المساعد | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 35 | الخلايا والحاويات | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 36 | الطوارئ | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 37 | حول النظام | `settings.area` | Opens the area in the content pane; the list scrolls, the current area is marked. | vorhanden |
| 38 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 39 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 40 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |
