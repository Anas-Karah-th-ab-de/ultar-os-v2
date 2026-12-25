# Tafel-Entwürfe – Klickverzeichnis

**Alle Tafeln freigegeben vom Inhaber 21.12.2026** („Freigabe alle entwurf“, PR #199); Umsetzung offen. Erzeugt von `design/entwuerfe/entwuerfe.py`; nicht von Hand ändern.

**Ablauf der Umsetzung (je Tafel, zusammen mit dem Code):** Die Sitzung, die eine Tafel umsetzt, zieht sie im selben Zweig aus `entwuerfe.py` nach `design/boards/` (neues `b12.py` …),
nimmt ihre Klicks in `design/boards/actions.py`, `docs/ui/CLICKS.md` und `design/conformance/coverage.toml` auf (mit Test) und entfernt die Tafel hier.
Gesamt: **13 Tafeln, 166 klickbare Elemente**, davon 43 neue Aktionen.

Vorher nicht eintragen: Tafeln in `design/boards/project/` ohne Code machen die Konformanz-CI rot. Neue Symbole (unten) kommen mit der ersten Tafel, die sie braucht, nach `ultar-ui`.

Ansehen: `design/entwuerfe/index.html` im Browser öffnen (Vorschaubilder in `vorschau/`, die Tafeln selbst in `project/`).

Status je Klick: **vorhanden** = Aktion steht schon in `docs/ui/CLICKS.md`; **NEU** = neue Aktion dieser Tafeln (Text = freigegebene Definition; kommt bei der Umsetzung nach `actions.py`).

| Tafel | Zeile(n) in OFFEN-PLAN | Was sie zeigt | Klicks | Status |
|---|---|---|---|---|
| [InstallerRepair](vorschau/InstallerRepair.png) | P5.7 | Installer · Schritt Platte: „Ultar OS reparieren“ – vorhandenes Ultar erkannt, System neu, Daten und Partitionstabelle bleiben; Bestätigung durch Eintippen des Plattennamens; Hinweis Wiederherstellungsschlüssel (ENTWURF, Freigabe offen) | 17 | ENTWURF – Freigabe durch den Inhaber offen |
| [EditorTabs](vorschau/EditorTabs.png) | 11.2 | Texteditor · dunkel · Arabisch: ein Reiter je Dokument (Punkt = ungespeichert, Schließen am Reiter), „+“, „Alle Reiter“ mit der Liste, wenn die Leiste zu schmal ist (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 23 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [EditorClosing](vorschau/EditorClosing.png) | 11.2 | Texteditor · hell · Englisch: Schließen des Fensters mit mehreren ungespeicherten Dokumenten, eine Frage für alle (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 21 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintDialog](vorschau/PrintDialog.png) | 11.20 | Druckdialog · dunkel · Arabisch: Drucker, Exemplare, Seiten mit Auswahl, beidseitig, Farbe; Hinweis, wenn der Drucker nicht verschlüsseln kann (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintDialogPhone](vorschau/PrintDialogPhone.png) | 11.20 | Druckdialog am Handy · hell · Englisch: verschlüsselter Drucker (kein Hinweis), Seiten, die es nicht gibt, werden am Feld gesagt (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 11 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PrintKey](vorschau/PrintKey.png) | 11.20 | Systemdialog · dunkel · Englisch: der Drucker zeigt einen anderen Schlüssel als beim Hinzufügen – erst nach dem Ja wird gesendet; „Abbrechen“ hat den Fokus (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 2 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfHeld](vorschau/PdfHeld.png) | 11.3 | PDF · dunkel · Arabisch: gegriffene Anmerkung mit Rahmen und vier Ecken; die Bearbeiten-Leiste zeigt, was damit geht (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 16 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfHeldPhone](vorschau/PdfHeldPhone.png) | 11.3 | PDF am Handy · hell · Englisch: ein Tippen greift, das nächste Ziehen verschiebt statt zu blättern; Griffweite 44 Punkte je Ecke (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 13 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [PdfSignField](vorschau/PdfSignField.png) | 11.3 | PDF · hell · Englisch: ein leeres Unterschriftsfeld des Dokuments fragt nach dem Namen, der darin stehen soll; danach fragt der Systemdialog (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 8 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [MediaEmpty](vorschau/MediaEmpty.png) | 9.7a | Medien ohne Datei · dunkel · Arabisch: „Öffnen…“ (auch Strg+O) führt über die Systemauswahl weiter, statt nur auf „Dateien“ zu verweisen (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [TasksPerformance](vorschau/TasksPerformance.png) | 11.22 | Aufgaben, Leistung · dunkel · Arabisch: je Messwert eine Karte mit den letzten zwei Minuten; zwei Ströme (Netz, Platte) stehen über und unter der Grundlinie, die Seite unterscheidet sie, nicht nur die Farbe (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 7 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [TasksPerformancePhone](vorschau/TasksPerformancePhone.png) | 11.22 | Aufgaben, Leistung am Handy · hell · Englisch: die Karten untereinander, die Prozessoren in drei Spalten (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 4 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |
| [CompactHomeLow](vorschau/CompactHomeLow.png) | 7.35 | Handy 360 × 760 · dunkel · Arabisch: eine volle Seite steht enger (Zellen 80, Abstände 8), damit drei Reihen und die Favoritenzeile über der Navigationsleiste Platz haben (Entwurf Welle 4, Freigabe des Inhabers steht aus) | 24 | Entwurf Welle 4, Freigabe des Inhabers steht aus; gebaut |

## Neue Symbole (noch nicht in `ultar-ui`)

| Name | Bedeutung | Pfad (24er Raster) |
|---|---|---|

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
| 15 | إلغاء التثبيت | `installer.cancel` | Asks "Cancel the installation?" and restarts the computer; nothing has been written before step 15. | vorhanden |
| 16 | السابق | `installer.prev` | Goes to the previous step; entries of the current step stay. | vorhanden |
| 17 | التالي | `installer.next` | Goes to the next step. Disabled while the step is not valid (not enough space, passphrases differ, erase not confirmed); the reason stands next to it. On the summary it is called "Install" and starts step 15. | vorhanden |

## EditorTabs (23)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 2 | • notizen.md | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 3 | رسالة إلى البلدية.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 4 | • مستند جديد | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 5 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 6 | إغلاق Einkauf.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 7 | notizen.md، غير محفوظ | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 8 | إغلاق notizen.md | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 9 | رسالة إلى البلدية.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 10 | إغلاق رسالة إلى البلدية.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 11 | علامة تبويب جديدة | `editor.newtab` | A new, empty document in a tab of its own (Ctrl+T, Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 12 | كل علامات التبويب | `editor.alltabs` | Shown only when the strip has no room for every tab: the list of all documents, the shown one checked. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | جديد | `editor.new` | A new, empty document in a tab of its own (Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 14 | فتح | `editor.open` | Opens the file chosen in the system picker in a tab of its own (Ctrl+O); one that is open already is shown. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 15 | حفظ | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 16 | حفظ باسم | `editor.save.as` | Saves into a new file chosen in the system picker (Ctrl+Shift+S); the document lives there from then on. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 17 | تراجع | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 18 | إعادة | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 19 | بحث | `editor.find` | Find and replace (Ctrl+F, Ctrl+H), also with regular expressions. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 20 | الإملاء | `editor.spell` | Checks the spelling from the caret on (F7). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 21 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 22 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 23 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## EditorClosing (21)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 2 | Don't save | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 3 | Save all | `editor.closing` | The window closes with unsaved changes in several documents: save all (a new one asks for its name in its turn), save none, or stay. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 4 | Einkauf.txt | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 5 | Close Einkauf.txt | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 6 | notizen.md, not saved | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 7 | Close notizen.md | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 8 | New document, not saved | `editor.tab` | Shows this document. A dot before the name: unsaved changes. Ctrl+Tab and Ctrl+Page Down go on, with Shift or Page Up back. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 9 | Close New document | `editor.tabclose` | Closes this tab (Ctrl+W); with unsaved changes it asks first. The last tab closes the window. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 10 | New tab | `editor.newtab` | A new, empty document in a tab of its own (Ctrl+T, Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 11 | New | `editor.new` | A new, empty document in a tab of its own (Ctrl+N). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 12 | Open | `editor.open` | Opens the file chosen in the system picker in a tab of its own (Ctrl+O); one that is open already is shown. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | Save | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 14 | Save as | `editor.save.as` | Saves into a new file chosen in the system picker (Ctrl+Shift+S); the document lives there from then on. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 15 | Undo | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 16 | Redo | `editor.step` | Undo or redo one step (Ctrl+Z, Ctrl+Y); every tab has its own steps. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 17 | Find | `editor.find` | Find and replace (Ctrl+F, Ctrl+H), also with regular expressions. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 18 | Spelling | `editor.spell` | Checks the spelling from the caret on (F7). | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 19 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 20 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 21 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PrintDialog (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | نسخة أقل | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | نسخة أكثر | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 3 | الطابعة | `print.printer` | The printer, one of those the person added. A printer that cannot encrypt is named as such below. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 4 | الصفحات | `print.pages` | All pages, the one the window shows, or a selection; hidden for a document of one page. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 5 | الصفحات، مثلًا 1-3, 5 | `print.range` | The pages of the selection as people write them (1-3, 5); pages that are not there are said below the field and nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 6 | على الوجهين | `print.sides` | Off, turned over the long edge (as a book) or the short edge (as a pad). What the printer cannot do is greyed with the reason. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 7 | اللون | `print.color` | In colour, or black and white; a printer without colour has only the second. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 8 | أضف طابعة | `print.add` | Shows the field for the address and searches the home network; the system dialog asks before a printer is added. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 9 | أزل الطابعة | `print.remove` | Forgets the chosen printer. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 10 | إلغاء | `print.cancel` | Closes the dialog; nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 11 | اطبع | `print.send` | Sends the job; the system dialog asks first and names the app, document, printer, pages and copies. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 12 | حفظ | `editor.save` | Saves into the file (Ctrl+S); a new document asks for its name. | NEU (11.2, Definition im Entwurf, Freigabe offen) |
| 13 | طباعة | `print.open` | Opens the print dialog for the document as it is shown, changes included (Ctrl+P). Only where the print service is there. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PrintDialogPhone (11)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | One copy fewer | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | One copy more | `print.copies` | One copy fewer or more, 1 to 99. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 3 | Printer | `print.printer` | The printer, one of those the person added. A printer that cannot encrypt is named as such below. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 4 | Pages | `print.pages` | All pages, the one the window shows, or a selection; hidden for a document of one page. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 5 | Pages, for example 1-3, 5 | `print.range` | The pages of the selection as people write them (1-3, 5); pages that are not there are said below the field and nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 6 | Both sides | `print.sides` | Off, turned over the long edge (as a book) or the short edge (as a pad). What the printer cannot do is greyed with the reason. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 7 | Colour | `print.color` | In colour, or black and white; a printer without colour has only the second. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 8 | Add printer | `print.add` | Shows the field for the address and searches the home network; the system dialog asks before a printer is added. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 9 | Remove printer | `print.remove` | Forgets the chosen printer. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 10 | Cancel | `print.cancel` | Closes the dialog; nothing is printed. | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 11 | Print | `print.send` | Sends the job; the system dialog asks first and names the app, document, printer, pages and copies. | NEU (11.20, Definition im Entwurf, Freigabe offen) |

## PrintKey (2)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `print.refuse` | System dialog: nothing is sent, the kept key stays (has the focus; no answer counts as this). | NEU (11.20, Definition im Entwurf, Freigabe offen) |
| 2 | Trust the new key | `print.trust` | System dialog: the printer shows another key than when it was added. Only after this is anything sent, and the new key is kept. | NEU (11.20, Definition im Entwurf, Freigabe offen) |

## PdfHeld (16)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الزاوية العليا | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | الزاوية العليا الأخرى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | الزاوية السفلى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | الزاوية السفلى الأخرى | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | رسم | `pdf.hold` | A press picks the annotation; dragging moves it on its page (at the edge the pages scroll on). Arrow keys: 8 points, with Shift 1. Escape lets go. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | تعديل | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 7 | تصغير | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 8 | تكبير | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 9 | حذف | `pdf.hold.delete` | Takes the annotation off its page (Delete); undo brings it back. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 10 | تم | `pdf.hold.done` | Lets go; the edit bar shows its tools again. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 11 | العنصر التالي | `pdf.hold.next` | Picks the next field or annotation in reading order and scrolls to it; the way there without a pointer. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 12 | تراجع | `pdf.undo` | Takes the last change back (Ctrl+Z); all moves of one annotation in a row are one change. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 13 | حفظ | `pdf.save` | Saves into the file (Ctrl+S). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 14 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 15 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 16 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

## PdfHeldPhone (13)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Upper corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | Other upper corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | Lower corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | Other lower corner | `pdf.hold.corner` | Changes the size; the opposite corner stays. A drawing or stamp keeps its proportions. A note has no corners: its size is fixed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | Drawing | `pdf.hold` | A press picks the annotation; dragging moves it on its page (at the edge the pages scroll on). Arrow keys: 8 points, with Shift 1. Escape lets go. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 7 | Smaller | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 8 | Larger | `pdf.hold.size` | Larger or smaller by a tenth around the middle (keys + and −). | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 9 | Delete | `pdf.hold.delete` | Takes the annotation off its page (Delete); undo brings it back. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 10 | Done | `pdf.hold.done` | Lets go; the edit bar shows its tools again. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 11 | Next element | `pdf.hold.next` | Picks the next field or annotation in reading order and scrolls to it; the way there without a pointer. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 12 | Undo | `pdf.undo` | Takes the last change back (Ctrl+Z); all moves of one annotation in a row are one change. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 13 | Save | `pdf.save` | Saves into the file (Ctrl+S). | NEU (11.3, Definition im Entwurf, Freigabe offen) |

## PdfSignField (8)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Cancel | `pdf.sign.cancel` | Nothing is signed. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 2 | Sign digitally | `pdf.sign.go` | Signs digitally: the system dialog asks first, the key stays in the signing service. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 3 | Name in the field | `pdf.sign.name` | The name the field shows; it may stay empty. The certificate names the person anyway. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 4 | Tenant | `pdf.sign.field` | An empty signature field of the document: asks for the name to be shown in it. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 5 | Edit | `pdf.edit` | Shows or hides the edit bar. Only while it is shown can annotations be picked and moved. | NEU (11.3, Definition im Entwurf, Freigabe offen) |
| 6 | Minimize | `win.min` | Minimises the window. | vorhanden |
| 7 | Maximize | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 8 | Close | `win.close` | Closes the window (Alt+F4). | vorhanden |

## MediaEmpty (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | فتح… | `media.open` | Asks for a file to play in the system picker, starting in the folder of the file that plays (Ctrl+O at any time). The button stands in the empty window and where a file cannot be played. | NEU (9.7a, Definition im Entwurf, Freigabe offen) |
| 2 | تصغير | `win.min` | Minimises the window. | vorhanden |
| 3 | تكبير | `win.max` | Maximises the window; on a maximised window the icon becomes "restore". | vorhanden |
| 4 | إغلاق | `win.close` | Closes the window (Alt+F4). | vorhanden |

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

## TasksPerformancePhone (4)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | Processes | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 2 | Performance | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 3 | Services | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |
| 4 | Startup | `tabs.tab` | Shows the page of the tab. Arrows move between tabs (in reading direction), Home/End reach the first and last; a tab never shrinks below the target size. | vorhanden |

## CompactHomeLow (24)

| # | Element (zugänglicher Name) | Aktion | Was sie tut | Status |
|---|---|---|---|---|
| 1 | الصفحة 1 | `mobile.page` | Shows this page of the app grid; a swipe sideways over the grid does the same, in reading direction. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 2 | الصفحة 2 | `mobile.page` | Shows this page of the app grid; a swipe sideways over the grid does the same, in reading direction. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 3 | كل التطبيقات | `mobile.apps` | Opens all apps (a swipe up on the home screen does the same). | vorhanden |
| 4 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 5 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 6 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 7 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 8 | ابحث عن تطبيقات وملفات | `mobile.search` | Opens the search of the phone (apps, settings, files, Store) with the keyboard up; same sources as the Overview search. | vorhanden |
| 9 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 10 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 11 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 12 | الطرفية | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 13 | متجر Ultar | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 14 | المتصفح | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 15 | Firefox | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 16 | المساعد | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 17 | الهاتف | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 18 | الملفات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 19 | الإعدادات | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 20 | محرر النصوص | `mobile.app` | Starts the app full screen. Long press: the app menu (as apps.app); drag: move on the home screen or into the favourites row. | vorhanden |
| 21 | الإعدادات السريعة | `mobile.status` | Compact: opens the quick settings sheet from the top (a swipe down on the status bar does the same); it closes with a swipe up, Back or the handle. | vorhanden |
| 22 | التطبيقات الأخيرة | `mobile.recents` | Opens the recent apps; a swipe up from the bottom edge does the same. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
| 23 | الشاشة الرئيسية | `mobile.home` | Gesture bar: tap or swipe up = home screen; swipe up and hold = recent apps; swipe in from the start edge = Back. Screen readers get the three as actions of this button. | vorhanden |
| 24 | رجوع | `mobile.back` | One step back: closes the sheet or page on top; on the home screen it does nothing. | NEU (7.35, Definition im Entwurf, Freigabe offen) |
